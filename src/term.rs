//! Terminal control: raw mode and key decoding, without external crates.
//!
//! Raw mode is enabled through `stty`, which keeps the binary dependency
//! free. The previous terminal state is saved and restored on drop, so the
//! terminal is never left broken — even on panic.

use std::io::{IsTerminal, Read};
use std::process::{Command, Stdio};

/// A decoded key press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Esc,
    Backspace,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    CtrlC,
    CtrlU,
    CtrlD,
    Char(char),
    Unknown,
}

/// Restores the terminal settings when dropped.
pub struct RawMode {
    saved: Option<String>,
}

impl RawMode {
    /// Switch the terminal into raw mode. Returns `None` when stdin is not a
    /// terminal or `stty` is unavailable.
    pub fn enable() -> Option<RawMode> {
        if !std::io::stdin().is_terminal() {
            return None;
        }
        let saved = Command::new("stty")
            .arg("-g")
            .stdin(Stdio::inherit())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string());

        let ok = Command::new("stty")
            .args(["raw", "-echo"])
            .stdin(Stdio::inherit())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);

        if !ok {
            return None;
        }
        Some(RawMode { saved })
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        match &self.saved {
            Some(state) => {
                let _ = Command::new("stty")
                    .arg(state)
                    .stdin(Stdio::inherit())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            None => {
                let _ = Command::new("stty")
                    .arg("sane")
                    .stdin(Stdio::inherit())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        }
    }
}

/// Reads and decodes key presses from stdin.
pub struct Keys {
    buf: Vec<u8>,
}

impl Default for Keys {
    fn default() -> Self {
        Keys::new()
    }
}

impl Keys {
    pub fn new() -> Self {
        Keys { buf: Vec::new() }
    }

    /// Read the next key. Blocks until a key is available.
    pub fn read_key(&mut self) -> Key {
        if self.buf.is_empty() {
            self.fill();
        }
        if self.buf.is_empty() {
            return Key::Unknown;
        }
        let b = self.buf.remove(0);
        match b {
            0x1b => self.escape(),
            b'\r' | b'\n' => Key::Enter,
            0x7f | 0x08 => Key::Backspace,
            0x03 => Key::CtrlC,
            0x15 => Key::CtrlU,
            0x04 => Key::CtrlD,
            0x01 => Key::Home,
            0x05 => Key::End,
            b if b < 0x20 => Key::Unknown,
            b => {
                // Re-assemble a UTF-8 sequence.
                let len = utf8_len(b);
                if len == 1 {
                    return Key::Char(b as char);
                }
                let mut bytes = vec![b];
                while bytes.len() < len {
                    if self.buf.is_empty() {
                        self.fill();
                    }
                    match self.buf.first() {
                        Some(_) => bytes.push(self.buf.remove(0)),
                        None => break,
                    }
                }
                match std::str::from_utf8(&bytes) {
                    Ok(s) => match s.chars().next() {
                        Some(c) => Key::Char(c),
                        None => Key::Unknown,
                    },
                    Err(_) => Key::Unknown,
                }
            }
        }
    }

    /// Decode what follows an ESC byte.
    fn escape(&mut self) -> Key {
        if self.buf.is_empty() {
            // A lone ESC is the escape key.
            return Key::Esc;
        }
        match self.buf[0] {
            b'[' | b'O' => {
                self.buf.remove(0);
                if self.buf.is_empty() {
                    self.fill();
                }
                let code = if self.buf.is_empty() {
                    return Key::Unknown;
                } else {
                    self.buf.remove(0)
                };
                match code {
                    b'A' => Key::Up,
                    b'B' => Key::Down,
                    b'C' => Key::Right,
                    b'D' => Key::Left,
                    b'H' => Key::Home,
                    b'F' => Key::End,
                    b'5' => {
                        self.skip_until_final();
                        Key::PageUp
                    }
                    b'6' => {
                        self.skip_until_final();
                        Key::PageDown
                    }
                    b'1' | b'3' | b'4' | b'7' | b'8' => {
                        self.skip_until_final();
                        Key::Unknown
                    }
                    _ => Key::Unknown,
                }
            }
            _ => Key::Esc,
        }
    }

    fn skip_until_final(&mut self) {
        while let Some(c) = self.buf.first() {
            let c = *c;
            self.buf.remove(0);
            if c.is_ascii_alphabetic() {
                break;
            }
        }
    }

    fn fill(&mut self) {
        let mut chunk = [0u8; 64];
        let n = std::io::stdin().read(&mut chunk).unwrap_or(0);
        self.buf.extend_from_slice(&chunk[..n]);
    }
}

fn utf8_len(first: u8) -> usize {
    match first {
        0x00..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf7 => 4,
        _ => 1,
    }
}
