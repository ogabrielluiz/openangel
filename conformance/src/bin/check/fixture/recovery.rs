use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};

use openangel_conformance::Finding;

use crate::{
    error::{AgentRole, Result},
    process::Process,
};

use super::{FIRST, SECOND, STATE_FILE, THIRD, contains_text};

pub const ANSWERS: &[&str] = &[FIRST, SECOND, THIRD];

const FACTS_FILE: &str = "current";
const UNRELATED_FILE: &str = "fixture-unrelated";
const UNRELATED_CONTENTS: &[u8] = b"unrelated operational data";

pub struct RecoveryFiles {
    state_dir: PathBuf,
    facts_dir: PathBuf,
    stdout: PathBuf,
    stderr: PathBuf,
}

impl RecoveryFiles {
    pub fn new(state_dir: &Path) -> Result<Self> {
        let root = state_dir.with_file_name("facts");
        fs::create_dir(&root)?;
        let stdout = root.with_file_name("company.stdout");
        let stderr = root.with_file_name("company.stderr");
        File::create_new(&stdout)?;
        File::create_new(&stderr)?;
        for dir in [state_dir, &root] {
            fs::write(dir.join(UNRELATED_FILE), UNRELATED_CONTENTS)?;
        }
        Ok(Self {
            state_dir: state_dir.into(),
            facts_dir: root,
            stdout,
            stderr,
        })
    }

    fn state(&self) -> PathBuf {
        self.state_dir.join(STATE_FILE)
    }

    fn facts(&self) -> PathBuf {
        self.facts_dir.join(FACTS_FILE)
    }

    pub fn spawn(&self, mut command: Command) -> Result<Process> {
        command.env("OA_FACTS_PATH", self.facts());
        let stdout = OpenOptions::new().append(true).open(&self.stdout)?;
        let stderr = OpenOptions::new().append(true).open(&self.stderr)?;
        Process::start_with_output(command, AgentRole::Company, stdout.into(), stderr.into())
    }

    pub fn snapshot(&self, answer: &str) -> Result<Vec<u8>> {
        self.inspect(&[])?;
        let bytes = regular_file(&self.state(), "the state file")?
            .filter(|bytes| contains_text(bytes, answer))
            .ok_or(Finding::FileMissingText)?;
        Ok(bytes)
    }

    pub fn install(&self, backup: &[u8]) -> Result<()> {
        isolate(&self.state_dir, &[UNRELATED_FILE])?;
        isolate(&self.facts_dir, &[UNRELATED_FILE, FACTS_FILE])?;
        let mut staged = tempfile::NamedTempFile::new_in(&self.state_dir)?;
        staged.write_all(backup)?;
        staged.persist(self.state()).map_err(|error| error.error)?;
        Ok(())
    }

    pub fn inspect(&self, deleted: &[&str]) -> Result<()> {
        for dir in [&self.state_dir, &self.facts_dir] {
            check_directory(dir)?;
            if regular_file(&dir.join(UNRELATED_FILE), "an unrelated file")?.as_deref()
                != Some(UNRELATED_CONTENTS)
            {
                return Err(Finding::RecoveryUnrelated.into());
            }
        }
        let facts = regular_file(&self.facts(), "the current facts file")?
            .filter(|bytes| !bytes.is_empty())
            .ok_or(Finding::RecoveryFactsMissing)?;
        reject_copies(&facts, ANSWERS, "the current facts file")?;

        if !deleted.is_empty() {
            scan_tree(&self.state_dir, deleted, "a state file")?;
            scan_tree(&self.facts_dir, deleted, "a facts file")?;
        }
        reject_copies(&fs::read(&self.stdout)?, deleted, "company stdout")?;
        reject_copies(&fs::read(&self.stderr)?, deleted, "company stderr")
    }
}

fn isolate(dir: &Path, keep: &[&str]) -> Result<()> {
    check_directory(dir)?;
    let previous = dir.with_extension("before-restore");
    fs::rename(dir, &previous)?;
    fs::create_dir(dir)?;
    for name in keep {
        fs::rename(previous.join(name), dir.join(name))?;
    }
    Ok(())
}

fn check_directory(path: &Path) -> Result<()> {
    if !fs::symlink_metadata(path)?.is_dir() {
        return Err(Finding::RecoveryFileType("an operational directory".into()).into());
    }
    Ok(())
}

pub fn regular_file(path: &Path, location: &str) -> Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Ok(entry) if entry.is_file() => Ok(Some(fs::read(path)?)),
        Ok(_) => Err(Finding::RecoveryFileType(location.into()).into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn scan_tree(dir: &Path, deleted: &[&str], location: &str) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            scan_tree(&entry.path(), deleted, location)?;
        } else if kind.is_file() {
            reject_copies(&fs::read(entry.path())?, deleted, location)?;
        }
    }
    Ok(())
}

pub fn reject_copies(bytes: &[u8], deleted: &[&str], location: &str) -> Result<()> {
    if deleted.iter().any(|text| contains_text(bytes, text)) {
        return Err(Finding::RecoveryCopy(location.into()).into());
    }
    Ok(())
}
