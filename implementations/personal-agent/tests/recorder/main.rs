mod asking;
mod browser;
mod company;
mod history;
mod limits;
mod periods;
mod process;
mod read_proof;
mod recording;
mod scenario;
mod support;
mod transport;

#[tokio::test]
async fn lunch_examples_match_real_exchanges() {
    scenario::run().await;
}
