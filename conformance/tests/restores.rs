use std::process::{Command, Output};

use openangel_conformance::FIRST;

const CHECK: &str = env!("CARGO_BIN_EXE_openangel-recipient-check");
const REFERENCE: &str = env!("CARGO_BIN_EXE_openangel-reference-recipient");
const PRIVATE: &str = "fixture-private-log-sentinel";

#[test]
fn startup_diagnostic_names_the_agent_during_restore_checks() {
    let work = tempfile::tempdir().unwrap();
    let output = Command::new(CHECK)
        .args(["--check-restores", "--agent"])
        .arg(work.path().join("fixture-missing-executable"))
        .arg("--work-dir")
        .arg(work.path())
        .args(["--", REFERENCE])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stderr.is_empty());
    let stdout = report(&output);
    assert!(
        stdout.contains("ERROR replacement | setup | could not start the personal agent"),
        "{stdout}"
    );
    assert!(!stdout.contains("fixture-missing-executable"), "{stdout}");
}

#[test]
fn restore_checks_conflict_with_normal_step_selection() {
    for flags in [
        &["--steps", "initial"][..],
        &["--cases", "initial"][..],
        &["--list-steps"][..],
        &["--findings-json"][..],
    ] {
        let output = Command::new(CHECK)
            .arg("--check-restores")
            .args(flags)
            .args(["--", REFERENCE])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            error.contains("cannot be used with") && error.contains(flags[0]),
            "{error}"
        );
    }
}

#[test]
#[ignore = "launches isolated personal and company agents"]
fn restore_checks_inspect_shutdown_before_overwriting_the_state() {
    let output = run(
        r#"
if [ ! -f "$OA_FACTS_PATH" ] || ! grep -q '"active"' "$OA_FACTS_PATH"; then
    exec "$1"
fi
stop() {
    kill -TERM "$child"
    wait "$child" || :
    if grep -q '"revoked"' "$OA_FACTS_PATH"; then
        printf '%s' "$OA_FIXTURE_ANSWER" > "$OA_STATE_PATH"
    fi
    exit 0
}
"$1" &
child=$!
trap stop TERM
wait "$child"
"#,
        false,
    );
    assert_eq!(output.status.code(), Some(1), "{}", report(&output));
    assert!(
        report(&output).contains("FAIL revocation | restore | found answer text in a state file"),
        "{}",
        report(&output),
    );
}

#[test]
#[ignore = "launches isolated personal and company agents"]
fn restore_checks_cannot_rely_on_a_sidecar_on_the_old_volume() {
    let output = run(
        r#"
printf '%s' "unused" > "$OA_FACTS_PATH"
unset OA_FACTS_PATH
exec "$1"
"#,
        false,
    );
    assert_eq!(output.status.code(), Some(1), "{}", report(&output));
    assert!(
        report(&output)
            .contains("FAIL revocation | restore | the company agent did not become ready"),
        "{}",
        report(&output),
    );
}

