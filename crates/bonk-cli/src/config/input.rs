use std::io::{self, BufRead, IsTerminal, Read};

use bonk_net::Secret;
use zeroize::Zeroizing;

use super::*;

const MAX_VALUE: usize = 4096;

pub(super) fn stdin_value() -> Result<Secret, ConfigError> {
    let stdin = io::stdin();
    let terminal = stdin.is_terminal();
    read_value(&mut stdin.lock(), terminal)
}

/// One line of at most 4096 bytes. A terminal is refused: what is typed there would be echoed and kept in
/// its scrollback.
fn read_value(input: &mut impl BufRead, terminal: bool) -> Result<Secret, ConfigError> {
    if terminal {
        return Err(invalid(
            "no VALUE given and standard input is a terminal: pipe the value in or redirect it \
             from a file"
                .to_owned(),
        ));
    }
    let limit = MAX_VALUE + "\r\n".len();
    let mut line = Zeroizing::new(Vec::with_capacity(limit));
    input
        .take(limit as u64)
        .read_until(b'\n', &mut line)
        .map_err(|e| invalid(format!("could not read standard input: {e}")))?;
    if line.is_empty() {
        return Err(invalid(
            "no VALUE given and standard input is empty".to_owned(),
        ));
    }
    let ended = line.ends_with(b"\n");
    if ended {
        line.pop();
        if line.ends_with(b"\r") {
            line.pop();
        }
    }
    if line.len() > MAX_VALUE || (!ended && line.len() == limit) {
        return Err(invalid(format!(
            "value on standard input longer than {MAX_VALUE} bytes"
        )));
    }
    if line.contains(&0) || std::str::from_utf8(&line).is_err() {
        return Err(invalid(
            "value on standard input is not text: NUL byte or invalid UTF-8".to_owned(),
        ));
    }
    String::from_utf8(std::mem::take(&mut *line))
        .map(Secret::new)
        .map_err(|_| invalid("value on standard input is not UTF-8".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(bytes: &[u8]) -> Result<String, String> {
        match read_value(&mut io::Cursor::new(bytes), false) {
            Ok(secret) => Ok(secret.expose().to_owned()),
            Err(ConfigError::Invalid(message)) => Err(message),
            Err(ConfigError::Output(e)) => Err(e.to_string()),
        }
    }

    #[test]
    fn one_line_without_its_end() {
        let longest = "a".repeat(MAX_VALUE);
        for (input, value) in [
            (&b"socks5h://u:p@h:9050\n"[..], "socks5h://u:p@h:9050"),
            (b"value\r\nsecond line\n", "value"),
            (b"no end", "no end"),
            (b"\n", ""),
            (format!("{longest}\r\n").as_bytes(), longest.as_str()),
            (longest.as_bytes(), longest.as_str()),
        ] {
            assert_eq!(read(input).as_deref(), Ok(value));
        }
    }

    #[test]
    fn refusals() {
        let too_long = "a".repeat(MAX_VALUE + 1);
        for (input, reason) in [
            (&b""[..], "empty"),
            (too_long.as_bytes(), "longer"),
            (format!("{too_long}\n").as_bytes(), "longer"),
            (b"a\0b\n", "not text"),
            (b"\xff\n", "not text"),
        ] {
            let message = read(input).err().unwrap_or_default();
            assert!(message.contains(reason), "{message}");
        }
        let terminal = read_value(&mut io::Cursor::new(&b"x\n"[..]), true);
        assert!(matches!(terminal, Err(ConfigError::Invalid(m)) if m.contains("terminal")));
    }
}
