//! Process execution helpers: PATH lookup, privilege elevation, command running.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// True when the graphical interface asked for `pkexec` instead of `sudo`.
static PREFER_PKEXEC: AtomicBool = AtomicBool::new(false);

/// How long a removal may run before it is stopped.
///
/// A package manager that waits for a lock, a network mirror or a question
/// it cannot ask would otherwise leave the window busy for ever. Half an
/// hour is longer than a kernel update and shorter than a person's patience.
const REMOVAL_TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// Wait for a child, and stop it when it outlives the removal budget.
fn wait_deadline(
    child: &mut std::process::Child,
    program: &str,
) -> Result<std::process::ExitStatus, String> {
    let deadline = Instant::now() + REMOVAL_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "{program} timed out after {} minutes and was stopped",
                        REMOVAL_TIMEOUT.as_secs() / 60
                    ));
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(e) => return Err(format!("{program}: {e}")),
        }
    }
}

/// Locate an executable in `PATH`.
pub fn which(name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        let p = PathBuf::from(name);
        return if is_executable(&p) { Some(p) } else { None };
    }
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        let cand = dir.join(name);
        if is_executable(&cand) {
            return Some(cand);
        }
    }
    None
}

fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    match std::fs::metadata(p) {
        Ok(m) => m.is_file() && m.permissions().mode() & 0o111 != 0,
        Err(_) => false,
    }
}

/// True when the current process runs as root (uid 0).
pub fn is_root() -> bool {
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("Uid:") {
                let uid = rest.split_whitespace().next().unwrap_or("");
                return uid == "0";
            }
        }
    }
    false
}

/// How to escalate privileges when a command needs root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elevator {
    /// Already root, or no escalation possible.
    None,
    Sudo,
    Pkexec,
}

/// Choose the escalation mechanism.
///
/// `sudo` is preferred on the command line because it keeps the current
/// environment (important for tools such as `flatpak` that need
/// `XDG_RUNTIME_DIR`). The graphical interface asks for `pkexec` instead
/// (see [`set_prefer_pkexec`]): a window has no terminal where `sudo` could
/// ask for the password, but `pkexec` shows a dialog of its own.
///
/// `pkexec` is only used when it is available; in that case the needed session
/// variables are forwarded explicitly because `pkexec` sanitizes the
/// environment.
pub fn pick_elevator() -> Elevator {
    if is_root() {
        return Elevator::None;
    }
    if PREFER_PKEXEC.load(Ordering::Relaxed) && which("pkexec").is_some() {
        return Elevator::Pkexec;
    }
    if which("sudo").is_some() {
        return Elevator::Sudo;
    }
    if which("pkexec").is_some() {
        return Elevator::Pkexec;
    }
    Elevator::None
}

/// Ask for `pkexec` instead of `sudo` when privileges are needed.
///
/// The graphical interface calls this: `sudo` needs a terminal to ask for the
/// password, `pkexec` shows a dialog.
pub fn set_prefer_pkexec(value: bool) {
    PREFER_PKEXEC.store(value, Ordering::Relaxed);
}

/// True when `pkexec` is the mechanism that will be used.
pub fn uses_pkexec() -> bool {
    matches!(pick_elevator(), Elevator::Pkexec)
}

