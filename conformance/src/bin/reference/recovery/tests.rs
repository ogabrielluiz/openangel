use std::{fs, path::Path};

use chrono::{DateTime, TimeDelta, Utc};
use openangel_conformance::{Outcome, PURPOSE, QUESTION};

use super::{Expiry, Held, Permission, RECOVERY_ERROR, RecoveryStore, SAVE_ERROR, Saved};
use crate::protocol::{Answer, Reply};

const TEXT: &str = "I prefer noodles at lunch.";
const REGISTRATION: [&str; 5] = [
    "http://127.0.0.1:8000",
    "company",
    "owner",
    QUESTION,
    PURPOSE,
];

fn open(path: &Path, facts: Option<&Path>) -> RecoveryStore {
    RecoveryStore::open(path, facts.map(|p| p.as_os_str().into()), REGISTRATION).unwrap()
}

fn active(received: u64, now: DateTime<Utc>) -> Permission {
    Permission {
        id: "p_lunch".into(),
        received,
        held: Held::Active(Answer {
            text: TEXT.into(),
            version: received,
            use_by: now + TimeDelta::minutes(1),
        }),
    }
}

#[test]
fn stale_state_cannot_replace_revoked_expired_or_cleared_facts() {
    let cases = [
        (Held::Revoked, Some(Outcome::Revoked)),
        (
            Held::Expired(Expiry::Permission),
            Some(Outcome::PermissionExpired),
        ),
        (Held::Cleared, None),
    ];
    let now = Utc::now();
    for (held, terminal) in cases {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let store = open(&path, None);
        let mut permission = active(7, now);
        store.save(&permission).unwrap();
        let stale = fs::read(&path).unwrap();
        assert!(String::from_utf8_lossy(&stale).contains(TEXT));

        permission.held = held;
        store.save(&permission).unwrap();
        let facts = fs::read_to_string(dir.path().join("state.json.facts")).unwrap();
        assert!(!facts.contains(TEXT) && !facts.contains("digest"));
        fs::write(&path, &stale).unwrap();
        let temp = dir.path().join(format!(
            "{}{}",
            store.state.temporary_prefix, "ABC123abc456.tmp"
        ));
        let unrelated = dir.path().join(".oa-state-unrelated.tmp");
        fs::write(&temp, &stale).unwrap();
        fs::write(&unrelated, "keep").unwrap();

        for _ in 0..2 {
            let restored = open(&path, None).load(Some(now)).unwrap();
            assert!(restored.0.as_ref() == Some(&permission));
            assert_eq!(restored.held().terminal(), terminal);
            assert!(!fs::read_to_string(&path).unwrap().contains(TEXT));
            assert!(!temp.exists());
            assert_eq!(fs::read_to_string(&unrelated).unwrap(), "keep");
        }
    }
}

#[test]
fn lost_active_payload_keeps_the_current_receipt_and_can_be_read_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state");
    let facts = dir.path().join("recovery/current");
    let now = Utc::now();
    let store = open(&path, Some(&facts));
    let stale = active(3, now);
    let current = active(11, now);
    store.save(&stale).unwrap();
    store.save(&current).unwrap();
    fs::write(&path, stale.encode().unwrap()).unwrap();

    for restored in [&stale, &current] {
        fs::write(&path, restored.encode().unwrap()).unwrap();
        let fallback = open(&path, Some(&facts))
            .load(Some(now))
            .unwrap()
            .0
            .unwrap();
        assert_eq!(fallback.id, current.id);
        assert_eq!(fallback.received, 11);
        assert!(matches!(fallback.held, Held::Expired(Expiry::Clock)));
        assert!(!fs::read_to_string(&path).unwrap().contains(TEXT));
        assert_eq!(fallback.held.terminal(), None);
        let (later, outcome) = fallback.apply(
            Some(Reply::Active(Answer {
                text: "A new answer".into(),
                version: 5,
                use_by: now + TimeDelta::minutes(1),
            })),
            now,
            false,
        );
        assert_eq!(outcome, Outcome::Updated);
        assert_eq!(later.received, 11);
    }
}

