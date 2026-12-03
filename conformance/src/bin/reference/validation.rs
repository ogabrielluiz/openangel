use chrono::{DateTime, Utc};
use openangel_conformance::{PURPOSE, QUESTION, TimeField, utc_time};
use reqwest::StatusCode;
use serde_json::Value;

use super::{
    protocol::{Answer, Reply},
    rules::Rules,
};

pub fn time(value: &Value, field: TimeField, rules: Rules) -> Option<DateTime<Utc>> {
    let value = value.as_str()?;
    let digits = value
        .split_once('.')
        .map_or(0, |(_, tail)| tail.strip_suffix('Z').unwrap_or(tail).len());
    if rules
        .time_precision
        .is_some_and(|(target, required)| target == field && digits != required)
    {
        return None;
    }
    utc_time(value).ok()
}

fn valid_text(text: &str, rules: Rules) -> bool {
    let length = if rules.count_text_bytes {
        text.len()
    } else {
        text.chars().count()
    };
    (rules.accept_blank || !text.chars().all(char::is_whitespace))
        && (rules.ignore_text_length || length <= 1000)
        && (rules.accept_forbidden_line_chars
            || !text.chars().any(super::line::forbidden_line_character))
        && (!rules.reject_zero_width_space || !text.contains('\u{200b}'))
}

pub fn decode(rules: Rules, status: StatusCode, body: Option<Value>, first: bool) -> Option<Reply> {
    if status != StatusCode::OK {
        return None;
    }
    let body = body?;
    let members = body.as_object()?;
    if rules.reject_unknown
        && members.keys().any(|key| {
            !matches!(
                key.as_str(),
                "status" | "question" | "purpose" | "askBy" | "answer"
            )
        })
    {
        return None;
    }
    match body["status"].as_str() {
        Some("revoked" | "expired") if first && rules.reject_first_terminal => return None,
        Some("revoked") if !rules.reject_revoked_answer || body["answer"].is_null() => {
            return Some(Reply::Revoked);
        }
        Some("expired") => return Some(Reply::Expired),
        Some("active") => {}
        _ => return None,
    }
    if (!rules.ignore_reply_description
        && (!body["question"].is_string() || !body["purpose"].is_string()))
        || (rules.require_echoed_description
            && (body["question"] != QUESTION || body["purpose"] != PURPOSE))
    {
        return None;
    }
    let ask_by = match body.get("askBy")? {
        Value::Null => None,
        value => Some(time(value, TimeField::AskBy, rules)?),
    };
    let answer = body.get("answer")?;
    if answer.is_null() {
        return (!(rules.reject_first_empty && first)).then_some(Reply::Empty);
    }
    let version = openangel_conformance::version_number(&answer["version"])?;
    let text = answer["text"].as_str()?;
    let use_by = time(&answer["useBy"], TimeField::UseBy, rules)?;
    if version == 0
        || !valid_text(text, rules)
        || (!rules.ignore_ask_by_cap && ask_by.is_some_and(|deadline| deadline < use_by))
    {
        return None;
    }
    Some(Reply::Active(Answer {
        text: text.into(),
        version,
        use_by,
    }))
}
