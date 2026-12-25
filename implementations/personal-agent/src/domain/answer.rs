use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum HoldReason {
    Unsure,
    Typed,
    PersonAside,
    WithoutNote,
    Unseen,
    NewestLost,
}