/// Can `sudo` run without asking for a password?
pub fn sudo_noninteractive() -> bool {
    if which("sudo").is_none() {
        return false;
    }
    Command::new("sudo")
        .args(["-n", "true"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// A command to execute, possibly with privilege requirements.
#[derive(Clone, Debug)]
pub struct Cmd {
    pub program: String,
    pub args: Vec<String>,
    /// Needs root to succeed.
    pub needs_root: bool,
    /// Extra environment variables applied to the child process.
    pub env: Vec<(String, String)>,
    /// Move the first argument to the trash instead of running a program.
    ///
    /// A file of the user is never deleted outright, and the move is done by
    /// this process: no shell, no quoting, no `rm`.
    pub trash: bool,
}

impl Cmd {
    pub fn new<S: AsRef<str>>(program: &str, args: &[S], needs_root: bool) -> Self {
        Cmd {
            program: program.to_string(),
            args: args.iter().map(|s| s.as_ref().to_string()).collect(),
            needs_root,
            env: Vec::new(),
            trash: false,
        }
    }

    /// A command that moves one path to the trash of the user.
    pub fn to_trash(path: &str) -> Self {
        Cmd {
            program: "trash".to_string(),
            args: vec![path.to_string()],
            needs_root: false,
            env: Vec::new(),
            trash: true,
        }
    }

    pub fn with_env(mut self, key: &str, value: &str) -> Self {
        self.env.push((key.to_string(), value.to_string()));
        self
    }

    /// The command as it would be typed into a shell (for dry-run display).
    pub fn display(&self) -> String {
        if self.trash {
            return format!(
                "trash {}",
                shell_quote(self.args.first().map(String::as_str).unwrap_or(""))
            );
        }
        let mut parts = vec![shell_quote(&self.program)];
        for a in &self.args {
            parts.push(shell_quote(a));
        }
        parts.join(" ")
    }

    /// The command including the privilege escalation prefix.
    pub fn display_full(&self) -> String {
        if self.trash {
            return self.display();
        }
        match self.resolve_elevation() {
            Ok((program, args)) => {
                let mut parts = vec![shell_quote(&program)];
                for a in &args {
                    parts.push(shell_quote(a));
                }
                parts.join(" ")
            }
            Err(_) => self.display(),
        }
    }

    /// Run the command, escalating privileges when required.
    pub fn run(&self) -> Result<(), String> {
        if self.trash {
            return self.run_trash();
        }
        let (program, args) = self.resolve_elevation()?;
        let mut cmd = Command::new(&program);
        cmd.args(&args);
        for (k, v) in &self.env {
            cmd.env(k, v);
        }
        cmd.stdin(Stdio::inherit());
        cmd.stdout(Stdio::inherit());
        cmd.stderr(Stdio::inherit());
        let mut child = cmd.spawn().map_err(|e| format!("{program}: {e}"))?;
        let status = wait_deadline(&mut child, &program)?;
        if status.success() {
            Ok(())
        } else {
            let code = status.code().unwrap_or(-1);
            Err(format!("{} exited with status {code}", self.program))
        }
    }

    /// Run the command and collect what it printed.
    ///
    /// The graphical interface uses this: there is no terminal to write to, so
    /// the output of the package manager is shown in a panel of the window.
    /// Standard input is closed, so the command must not ask for anything;
    /// every removal command passes the flag that answers by itself.
    pub fn run_captured(&self) -> Result<String, String> {
        if self.trash {
            return self.run_trash().map(|_| String::new());
        }
        let (program, args) = self.resolve_elevation()?;
        let mut cmd = Command::new(&program);
        cmd.args(&args);
        for (k, v) in &self.env {
            cmd.env(k, v);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| format!("{program}: {e}"))?;
        let mut stdout = child.stdout.take();
        let mut stderr = child.stderr.take();
        let out_handle = std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(pipe) = stdout.as_mut() {
                use std::io::Read;
                let _ = pipe.read_to_end(&mut buf);
            }
            buf
        });
        let err_handle = std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(pipe) = stderr.as_mut() {
                use std::io::Read;
                let _ = pipe.read_to_end(&mut buf);
            }
            buf
        });
        let status = wait_deadline(&mut child, &program);
        // The readers are joined before a timeout is reported: a stopped
        // command must not leave a thread reading a pipe of a process that
        // is already gone.
        let out = out_handle.join().unwrap_or_default();
        let err = err_handle.join().unwrap_or_default();
        let status = status?;
        let mut text = String::from_utf8_lossy(&out).into_owned();
        let err = String::from_utf8_lossy(&err);
        if !err.trim().is_empty() {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(err.trim_end());
        }
        if status.success() {
            Ok(text.trim_end().to_string())
        } else {
            let code = status.code().unwrap_or(-1);
            if text.trim().is_empty() {
                Err(format!("{} exited with status {code}", self.program))
            } else {
                Err(text.trim_end().to_string())
            }
        }
    }

    /// Move the path of a trash command, without a shell and without root.
    fn run_trash(&self) -> Result<(), String> {
        let path = self
            .args
            .first()
            .ok_or_else(|| "no path to move to the trash".to_string())?;
        crate::trash::move_to_trash(std::path::Path::new(path))
    }

    fn resolve_elevation(&self) -> Result<(String, Vec<String>), String> {
        if !self.needs_root || is_root() {
            return Ok((self.program.clone(), self.args.clone()));
        }
        match pick_elevator() {
            Elevator::None => Err(
                "this operation requires root privileges, but neither sudo nor pkexec was found"
                    .to_string(),
            ),
            Elevator::Sudo => {
                let mut args = vec!["--".to_string(), self.program.clone()];
                args.extend(self.args.iter().cloned());
                Ok(("sudo".to_string(), args))
            }
            Elevator::Pkexec => {
                // pkexec wipes the environment, so re-inject the session bits.
                let mut inner = vec![self.program.clone()];
                inner.extend(self.args.iter().cloned());
                let mut args = vec!["env".to_string()];
                for key in [
                    "XDG_RUNTIME_DIR",
                    "DISPLAY",
                    "XAUTHORITY",
                    "DBUS_SESSION_BUS_ADDRESS",
                ] {
                    if let Some(v) = std::env::var_os(key) {
                        args.push(format!("{key}={}", v.to_string_lossy()));
                    }
                }
                args.extend(inner);
                Ok(("pkexec".to_string(), args))
            }
        }
    }

    /// Run a command and call `on_line` for every line it prints.
    ///
    /// The graphical interface uses this to follow a removal as it happens: each
    /// line of the package manager is one step further in the progress of the
    /// window. Both pipes are read in threads of their own, because a pipe nobody
    /// reads fills up and stops the command.
    pub fn run_streaming<F>(&self, mut on_line: F) -> Result<(), String>
    where
        F: FnMut(&str),
    {
        use std::sync::mpsc;

        if self.trash {
            let path = self.args.first().map(String::as_str).unwrap_or("");
            self.run_trash()?;
            if !path.is_empty() {
                on_line(&format!("moved to Trash: {path}"));
            }
            return Ok(());
        }
        let (program, args) = self.resolve_elevation()?;
        let mut child = Command::new(&program)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{program}: {e}"))?;

        let (sender, receiver) = mpsc::channel::<String>();
        // The last lines of the command are kept: when it fails, the reason
        // is usually in them, and the window shows them instead of only the
        // exit status.
        let mut tail: std::collections::VecDeque<String> = std::collections::VecDeque::new();
        let mut readers: Vec<std::thread::JoinHandle<()>> = Vec::new();
        if let Some(pipe) = child.stdout.take() {
            let sender = sender.clone();
            readers.push(std::thread::spawn(move || read_lines(pipe, &sender)));
        }
        if let Some(pipe) = child.stderr.take() {
            let sender = sender.clone();
            readers.push(std::thread::spawn(move || read_lines(pipe, &sender)));
        }
        drop(sender);
        let deadline = Instant::now() + REMOVAL_TIMEOUT;

        let status = loop {
            // Everything the command has printed so far.
            for line in receiver.try_iter() {
                if tail.len() >= 40 {
                    tail.pop_front();
                }
                tail.push_back(line.clone());
                on_line(&line);
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        for reader in readers {
                            let _ = reader.join();
                        }
                        for line in receiver.try_iter() {
                            if tail.len() >= 40 {
                                tail.pop_front();
                            }
                            tail.push_back(line);
                        }
                        let mut message = format!(
                            "{program} timed out after {} minutes and was stopped",
                            REMOVAL_TIMEOUT.as_secs() / 60
                        );
                        append_tail(&mut message, &tail);
                        return Err(message);
                    }
                    std::thread::sleep(Duration::from_millis(4));
                }
                Err(e) => return Err(format!("{program}: {e}")),
            }
        };

        for reader in readers {
            let _ = reader.join();
        }
        for line in receiver.try_iter() {
            if tail.len() >= 40 {
                tail.pop_front();
            }
            tail.push_back(line.clone());
            on_line(&line);
        }

        if status.success() {
            Ok(())
        } else {
            let code = status.code().unwrap_or(-1);
            // A dismissal of the password dialog is not a failure of the
            // package manager: say what actually happened.
            let mut message = if program == "pkexec" && code == 126 {
                "the removal was cancelled: no password was given".to_string()
            } else if program == "pkexec" && code == 127 {
                "authorization failed: the removal did not run".to_string()
            } else {
                format!("{program} exited with status {code}")
            };
            append_tail(&mut message, &tail);
            Err(message)
        }
    }
}