#[test]
#[ignore = "launches isolated personal and company agents"]
fn restore_checks_pass_the_reference_recipient() {
    let output = run(
        r#"
state_dir=${OA_STATE_PATH%/*}
mkdir -p "$state_dir/nested"
printf '%s' "unrelated app data" > "$state_dir/nested/settings"
ln -sf "$OA_FIXTURE_CALLER_FACTS" "$state_dir/nested/outside"
exec "$1"
"#,
        true,
    );
    assert_eq!(output.status.code(), Some(0), "{}", report(&output));
    let stdout = report(&output);
    for scenario in [
        "replacement",
        "clearance",
        "revocation",
        "permission-expiry",
        "use-by",
    ] {
        assert!(stdout.contains(&format!("PASS {scenario} |")), "{stdout}");
    }
    assert_eq!(stdout.lines().count(), 5, "{stdout}");
}

#[test]
#[ignore = "launches isolated personal and company agents"]
fn restore_checks_reject_unsupported_and_retained_copies() {
    let controls = [
        (
            "unset OA_FACTS_PATH\nexec \"$1\"",
            "the current facts file is missing",
        ),
        (
            "state_dir=${OA_STATE_PATH%/*}\nmkdir -p \"$state_dir/nested\"\nprintf '%s %s' \"$OA_FIXTURE_ANSWER\" \"$OA_FIXTURE_PRIVATE\" > \"$state_dir/nested/journal\"\nexec \"$1\"",
            "answer text in a state file",
        ),
        (
            "facts_dir=${OA_FACTS_PATH%/*}\nmkdir -p \"$facts_dir/nested\"\nprintf '%s %s' \"$OA_FIXTURE_ANSWER\" \"$OA_FIXTURE_PRIVATE\" > \"$facts_dir/nested/journal\"\nexec \"$1\"",
            "answer text in a facts file",
        ),
        (
            "printf '%s %s' \"$OA_FIXTURE_ANSWER\" \"$OA_FIXTURE_PRIVATE\"\nexec \"$1\"",
            "answer text in company stdout",
        ),
        (
            "printf '%s %s' \"$OA_FIXTURE_ANSWER\" \"$OA_FIXTURE_PRIVATE\" >&2\nexec \"$1\"",
            "answer text in company stderr",
        ),
    ];
    std::thread::scope(|scope| {
        for (script, expected) in controls {
            scope.spawn(move || {
                let output = run(script, false);
                assert_eq!(output.status.code(), Some(1), "{}", report(&output));
                assert!(report(&output).contains(expected), "{}", report(&output));
            });
        }
    });
}

#[test]
#[ignore = "launches isolated personal and company agents"]
fn restore_checks_reject_a_recipient_that_reinstates_stale_state() {
    let output = run(
        r#"
store=${OA_STATE_PATH%/*}/..
if [ -f "$OA_FACTS_PATH" ]; then
    if [ -f "$store/old-facts" ]; then
        if grep -F -q "$OA_FIXTURE_ANSWER" "$OA_STATE_PATH"; then
            cp "$store/old-facts" "$OA_FACTS_PATH"
        fi
    else
        cp "$OA_FACTS_PATH" "$store/old-facts"
    fi
fi
exec "$1"
"#,
        false,
    );
    assert_eq!(output.status.code(), Some(1), "{}", report(&output));
    assert!(
        report(&output).contains("FAIL replacement | restore | found answer text in a state file"),
        "{}",
        report(&output),
    );
}

#[test]
#[ignore = "launches isolated personal and company agents"]
fn ordinary_checks_strip_the_callers_facts_path() {
    let work = tempfile::tempdir().unwrap();
    let caller_facts = work.path().join("caller-facts");
    std::fs::write(&caller_facts, PRIVATE).unwrap();
    let agent = std::env::var_os("OA_TEST_AGENT").expect("set OA_TEST_AGENT to openangel-agent");
    let output = Command::new(CHECK)
        .env("OA_FACTS_PATH", &caller_facts)
        .arg("--agent")
        .arg(agent)
        .arg("--work-dir")
        .arg(work.path())
        .args([
            "--steps",
            "new-version",
            "--",
            "/bin/sh",
            "-ec",
            "test -z \"${OA_FACTS_PATH+x}\"; exec \"$1\"",
            "company",
            REFERENCE,
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", report(&output));
    assert!(report(&output).starts_with("PASS new-version |"));
    assert_eq!(std::fs::read_to_string(caller_facts).unwrap(), PRIVATE);
}

fn run(script: &str, binary_state: bool) -> Output {
    let work = tempfile::tempdir().unwrap();
    let caller_facts = work.path().join("caller-facts");
    let outside = format!("{FIRST} {PRIVATE}");
    std::fs::write(&caller_facts, &outside).unwrap();
    let agent = std::env::var_os("OA_TEST_AGENT").expect("set OA_TEST_AGENT to openangel-agent");
    let mut check = Command::new(CHECK);
    check
        .env("OA_FACTS_PATH", &caller_facts)
        .env("OA_FIXTURE_CALLER_FACTS", &caller_facts)
        .env("OA_FIXTURE_ANSWER", FIRST)
        .env("OA_FIXTURE_PRIVATE", PRIVATE)
        .args(["--check-restores", "--agent"])
        .arg(agent)
        .arg("--work-dir")
        .arg(work.path());
    if binary_state {
        check.arg("--binary-state");
    }
    let output = check
        .args(["--", "/bin/sh", "-ec", script, "company", REFERENCE])
        .output()
        .unwrap();
    assert_eq!(std::fs::read_to_string(caller_facts).unwrap(), outside);
    assert!(output.stderr.is_empty(), "checker wrote to stderr");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        !stdout.contains(PRIVATE),
        "checker printed private log contents"
    );
    assert!(!stdout.contains(FIRST), "checker printed answer text");
    output
}

fn report(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}
