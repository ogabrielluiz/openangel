use std::{
    net::TcpListener,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use crate::error::{AgentRole, FixtureError, Result};
use tokio::{
    net::TcpStream,
    time::{sleep, timeout},
};

pub struct Process(Child);

impl Process {
    pub fn start(command: Command, role: AgentRole) -> Result<Self> {
        Self::start_with_output(command, role, Stdio::null(), Stdio::null())
    }

    pub fn start_with_output(
        mut command: Command,
        role: AgentRole,
        stdout: Stdio,
        stderr: Stdio,
    ) -> Result<Self> {
        Ok(Self(
            command
                .stdin(Stdio::null())
                .stdout(stdout)
                .stderr(stderr)
                .spawn()
                .map_err(|error| FixtureError::Spawn {
                    role,
                    kind: error.kind(),
                })?,
        ))
    }

    pub async fn listening(&mut self, address: &str) -> Result<()> {
        timeout(Duration::from_secs(2), async {
            loop {
                self.check_running()?;
                if TcpStream::connect(address).await.is_ok() {
                    return Ok(());
                }
                sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .map_err(|_| FixtureError::new("company agent did not listen within 2 seconds"))?
    }

    pub fn kill(mut self) -> Result<()> {
        if self.0.try_wait()?.is_none() {
            self.0.kill()?;
            self.0.wait()?;
        }
        Ok(())
    }

    pub async fn stop(mut self) -> Result<()> {
        self.check_running()?;
        let success = Command::new("/bin/kill")
            .args(["-TERM", &self.0.id().to_string()])
            .status()?
            .success();
        if !success {
            return Err(FixtureError::new("sending SIGTERM failed").into());
        }
        let deadline = Instant::now() + Duration::from_secs(1);
        while self.0.try_wait()?.is_none() {
            if Instant::now() >= deadline {
                return Err(FixtureError::new("process did not stop on SIGTERM").into());
            }
            sleep(Duration::from_millis(15)).await;
        }
        Ok(())
    }

    pub async fn ready(&mut self, http: &reqwest::Client, url: &str, expected: u16) -> Result<()> {
        timeout(Duration::from_secs(2), async {
            loop {
                self.check_running()?;
                if http
                    .get(url)
                    .timeout(Duration::from_millis(250))
                    .send()
                    .await
                    .is_ok_and(|r| r.status() == expected)
                {
                    return Ok(());
                }
                sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .map_err(|_| {
            FixtureError::new(format!(
                "GET {url} did not return {expected} within 2 seconds"
            ))
        })?
    }

    fn check_running(&mut self) -> Result<()> {
        if let Some(status) = self.0.try_wait()? {
            return Err(FixtureError::new(format!("process exited with {status}")).into());
        }
        Ok(())
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

pub fn reserve_address() -> std::io::Result<TcpListener> {
    TcpListener::bind("127.0.0.1:0")
}
