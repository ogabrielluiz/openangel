//! What the two players of the personal agent share. agents.py puts this file beside the one that it compiles.

use serde_json::json;
use std::{collections::BTreeMap, fmt::Write as _, fs::File, future::Future, io::Write as _};

/// The same seed gives the same history.
pub struct Dice(pub u64);

impl Dice {
    pub fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (z ^ (z >> 31)) % n
    }

    #[allow(dead_code)] // only `changing` uses it
    pub fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        if items.is_empty() {
            None
        } else {
            items.get(self.below(items.len() as u64) as usize)
        }
    }
}

/// A text as the cases have it.
pub fn hexadecimal(text: impl AsRef<[u8]>) -> String {
    text.as_ref()
        .iter()
        .fold(String::from("x"), |mut digits, byte| {
            write!(digits, "{byte:02x}").unwrap();
            digits
        })
}

/// The cases of a history, what the agent answered to each, and how often each thing happened.
#[derive(Default)]
pub struct Played {
    cases: String,
    real: String,
    count: BTreeMap<String, u64>,
}

impl Played {
    pub fn case(&mut self, case: &str, answered: &str) {
        writeln!(self.cases, "{case}").unwrap();
        writeln!(self.real, "{answered}").unwrap();
    }

    pub fn tally(&mut self, what: impl Into<String>) {
        *self.count.entry(what.into()).or_default() += 1;
    }
}

/// Lets the agent do all that it can do before the clock moves or something else happens. The players run on one thread, so a
/// few yields are enough.
pub async fn settle() {
    for _ in 0..8 {
        tokio::task::yield_now().await;
    }
}

/// Plays a history for each of the seeds, and prints how often each thing happened. The command line is `CASES REAL FIRST..END`.
pub async fn play<History: Future<Output = Played>>(history: impl Fn(u64) -> History) {
    let arguments: Vec<String> = std::env::args().collect();
    let [_, cases, real, seeds] = arguments.as_slice() else {
        panic!("usage: PLAYER CASES REAL FIRST..END")
    };
    let (mut cases, mut real) = (File::create(cases).unwrap(), File::create(real).unwrap());
    let mut count = BTreeMap::new();
    let (first, end) = seeds.split_once("..").unwrap();
    for seed in first.parse().unwrap()..end.parse().unwrap() {
        let played = history(seed).await;
        cases.write_all(played.cases.as_bytes()).unwrap();
        real.write_all(played.real.as_bytes()).unwrap();
        for (what, times) in played.count {
            *count.entry(what).or_insert(0) += times;
        }
    }
    println!("{}", json!(count));
}
