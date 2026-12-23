//! Running a command and capturing its output with a time limit.

use std::io::Read;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How long a plain query may run before it is stopped.
///
/// Local queries answer in seconds; a daemon that never answers (for
/// example `snap list` while snapd starts) must not hold the window.
const QUERY_TIMEOUT: Duration = Duration::from_secs(120);

extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

/// Stop the child and everything left in its process group.
fn stop_group(pid: u32, child: &mut Child, reaped: bool) {
    // SAFETY: the child was started in its own process group with that pid,
    // and SIGKILL (9) has no handler. The group id belongs to this child.
    unsafe {
        kill(-(pid as i32), 9);
    }
    if !reaped {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn timed_out(program: &str, timeout: Duration) -> String {
    format!("{program} timed out after {}s", timeout.as_secs())
}

fn read_all<R: Read>(pipe: Option<R>) -> Vec<u8> {
    let mut buf = Vec::new();
    if let Some(mut pipe) = pipe {
        let _ = pipe.read_to_end(&mut buf);
    }
    buf
}

/// Run a command and capture stdout as UTF-8 text.
pub fn capture(program: &str, args: &[&str]) -> Result<String, String> {
    capture_env(program, args, &[])
}

/// Run a command with extra environment variables and capture stdout.
///
/// The package-manager parsers ask for `LC_ALL=C`; the words of a translated
/// table must never decide whether a row is a package.
pub fn capture_env(program: &str, args: &[&str], env: &[(&str, &str)]) -> Result<String, String> {
    // A query that outlives the budget fails like any other error so the
    // caller can list what the other backends answered.
    capture_timeout_env(program, args, QUERY_TIMEOUT, env)
}

/// Run a command with a time limit and capture stdout.
///
/// Used for queries that may hit the network (for example `dnf repoquery`),
/// where an unbounded call would hang the whole program.
pub fn capture_timeout(program: &str, args: &[&str], timeout: Duration) -> Result<String, String> {
    capture_timeout_env(program, args, timeout, &[])
}

/// Run a command with a time limit, extra environment variables and capture
/// stdout.
pub fn capture_timeout_env(
    program: &str,
    args: &[&str],
    timeout: Duration,
    env: &[(&str, &str)],
) -> Result<String, String> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    for (key, value) in env {
        command.env(key, value);
    }
    let mut child = command.spawn().map_err(|e| format!("{program}: {e}"))?;
    let pid = child.id();

    let (out_tx, out_rx) = mpsc::channel();
    let (err_tx, err_rx) = mpsc::channel();
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    std::thread::spawn(move || {
        let _ = out_tx.send(read_all(stdout_pipe));
    });
    std::thread::spawn(move || {
        let _ = err_tx.send(read_all(stderr_pipe));
    });

    let deadline = Instant::now() + timeout;
    let left = || deadline.saturating_duration_since(Instant::now());
    let mut pause = 2;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    stop_group(pid, &mut child, false);
                    return Err(timed_out(program, timeout));
                }
                std::thread::sleep(Duration::from_millis(pause));
                pause = (pause * 2).min(40);
            }
            Err(e) => {
                stop_group(pid, &mut child, false);
                return Err(format!("{program}: {e}"));
            }
        }
    };

    let out = match out_rx.recv_timeout(left()) {
        Ok(out) => out,
        Err(_) => {
            stop_group(pid, &mut child, true);
            return Err(timed_out(program, timeout));
        }
    };
    let err = match err_rx.recv_timeout(left()) {
        Ok(err) => err,
        Err(_) => {
            stop_group(pid, &mut child, true);
            return Err(timed_out(program, timeout));
        }
    };
    if !status.success() {
        let msg = String::from_utf8_lossy(&err).trim().to_string();
        return Err(if msg.is_empty() {
            format!(
                "{program} failed with status {}",
                status.code().unwrap_or(-1)
            )
        } else {
            msg
        });
    }
    Ok(String::from_utf8_lossy(&out).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timeout_stops_a_child_that_leaves_a_grandchild_holding_the_pipe() {
        for script in ["sleep 5 & wait", "sleep 5 &"] {
            let started = Instant::now();
            let result = capture_timeout("sh", &["-c", script], Duration::from_millis(300));
            assert!(result.is_err(), "{script}: the query did not time out");
            assert!(
                started.elapsed() < Duration::from_secs(2),
                "{script}: the timeout took {:?}",
                started.elapsed()
            );
        }
    }

    #[test]
    fn a_fast_query_does_not_wait_for_a_poll_interval() {
        let started = Instant::now();
        for _ in 0..20 {
            assert!(capture_timeout("true", &[], Duration::from_secs(5)).is_ok());
        }
        assert!(
            started.elapsed() < Duration::from_millis(600),
            "twenty fast queries took {:?}",
            started.elapsed()
        );
    }
}
