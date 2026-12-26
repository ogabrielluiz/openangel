mod current;
mod data_dir;
mod domain;
mod drafting;
mod http;
mod model;
mod model_owner;
mod origin;
mod refresh;
mod screens;
mod store;
mod wire;

pub mod ports;
pub use model::{DraftEffort, ModelDrafter};
pub use model_owner::DEFAULT_CALL_SECONDS;
pub use origin::{DraftEndpoint, Origin};
pub use screens::ScreenZone;

use std::{path::Path, sync::Arc, time::Duration};

use axum::Router;
use drafting::Drafting;
use ports::{Clock, IdSource};
use store::Store;

#[derive(Clone, Copy, Default)]
pub struct TestActions(bool);

impl TestActions {
    pub fn for_origin(origin: &Origin) -> Result<Self, &'static str> {
        if !origin.is_loopback() {
            return Err("OPENANGEL_TEST_ACTIONS requires a loopback origin.");
        }
        Ok(Self(true))
    }
}

pub struct Agent {
    store: Store,
    drafting: Drafting,
    model: Arc<model_owner::Model>,
    registration: bool,
}

impl Agent {
    pub fn open(
        directory: &Path,
        clock: Arc<dyn Clock>,
        ids: Arc<dyn IdSource>,
        drafter: Arc<dyn ports::Drafter>,
        limit: Duration,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        Self::open_with_checker(directory, None, clock, ids, drafter, None, limit)
    }

    /// `record` says where to keep the record of the person's decisions. Without it, the record is in
    /// the data directory, and restoring the whole directory restores the record too.
    pub fn open_with_checker(
        directory: &Path,
        record: Option<&Path>,
        clock: Arc<dyn Clock>,
        ids: Arc<dyn IdSource>,
        drafter: Arc<dyn ports::Drafter>,
        checker: Option<Arc<dyn ports::Checker>>,
        limit: Duration,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let data = data_dir::DataDir::open(directory, record, ids.as_ref())?;
        let store = Store::open(data, clock, ids);
        let model = Arc::new(model_owner::Model::new(drafter, checker, limit));
        let drafting = Drafting::new(store.clone(), model.clone());
        Ok(Self {
            store,
            drafting,
            model,
            registration: false,
        })
    }

    pub fn with_registration(mut self, enabled: bool) -> Self {
        self.registration = enabled;
        self
    }

    pub fn owner_token_path(directory: &Path) -> std::path::PathBuf {
        directory.join(data_dir::OWNER_TOKEN_FILE)
    }

    pub fn router(&self, origin: &Origin, zone: ScreenZone) -> Router {
        self.router_with_test_actions(origin, zone, TestActions::default())
    }

    pub fn router_with_test_actions(
        &self,
        origin: &Origin,
        zone: ScreenZone,
        actions: TestActions,
    ) -> Router {
        assert!(!actions.0 || origin.is_loopback());
        http::router(
            &self.store,
            origin,
            self.drafting.clone(),
            zone,
            actions.0,
            self.registration,
        )
    }

    pub async fn run(&self) -> rusqlite::Result<()> {
        tokio::select! {
            result = self.store.run_expirations() => result,
            () = refresh::run(&self.store, &self.model) => Ok(()),
            () = self.drafting.sweep_ended() => Ok(()),
        }
    }
}

fn json_object<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Option<T> {
    (bytes.iter().copied().find(|b| !b.is_ascii_whitespace()) == Some(b'{'))
        .then(|| serde_json::from_slice(bytes).ok())
        .flatten()
}
