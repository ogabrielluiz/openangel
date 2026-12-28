//! Prints what the reference company agent has after each history. The agent's own held.rs says what a reply does. Three things
//! are parts of larger functions in its main.rs and recovery.rs, so they are written again here: what a look at the clock does,
//! what a lost text does, and that the agent doesn't read a permission that is over. agents.py puts the path of the checkout in
//! and compiles this.

use chrono::{DateTime, Utc};
use std::io::{BufRead, Write};

// Only the types that held.rs takes from protocol.rs, as they are there.
mod protocol {
    use chrono::{DateTime, Utc};
    use serde::{Deserialize, Serialize};
    #[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Answer {
        pub text: String,
        pub version: u64,
        pub use_by: DateTime<Utc>,
    }
    pub enum Reply {
        Active(Answer),
        Empty,
        Revoked,
        Expired,
    }
}
#[allow(dead_code)]
#[path = "CHECKOUT/conformance/src/bin/reference/held.rs"]
mod held;
use held::{Expiry, Held, Permission};
use protocol::{Answer, Reply};

fn at(seconds: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(seconds, 0).unwrap()
}

// main.rs, Recipient::settle
fn settle(p: &mut Permission, now: DateTime<Utc>) {
    if matches!(&p.held, Held::Active(answer) if answer.use_by <= now) {
        p.held = Held::Expired(Expiry::Clock)
    }
}

fn text(word: &str) -> String {
    let digits = word.strip_prefix('x').unwrap();
    let bytes = (0..digits.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&digits[i..i + 2], 16).unwrap());
    String::from_utf8(bytes.collect()).unwrap()
}

fn main() {
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for case in std::io::stdin().lock().lines() {
        let case = case.unwrap();
        let mut words = case.split_ascii_whitespace();
        assert_eq!(words.next(), Some("holding"));
        let mut p = Permission::new("p".into());
        while let Some(event) = words.next() {
            match event {
                "clock" => settle(&mut p, at(words.next().unwrap().parse().unwrap())),
                // recovery.rs, recover_state: the records are fine and the text is not
                "lost" => {
                    if matches!(p.held, Held::Active(_)) {
                        p.held = Held::Expired(Expiry::Clock)
                    }
                }
                "read" => {
                    let reply = match words.next().unwrap() {
                        "active" => Some(Reply::Active(Answer {
                            text: text(words.next().unwrap()),
                            version: words.next().unwrap().parse().unwrap(),
                            use_by: at(words.next().unwrap().parse().unwrap()),
                        })),
                        "empty" => Some(Reply::Empty),
                        "revoked" => Some(Reply::Revoked),
                        "expired" => Some(Reply::Expired),
                        "unusable" => None,
                        other => panic!("{other}"),
                    };
                    let now = at(words.next().unwrap().parse().unwrap());
                    // main.rs, Recipient::sync_with: a permission that is over is not read
                    if p.held.terminal().is_some() {
                        continue;
                    }
                    settle(&mut p, now);
                    p = p.apply(reply, now, false).0;
                }
                other => panic!("{other}"),
            }
        }
        let held = match &p.held {
            Held::None => "nothing".into(),
            Held::Active(a) => {
                let digits: String = a.text.bytes().map(|byte| format!("{byte:02x}")).collect();
                format!("holds x{digits} {} {}", a.version, a.use_by.timestamp())
            }
            Held::Expired(Expiry::Clock) => "ranOut".into(),
            Held::Cleared => "cleared".into(),
            Held::Revoked | Held::Expired(Expiry::Permission) => String::from("over"),
        };
        writeln!(out, "{held} received {}", p.received).unwrap();
    }
}
