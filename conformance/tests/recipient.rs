#[path = "../src/bin/reference/line.rs"]
mod line;
mod recipient {
    pub mod expectations;
    mod time;
}

use std::{ffi::OsString, process::Command};

use clap::ValueEnum;
use openangel_conformance::{Case, Fault, Finding, Step};
use recipient::expectations::expected;

#[test]
fn startup_diagnostic_names_the_personal_agent() {
    check_startup_diagnostic("initial", "personal agent");
}

#[test]
fn startup_diagnostic_names_the_company_agent() {
    check_startup_diagnostic("reconnect-failed", "company agent");
}

fn check_startup_diagnostic(step: &str, role: &str) {
    let work = tempfile::tempdir().unwrap();
    let missing = work.path().join("fixture-missing-executable");
    let output = Command::new(env!("CARGO_BIN_EXE_openangel-recipient-check"))
        .args(["--steps", step, "--agent"])
        .arg(&missing)
        .arg("--work-dir")
        .arg(work.path())
        .arg("--")
        .arg(&missing)
        .arg("fixture-private-argument")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with(&format!("ERROR {step} | ")), "{stdout}");
    assert!(
        stdout.contains(&format!("could not start the {role}")),
        "{stdout}"
    );
    assert!(!stdout.contains("fixture-"), "{stdout}");
}

#[test]
fn line_cases_use_contract_characters() {
    for case in Case::for_step(Step::LineRule) {
        if let Some(character) = case.character() {
            assert!(line::forbidden_line_character(character), "{}", case.name());
        }
    }
}

#[test]
fn every_case_has_a_fault() {
    let uncovered: Vec<_> = Case::all()
        .filter(|case| expected(*case).is_none())
        .map(Case::name)
        .collect();
    assert!(
        uncovered.is_empty(),
        "cases without faults: {}",
        uncovered.join(", ")
    );
}

#[test]
fn every_fault_has_a_case() {
    let used: Vec<_> = Case::all()
        .filter_map(expected)
        .map(|(fault, _)| fault)
        .collect();
    let unused: Vec<_> = Fault::value_variants()
        .iter()
        .filter(|fault| !used.contains(fault))
        .map(|fault| name(*fault))
        .collect();
    assert!(
        unused.is_empty(),
        "faults without cases: {}",
        unused.join(", ")
    );
    let faults = Fault::value_variants();
    let (busiest, count) = faults
        .iter()
        .map(|fault| {
            (
                fault,
                used.iter().filter(|assigned| *assigned == fault).count(),
            )
        })
        .max_by_key(|(_, count)| *count)
        .unwrap();
    println!(
        "{} faults, {} cases use {}",
        faults.len(),
        count,
        name(*busiest)
    );
}

#[test]
#[ignore = "launches isolated company agents"]
fn reference_keeps_every_rule() {
    let work = tempfile::tempdir_in("../target").unwrap();
    let output = command()
        .arg("--work-dir")
        .arg(work.path())
        .arg("--")
        .arg(env!("CARGO_BIN_EXE_openangel-reference-recipient"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|line| line.starts_with("PASS "))
            .count(),
        Step::value_variants().len()
    );
}

#[test]
#[ignore = "launches one isolated company agent per case"]
fn rejects_every_case_with_its_fault() {
    let cases: Vec<_> = Case::all().collect();
    let failures: Vec<_> = cases
        .iter()
        .filter_map(|&case| reject(case).err())
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    println!("PASS {} cases", cases.len());
}

fn name(value: impl ValueEnum) -> String {
    value.to_possible_value().unwrap().get_name().into()
}

fn command() -> Command {
    let agent: OsString =
        std::env::var_os("OA_TEST_AGENT").expect("run make recipient-check-selftest");
    let mut command = Command::new(env!("CARGO_BIN_EXE_openangel-recipient-check"));
    command.arg("--agent").arg(agent);
    command
}

fn reject(case: Case) -> Result<(), String> {
    let (fault, finding) =
        expected(case).ok_or_else(|| format!("{}: case has no fault", case.name()))?;
    let step = name(case.step());
    let fault = name(fault);
    let work = tempfile::tempdir_in("../target").map_err(|error| error.to_string())?;
    let output = command()
        .arg("--findings-json")
        .arg("--work-dir")
        .arg(work.path())
        .args(["--steps", &step, "--cases", &case.name(), "--"])
        .arg(env!("CARGO_BIN_EXE_openangel-reference-recipient"))
        .args(["--break-rule", &fault])
        .output()
        .map_err(|error| format!("{fault}: could not start check: {error}"))?;
    let observed = serde_json::from_slice::<(Step, Finding)>(&output.stdout);
    let expected = (case.step(), finding.in_case(case));
    if observed.is_ok_and(|observed| observed == expected)
        && output.status.code() == Some(1)
        && output.stderr.is_empty()
    {
        return Ok(());
    }
    Err(format!(
        "{fault}: expected {:?}, got {}\n{}{}",
        expected,
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    ))
}