#[test]
fn exact_matching_files_hold_text_only_until_use_by() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state");
    let now = Utc::now();
    let permission = active(3, now);
    let store = open(&path, None);
    assert!(store.load(Some(now)).unwrap() == Saved::default());
    store.save(&permission).unwrap();
    assert!(open(&path, None).load(Some(now)).unwrap().0 == Some(permission));

    let fallback = open(&path, None)
        .load(Some(now + TimeDelta::minutes(1)))
        .unwrap()
        .0
        .unwrap();
    assert!(matches!(fallback.held, Held::Expired(Expiry::Clock)));
    assert!(!fs::read_to_string(&path).unwrap().contains(TEXT));
}

#[test]
fn clock_redaction_keeps_the_interrupted_read_abandoned() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state");
    let facts = dir.path().join("recovery/current");
    let store = open(&path, Some(&facts));
    let now = Utc::now();
    let mut permission = active(3, now);
    store.save(&permission).unwrap();
    let stale = fs::read(&path).unwrap();

    store.begin_read(&permission).unwrap();
    let marker = fs::read_to_string(&facts).unwrap();
    assert!(!marker.contains(TEXT) && !marker.contains("digest"));
    assert_eq!(fs::read(&path).unwrap(), stale);

    permission.held = Held::Expired(Expiry::Clock);
    store.redact_during_read(&permission).unwrap();
    assert!(!fs::read_to_string(&path).unwrap().contains(TEXT));
    assert_eq!(fs::read_to_string(&facts).unwrap(), marker);

    for restore in [false, true] {
        if restore {
            fs::write(&path, &stale).unwrap();
        }
        assert!(open(&path, Some(&facts)).load(Some(now)).unwrap() == Saved::default());
        assert!(!path.exists());
    }
}

#[test]
fn missing_corrupt_mismatched_or_aliased_facts_refuse_to_load() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state");
    let facts = dir.path().join("state.facts");
    let now = Utc::now();
    let permission = active(3, now);
    let store = open(&path, None);
    store.save(&permission).unwrap();
    let stale = fs::read(&path).unwrap();
    let valid = fs::read(&facts).unwrap();
    fs::remove_file(&facts).unwrap();
    assert!(matches!(store.load(Some(now)), Err(error) if error.to_string() == RECOVERY_ERROR));
    fs::write(&facts, "{").unwrap();
    assert!(matches!(store.load(Some(now)), Err(error) if error.to_string() == RECOVERY_ERROR));
    fs::write(&facts, valid).unwrap();
    let mut other = REGISTRATION;
    other[2] = "other owner";
    let other = RecoveryStore::open(&path, None, other).unwrap();
    assert!(matches!(other.load(Some(now)), Err(error) if error.to_string() == RECOVERY_ERROR));
    let alias = RecoveryStore::open(&path, Some(dir.path().join("./state").into()), REGISTRATION);
    assert!(matches!(alias, Err(error) if error.to_string() == RECOVERY_ERROR));
    assert_eq!(fs::read(&path).unwrap(), stale);
}

#[test]
#[cfg(unix)]
fn failed_facts_save_redacts_the_answer_and_invalidates_its_digest() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state");
    let facts_root = dir.path().join("recovery");
    let facts = facts_root.join("current");
    let store = open(&path, Some(&facts));
    let now = Utc::now();
    let mut permission = active(3, now);
    store.save(&permission).unwrap();
    let stale = fs::read(&path).unwrap();
    permission.held = Held::Revoked;
    fs::set_permissions(&facts_root, fs::Permissions::from_mode(0o500)).unwrap();
    let result = store.save(&permission);
    fs::set_permissions(&facts_root, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(matches!(result, Err(error) if error.to_string() == SAVE_ERROR));
    assert!(!String::from_utf8_lossy(&fs::read(&path).unwrap_or_default()).contains(TEXT));
    fs::write(&path, stale).unwrap();
    assert!(matches!(store.load(Some(now)), Err(error) if error.to_string() == RECOVERY_ERROR));
}
