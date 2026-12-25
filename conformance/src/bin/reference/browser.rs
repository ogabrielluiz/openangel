use super::rules::Rules;
use axum::http::{HeaderMap, header};
use openangel_conformance::identifier;

pub fn return_params(query: &str, issuer: &str, rules: Rules) -> Option<(String, Option<String>)> {
    let mut iss = None;
    let mut handle = None;
    let mut permission = None;
    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        let (slot, skip_identifier) = match key.as_ref() {
            "iss" => (&mut iss, true),
            "request" => (&mut handle, rules.accept_wrong_handle),
            "permission" => (&mut permission, rules.ignore_permission_identifier),
            _ if rules.reject_return_extra => return None,
            _ => continue,
        };
        if (slot.is_some() && !rules.accept_duplicate) || (!skip_identifier && !identifier(&value))
        {
            return None;
        }
        *slot = Some(value.into_owned());
    }
    if !rules.valid_iss(issuer, iss.as_deref()) {
        return None;
    }
    let handle = handle.or_else(|| rules.accept_wrong_handle.then(String::new))?;
    Some((handle, permission))
}

pub fn matches_session(headers: &HeaderMap, session: &str) -> bool {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|cookie| cookie.trim().split_once('='))
        .any(|(key, value)| key == "oa_session" && value == session)
}
