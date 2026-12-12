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
    assert!(store.load(Some(now)).unwrap() == Saved::default());
    assert!(!path.exists());
}

#[test]
#[cfg(unix)]
fn failed_facts_save_abandons_the_connection_even_if_state_cleanup_cannot_run() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("state");
    let path = root.join("current");
    let facts_root = dir.path().join("recovery");
    let facts = facts_root.join("current");
    let store = open(&path, Some(&facts));
    let now = Utc::now();
    let permission = active(3, now);
    store.save(&permission).unwrap();
    let stale = fs::read(&path).unwrap();
    let withheld = fs::Permissions::from_mode(0o500);
    fs::set_permissions(&root, withheld.clone()).unwrap();
    fs::set_permissions(&facts_root, withheld).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();

    let result = store.begin_read(&permission);
    let during_outage = store.load(Some(now));
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    fs::set_permissions(&facts_root, fs::Permissions::from_mode(0o700)).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();

    assert!(matches!(result, Err(error) if error.to_string() == SAVE_ERROR));
    assert!(matches!(during_outage, Err(error) if error.to_string() == RECOVERY_ERROR));
    assert_eq!(fs::read(&path).unwrap(), stale);
    assert!(store.load(Some(now)).unwrap() == Saved::default());
    assert!(!path.exists());
}

#[test]
#[cfg(unix)]
fn blocked_repair_redacts_writable_files_and_retries_from_current_facts() {
    use std::os::unix::fs::PermissionsExt;

    let now = Utc::now();
    let stale = active(3, now).encode().unwrap();
    for (label, held) in [
        ("revoked", Some(Held::Revoked)),
        ("cleared", Some(Held::Cleared)),
        ("ended", Some(Held::Expired(Expiry::Permission))),
        ("interrupted read", None),
        ("lost active payload", Some(Held::Expired(Expiry::Clock))),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("state");
        let path = root.join("current");
        let facts = dir.path().join("facts/current");
        let store = open(&path, Some(&facts));
        let current = active(7, now);
        store.save(&current).unwrap();
        let expected = held.map(|held| Permission {
            held,
            ..current.clone()
        });
        match &expected {
            None => store.begin_read(&current).unwrap(),
            Some(permission) if label != "lost active payload" => store.save(permission).unwrap(),
            _ => {}
        }
        let record = fs::read(&facts).unwrap();
        let temporary = root.join(format!("{}ABC123abc456.tmp", store.state.temporary_prefix));
        let unrelated = root.join("unrelated");
        fs::write(&unrelated, "keep").unwrap();
        for writable in [false, true] {
            fs::write(&facts, &record).unwrap();
            for file in [&path, &temporary] {
                fs::write(file, &stale).unwrap();
                let mode = if writable { 0o600 } else { 0o400 };
                fs::set_permissions(file, fs::Permissions::from_mode(mode)).unwrap();
            }
            fs::set_permissions(&root, fs::Permissions::from_mode(0o500)).unwrap();
            let result = open(&path, Some(&facts)).load(Some(now));
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
            if writable && expected.is_none() {
                assert!(result.unwrap() == Saved::default(), "{label}");
            } else {
                assert!(result.is_err(), "{label}");
            }
            for file in [&path, &temporary] {
                fs::set_permissions(file, fs::Permissions::from_mode(0o600)).unwrap();
                let contents = fs::read_to_string(file).unwrap();
                assert_eq!(contents.contains(TEXT), !writable, "{label}: {file:?}");
            }
            assert_eq!(fs::read_to_string(&unrelated).unwrap(), "keep");
            let restored = open(&path, Some(&facts)).load(Some(now)).unwrap();
            assert!(restored.0 == expected, "{label}");
            assert!(!temporary.exists());
        }
    }
}

#[test]
fn a_legacy_file_blocks_startup_but_not_removal_of_a_known_revoked_answer() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state");
    let store = open(&path, None);
    let now = Utc::now();
    let mut permission = active(3, now);
    store.save(&permission).unwrap();
    let old = fs::read(&path).unwrap();
    permission.held = Held::Revoked;
    store.save(&permission).unwrap();
    fs::write(&path, old).unwrap();
    let legacy = dir.path().join(".oa-state-G7c90Z");
    fs::write(&legacy, "unrelated").unwrap();

    assert!(store.load(Some(now)).is_err());
    assert_eq!(fs::read_to_string(&legacy).unwrap(), "unrelated");
    assert!(!fs::read_to_string(&path).unwrap().contains(TEXT));
    fs::remove_file(&legacy).unwrap();
    assert!(store.load(Some(now)).unwrap().0 == Some(permission));
}

