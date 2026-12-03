use std::{future::Future, path::PathBuf, pin::Pin, time::Duration};

use chrono::{DateTime, TimeDelta, Utc};

use super::{Clock, SystemClock};

const POLL: Duration = Duration::from_millis(250);
const MAX_OFFSET_SECONDS: u64 = 10_000_000_000;

pub struct OffsetClock(PathBuf);

impl OffsetClock {
    pub fn new(file: PathBuf) -> Self {
        Self(file)
    }
}

impl Clock for OffsetClock {
    fn now(&self) -> DateTime<Utc> {
        let seconds = std::fs::read_to_string(&self.0)
            .ok()
            .map_or(0, |text| offset_seconds(&text));
        SystemClock.now() + TimeDelta::seconds(seconds)
    }

    fn wait_until(&self, due: DateTime<Utc>) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(async move {
            loop {
                let Ok(delay) = (due - self.now()).to_std() else {
                    return;
                };
                if delay.is_zero() {
                    return;
                }
                tokio::time::sleep(delay.min(POLL)).await;
            }
        })
    }
}

fn offset_seconds(text: &str) -> i64 {
    // The white space that Bento's clock takes off: one file moves both clocks, so both must read it alike.
    let text = text.trim_matches(|c| {
        matches!(
            c,
            '\t'..='\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}'
                | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
        )
    });
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    if !(1..=11).contains(&digits.len()) || !digits.bytes().all(|digit| digit.is_ascii_digit()) {
        return 0;
    }
    text.parse::<i64>()
        .ok()
        .filter(|seconds| seconds.unsigned_abs() <= MAX_OFFSET_SECONDS)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    // One file moves both clocks, so both sides' tests read the same cases.
    const CASES: &str = include_str!("../../../scripts/clock-file-cases.json");

    #[test]
    fn the_offset_is_a_bounded_whole_number_of_seconds() {
        let file: serde_json::Value = serde_json::from_str(CASES).unwrap();
        let cases = file["cases"].as_array().unwrap();
        assert!(cases.len() >= 37, "the shared cases were cut short");
        for case in cases {
            let text = case["text"].as_str().unwrap();
            let seconds = case["seconds"].as_i64().unwrap();
            assert_eq!(offset_seconds(text), seconds, "{text:?}");
        }
    }
}
