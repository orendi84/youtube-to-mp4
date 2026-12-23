//! Child-process execution, behind a trait so tests never spawn real tools.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use wait_timeout::ChildExt;

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

/// Record a Ctrl-C.
pub fn interrupt() {
    INTERRUPTED.store(true, Ordering::SeqCst);
}

pub fn interrupted() -> bool {
    INTERRUPTED.load(Ordering::SeqCst)
}

#[derive(Debug, Clone, Default)]
pub struct CommandOutput {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug)]
pub enum RunError {
    TimedOut,
    SpawnFailed(std::io::Error),
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RunError::TimedOut => write!(f, "timed out"),
            RunError::SpawnFailed(err) => write!(f, "could not run: {err}"),
        }
    }
}

pub trait CommandRunner {
    /// Run to completion, capturing all output, within `timeout`.
    fn run(
        &self,
        program: &Path,
        args: &[OsString],
        timeout: Duration,
    ) -> Result<CommandOutput, RunError>;

    /// Run without a time limit and with output shown live. stderr is also
    /// captured (tail only); stdout goes straight to the terminal.
    fn run_streaming(&self, program: &Path, args: &[OsString]) -> Result<CommandOutput, RunError>;
}

pub struct SystemCommandRunner;

const POLL: Duration = Duration::from_millis(100);
/// How long an interrupted child gets to exit on its own before being killed.
const INTERRUPT_GRACE: Duration = Duration::from_secs(5);
const STDERR_TAIL: usize = 64 * 1024;

fn wait(child: &mut Child, timeout: Option<Duration>) -> Result<ExitStatus, RunError> {
    let started = Instant::now();
    let mut interrupted_at = None;
    let kill = |child: &mut Child| {
        let _ = child.kill();
        let _ = child.wait();
    };
    loop {
        match child.wait_timeout(POLL) {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {}
            Err(err) => {
                kill(child);
                return Err(RunError::SpawnFailed(err));
            }
        }
        if timeout.is_some_and(|limit| started.elapsed() >= limit) {
            kill(child);
            return Err(RunError::TimedOut);
        }
        if interrupted()
            && interrupted_at.get_or_insert_with(Instant::now).elapsed() >= INTERRUPT_GRACE
        {
            let _ = child.kill();
        }
    }
}

/// Drain a pipe on a thread so the child can never block on a full buffer.
fn drain(
    pipe: Option<impl Read + Send + 'static>,
    echo: bool,
    keep: usize,
) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut kept = Vec::new();
        if let Some(mut pipe) = pipe {
            let mut buf = [0u8; 4096];
            loop {
                match pipe.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if echo {
                            let _ = std::io::stderr().write_all(&buf[..n]);
                        }
                        kept.extend_from_slice(&buf[..n]);
                        if kept.len() > keep {
                            kept.drain(..kept.len() - keep);
                        }
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
        }
        let _ = tx.send(String::from_utf8_lossy(&kept).into_owned());
    });
    rx
}

/// A grandchild can hold a pipe open after the child exits; do not wait forever.
fn collect(rx: mpsc::Receiver<String>) -> String {
    rx.recv_timeout(INTERRUPT_GRACE).unwrap_or_default()
}

impl CommandRunner for SystemCommandRunner {
    fn run(
        &self,
        program: &Path,
        args: &[OsString],
        timeout: Duration,
    ) -> Result<CommandOutput, RunError> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(RunError::SpawnFailed)?;
        let stdout = drain(child.stdout.take(), false, usize::MAX);
        let stderr = drain(child.stderr.take(), false, usize::MAX);
        let status = wait(&mut child, Some(timeout))?;
        Ok(CommandOutput {
            success: status.success(),
            stdout: collect(stdout),
            stderr: collect(stderr),
        })
    }

    fn run_streaming(&self, program: &Path, args: &[OsString]) -> Result<CommandOutput, RunError> {
        let mut child = Command::new(program)
            .args(args)
            .stderr(Stdio::piped())
            .spawn()
            .map_err(RunError::SpawnFailed)?;
        let stderr = drain(child.stderr.take(), true, STDERR_TAIL);
        let status = wait(&mut child, None)?;
        Ok(CommandOutput {
            success: status.success(),
            stdout: String::new(),
            stderr: collect(stderr),
        })
    }
}

#[cfg(test)]
pub(crate) mod mock {
    use super::*;
    use std::cell::RefCell;

    #[derive(Debug, Clone)]
    pub struct Call {
        pub args: Vec<String>,
        pub timeout: Option<Duration>,
    }

    impl Call {
        pub fn value_of(&self, flag: &str) -> &str {
            let at = self.args.iter().position(|a| a == flag).unwrap();
            &self.args[at + 1]
        }
    }

    type Behaviour = Box<dyn Fn(usize, &Call) -> Result<CommandOutput, RunError>>;

    pub struct MockRunner {
        calls: RefCell<Vec<Call>>,
        behaviour: Behaviour,
    }

    impl MockRunner {
        pub fn new(
            behaviour: impl Fn(usize, &Call) -> Result<CommandOutput, RunError> + 'static,
        ) -> Self {
            Self {
                calls: RefCell::default(),
                behaviour: Box::new(behaviour),
            }
        }

        pub fn calls(&self) -> Vec<Call> {
            self.calls.borrow().clone()
        }

        fn record(
            &self,
            args: &[OsString],
            timeout: Option<Duration>,
        ) -> Result<CommandOutput, RunError> {
            let call = Call {
                args: args
                    .iter()
                    .map(|a| a.to_string_lossy().into_owned())
                    .collect(),
                timeout,
            };
            let index = self.calls.borrow().len();
            self.calls.borrow_mut().push(call.clone());
            (self.behaviour)(index, &call)
        }
    }

    impl Default for MockRunner {
        fn default() -> Self {
            Self::new(|_, _| ok())
        }
    }

    pub fn ok() -> Result<CommandOutput, RunError> {
        Ok(CommandOutput {
            success: true,
            ..CommandOutput::default()
        })
    }

    pub fn fail(stderr: &str) -> Result<CommandOutput, RunError> {
        Ok(CommandOutput {
            stderr: stderr.to_owned(),
            ..CommandOutput::default()
        })
    }

    impl CommandRunner for MockRunner {
        fn run(
            &self,
            _: &Path,
            args: &[OsString],
            timeout: Duration,
        ) -> Result<CommandOutput, RunError> {
            self.record(args, Some(timeout))
        }

        fn run_streaming(&self, _: &Path, args: &[OsString]) -> Result<CommandOutput, RunError> {
            self.record(args, None)
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn sh(script: &str) -> Vec<OsString> {
        vec!["-c".into(), script.into()]
    }

    #[test]
    fn captures_output_and_status() {
        let out = SystemCommandRunner
            .run(
                Path::new("/bin/sh"),
                &sh("echo out; echo err >&2; exit 3"),
                Duration::from_secs(30),
            )
            .unwrap();
        assert!(!out.success);
        assert_eq!(
            (out.stdout.as_str(), out.stderr.as_str()),
            ("out\n", "err\n")
        );
    }

    #[test]
    fn kills_a_child_that_outlives_its_timeout() {
        let started = Instant::now();
        let result = SystemCommandRunner.run(
            Path::new("/bin/sh"),
            &sh("exec sleep 30"),
            Duration::from_millis(200),
        );
        assert!(matches!(result, Err(RunError::TimedOut)));
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn missing_program_is_a_spawn_failure() {
        let result = SystemCommandRunner.run_streaming(Path::new("/nonexistent/tool"), &[]);
        assert!(matches!(result, Err(RunError::SpawnFailed(_))));
    }
}
