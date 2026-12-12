//! Writing a command the way a terminal would show it: shell quoting for
//! display and dry runs. Nothing here runs anything.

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
