mod cases;
mod fault;
mod finding;
mod inputs;

pub use finding::{AttemptState, CompanyRoute, Finding, HeldState, Outcome, RequestIssue, Route};

pub use cases::Step;
pub use fault::Fault;
pub use inputs::*;

use serde_json::Value;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T> = std::result::Result<T, Error>;

pub const FORM: &str = "application/x-www-form-urlencoded";
pub const TOKEN_PATH: &str = "/openangel/token";
pub const PERMISSION_PATH: &str = "/openangel/permissions";

pub fn form_encode(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

pub fn field<'a>(value: &'a Value, name: &str) -> Result<&'a str> {
    value[name]
        .as_str()
        .ok_or_else(|| format!("missing string member {name} in {value}").into())
}

pub const REQUEST_LIMIT: std::time::Duration = std::time::Duration::from_secs(3);
pub const TIMING_SLACK: std::time::Duration = std::time::Duration::from_millis(200);
pub const FIRST: &str = "I like Thai curries and noodle soups for lunch.";
pub const SECOND: &str = "I prefer mild curries and fresh herbs for lunch.";
pub const THIRD: &str = "Vegetable noodle soups are my first choice.";
pub const SCRIPT_PERMISSION: &str = "p_script-1";
pub const SCRIPT_REQUEST: &str = "r_script-1";
pub const ACCOUNT: &str = "ana@mail.example";
pub const QUESTION: &str = "What should we know about your weekday lunch tastes?";
pub const PURPOSE: &str = "Recommend weekday lunches in the Bento app";
pub const CONNECT_PATH: &str = "/openangel/connect/";

pub fn version_number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| {
        let number = value.as_f64()?;
        (number.fract() == 0.0 && number >= 0.0 && number < 2_f64.powi(53)).then_some(number as u64)
    })
}

pub fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

const TIME_FORM: &str =
    "a time is written as 2026-12-02T12:00:05Z, with at most three digits after the seconds";

pub fn utc_time(value: &str) -> Result<chrono::DateTime<chrono::Utc>> {
    let body = value.strip_suffix('Z').ok_or(TIME_FORM)?;
    let (whole, fraction) = body.split_once('.').unwrap_or((body, "0"));
    let shaped = whole.len() == 19
        && whole
            .bytes()
            .zip("0000-00-00T00:00:00".bytes())
            .all(|(have, want)| match want {
                b'0' => have.is_ascii_digit(),
                _ => have == want,
            });
    let digits = !fraction.is_empty() && fraction.bytes().all(|b| b.is_ascii_digit());
    if !shaped || !digits || fraction.len() > 3 || &whole[17..] > "59" {
        return Err(TIME_FORM.into());
    }
    Ok(chrono::DateTime::parse_from_rfc3339(value)?.with_timezone(&chrono::Utc))
}

/// The time now, no finer than a millisecond, so that it can be sent as a time.
pub fn now() -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::from_timestamp_millis(chrono::Utc::now().timestamp_millis())
        .expect("the clock is in range")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_has_one_form() {
        for good in [
            "2026-12-02T12:00:05Z",
            "2026-12-02T12:00:05.2Z",
            "2026-12-02T12:00:05.25Z",
            "2026-12-02T12:00:05.250Z",
            "2026-12-02T23:59:59.999Z",
        ] {
            assert!(utc_time(good).is_ok(), "{good}");
        }
        assert_eq!(
            utc_time("2026-12-02T12:00:05.25Z").unwrap(),
            utc_time("2026-12-02T12:00:05.250Z").unwrap()
        );
        for bad in [
            "2026-12-02T12:00:05.2500Z",
            "2026-12-02T12:00:05.250860Z",
            "2026-12-02T12:00:05.Z",
            "2026-12-02T12:00:05.2.5Z",
            "2026-12-02t12:00:05Z",
            "2026-12-02T12:00:05z",
            "2026-12-02 12:00:05Z",
            "2026-12-02T12:00:05+00:00",
            "2026-12-02T12:00:05",
            "2026-12-02T12:00:60Z",
            "2026-02-30T12:00:05Z",
            "2026-12-02T24:00:00Z",
            "26-12-02T12:00:05Z",
            " 2026-12-02T12:00:05Z",
            "2026-12-02T12:00:05Z ",
            "tomorrow",
            "",
        ] {
            assert!(utc_time(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_time_the_check_sends_has_that_form() {
        for _ in 0..200 {
            let sent = serde_json::to_value(now() + chrono::TimeDelta::minutes(10)).unwrap();
            assert!(utc_time(sent.as_str().unwrap()).is_ok(), "{sent}");
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ReadQuery {
    Request(String),
    Received(u64),
    Invalid,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Call {
    Token,
    Ask(Option<usize>),
    Read {
        token: Option<usize>,
        permission: String,
        query: ReadQuery,
    },
    RedirectTarget,
    Unknown,
}