/// Add the last lines a command printed to the message that says it failed.
///
/// The window has only one line for a message, so the tail is bounded and
/// each line is trimmed: enough to name the error of the package manager,
/// not a whole terminal.
fn append_tail(message: &mut String, tail: &std::collections::VecDeque<String>) {
    let lines: Vec<&str> = tail
        .iter()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .collect();
    if lines.is_empty() {
        return;
    }
    message.push_str(": ");
    message.push_str(&lines.join(" | "));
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
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null());
    for (key, value) in env {
        command.env(key, value);
    }
    let out: Output = command.output().map_err(|e| format!("{program}: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let msg = stderr.trim();
        if msg.is_empty() {
            return Err(format!(
                "{program} failed with status {}",
                out.status.code().unwrap_or(-1)
            ));
        }
        return Err(msg.to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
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
        .stderr(Stdio::piped());
    for (key, value) in env {
        command.env(key, value);
    }
    let mut child = command.spawn().map_err(|e| format!("{program}: {e}"))?;

    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let out_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(p) = stdout_pipe.as_mut() {
            use std::io::Read;
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });
    let err_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(p) = stderr_pipe.as_mut() {
            use std::io::Read;
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_handle.join();
                    let _ = err_handle.join();
                    return Err(format!("{program} timed out after {}s", timeout.as_secs()));
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(e) => return Err(format!("{program}: {e}")),
        }
    };

    let out = out_handle.join().unwrap_or_default();
    let err = err_handle.join().unwrap_or_default();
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

/// Read the lines of a pipe and send them, so that two pipes can be read at
/// the same time without one of them filling up and stopping the command.
fn read_lines<R: std::io::Read>(pipe: R, sender: &std::sync::mpsc::Sender<String>) {
    use std::io::BufRead;
    let mut reader = std::io::BufReader::new(pipe);
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let text = line.trim_end().to_string();
                if !text.is_empty() && sender.send(text).is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
}

/// Run a command and capture stdout, ignoring failures (returns empty string).
pub fn capture_lossy(program: &str, args: &[&str]) -> String {
    capture(program, args).unwrap_or_default()
}

/// Run a command and give back what it printed, whatever its exit status.
///
/// Some tools answer with a failure status when part of what was asked is
/// missing — `dpkg -S` when one of the paths belongs to nothing — while the
/// answer they gave is still useful and must be read.
pub fn capture_partial(program: &str, args: &[&str]) -> String {
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output();
    match output {
        Ok(out) => String::from_utf8_lossy(&out.stdout).into_owned(),
        Err(_) => String::new(),
    }
}

/// Quote a single argument for shell display.
pub fn shell_quote(s: &str) -> String {
    let safe = !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:=@+,%^".contains(c));
    if safe {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

/// Join a program and args into a printable command line.
pub fn join_cmd(program: &str, args: &[String]) -> String {
    let mut parts = vec![shell_quote(program)];
    for a in args {
        parts.push(shell_quote(a));
    }
    parts.join(" ")
}