#[test]
fn legacy_temporary_names_block_readiness_without_adopting_or_deleting_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state");
    let store = open(&path, None);
    let now = Utc::now();
    let bytes = active(3, now).encode().unwrap();
    let legacy = dir.path().join(".oa-state-64nAxZ");
    let unrelated = dir.path().join(".oa-state-64nAxZ.tmp");
    fs::write(&unrelated, "keep").unwrap();
    assert!(store.load(Some(now)).unwrap() == Saved::default());
    for payload in [&bytes[..], &bytes[..bytes.len() - 7]] {
        fs::write(&legacy, payload).unwrap();
        assert!(store.load(Some(now)).is_err());
        assert_eq!(fs::read(&legacy).unwrap(), payload);
        assert_eq!(fs::read_to_string(&unrelated).unwrap(), "keep");
    }
}

#[test]
#[cfg(unix)]
fn untrusted_or_linked_temporary_files_are_left_untouched() {
    use std::os::unix::fs::symlink;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state");
    let store = open(&path, None);
    let now = Utc::now();
    let active = active(3, now);
    let bytes = active.encode().unwrap();
    let temporary = dir
        .path()
        .join(format!("{}ABC123abc456.tmp", store.state.temporary_prefix));
    fs::write(&temporary, &bytes).unwrap();
    assert!(store.load(Some(now)).is_err());
    assert_eq!(fs::read(&temporary).unwrap(), bytes);
    fs::remove_file(&temporary).unwrap();

    store.save(&active).unwrap();
    let unrelated = dir.path().join("unrelated");
    fs::write(&unrelated, &bytes).unwrap();
    for make_link in [fs::hard_link::<&Path, &Path>, symlink::<&Path, &Path>] {
        make_link(&unrelated, &temporary).unwrap();
        assert!(store.load(Some(now)).is_err());
        assert_eq!(fs::read(&temporary).unwrap(), bytes);
        assert_eq!(fs::read(&unrelated).unwrap(), bytes);
        fs::remove_file(&temporary).unwrap();
    }
}

#[test]
#[cfg(unix)]
fn blocked_facts_directory_keeps_the_receipt_when_recovery_loses_text() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state");
    let root = dir.path().join("facts");
    let facts = root.join("current");
    let store = open(&path, Some(&facts));
    let now = Utc::now();
    let current = active(7, now);
    let expired = Permission {
        held: Held::Expired(Expiry::Clock),
        ..current.clone()
    };
    for missing in [false, true] {
        store.save(&current).unwrap();
        if missing {
            fs::remove_file(&path).unwrap();
        } else {
            fs::write(&path, active(3, now).encode().unwrap()).unwrap();
        }
        fs::set_permissions(&root, fs::Permissions::from_mode(0o500)).unwrap();
        let result = store.load(Some(now));
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(result.is_err());
        assert!(!path.exists());
        fs::write(&path, current.encode().unwrap()).unwrap();
        let restored = open(&path, Some(&facts)).load(Some(now)).unwrap();
        assert!(restored.0.as_ref() == Some(&expired));
        assert_eq!(fs::read(&path).unwrap(), expired.encode().unwrap());
    }
}

#[test]
#[cfg(unix)]
fn linked_temporary_blocks_startup_but_allows_independent_cleanup() {
    use std::os::unix::fs::symlink;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state");
    let facts = dir.path().join("facts/current");
    let store = open(&path, Some(&facts));
    let now = Utc::now();
    let stale = active(7, now).encode().unwrap();
    let revoked = Permission {
        held: Held::Revoked,
        ..active(7, now)
    };
    store.save(&revoked).unwrap();
    let other = dir.path().join("other");
    fs::write(&other, "keep").unwrap();
    let linked = dir
        .path()
        .join(format!("{}ABC123abc456.tmp", store.state.temporary_prefix));
    let owned = store
        .facts
        .directory()
        .join(format!("{}ABC123abc456.tmp", store.facts.temporary_prefix));
    for make_link in [fs::hard_link::<&Path, &Path>, symlink::<&Path, &Path>] {
        fs::write(&path, &stale).unwrap();
        fs::write(&owned, &stale).unwrap();
        make_link(&other, &linked).unwrap();
        assert!(store.load(Some(now)).is_err());
        assert_eq!(fs::read(&path).unwrap(), revoked.encode().unwrap());
        assert!(!owned.exists());
        assert_eq!(fs::read_to_string(&linked).unwrap(), "keep");
        assert_eq!(fs::read_to_string(&other).unwrap(), "keep");
        fs::remove_file(&linked).unwrap();
        let restored = open(&path, Some(&facts)).load(Some(now)).unwrap();
        assert!(restored.0.as_ref() == Some(&revoked));
    }
}
