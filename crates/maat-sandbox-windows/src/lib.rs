//! Confines a plugin on Windows.
//!
//! The plugin runs in the `maat.plugin` `AppContainer`: it can read only what
//! grants the container access (system directories, and the repository and
//! declared paths, which MAAT grants), write only to the paths MAAT grants for
//! writing, and reach the network only when its policy allows. A job object
//! kills its whole process tree when MAAT stops waiting, caps the number of
//! processes and denies the clipboard and other desktop state.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

#[cfg(windows)]
mod windows;

pub const PROFILE: &str = "maat.plugin";
pub const MAX_PROCESSES: u32 = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The confinement could not be set up; nothing was started.
    Unavailable(String),
    /// The plugin could not be started or waited for inside the confinement.
    Failed(String),
}

#[derive(Debug, Clone, Copy)]
pub struct Confinement<'a> {
    pub read: &'a [PathBuf],
    pub write: &'a [PathBuf],
    pub network: bool,
}

/// Runs `program` confined and returns its exit code.
#[cfg(windows)]
pub fn run(
    confinement: &Confinement<'_>,
    program: &OsStr,
    args: &[OsString],
) -> Result<u32, Error> {
    windows::run(confinement, program, args)
}

#[cfg(not(windows))]
pub fn run(
    _confinement: &Confinement<'_>,
    _program: &OsStr,
    _args: &[OsString],
) -> Result<u32, Error> {
    Err(Error::Unavailable(
        "AppContainer confinement is only available on Windows".into(),
    ))
}

/// Appends `arg` to a command line so that `CommandLineToArgvW` and the C
/// runtime read it back unchanged.
pub fn append_arg(line: &mut Vec<u16>, arg: &[u16]) {
    const QUOTE: u16 = b'"' as u16;
    const BACKSLASH: u16 = b'\\' as u16;
    if !line.is_empty() {
        line.push(u16::from(b' '));
    }
    let plain = !arg.is_empty()
        && !arg
            .iter()
            .any(|&c| matches!(c, 0x20 | 0x09 | 0x0A | 0x0B) || c == QUOTE);
    if plain {
        line.extend_from_slice(arg);
        return;
    }
    line.push(QUOTE);
    let mut backslashes = 0;
    for &c in arg {
        if c == BACKSLASH {
            backslashes += 1;
            continue;
        }
        let escaped = if c == QUOTE {
            backslashes * 2 + 1
        } else {
            backslashes
        };
        line.extend(std::iter::repeat_n(BACKSLASH, escaped));
        line.push(c);
        backslashes = 0;
    }
    line.extend(std::iter::repeat_n(BACKSLASH, backslashes * 2));
    line.push(QUOTE);
}

/// Whether a program may be started directly. Batch files and scripts are
/// run by an interpreter whose own quoting rules MAAT does not reproduce.
pub fn is_executable(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|e| e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("com"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(args: &[&str]) -> String {
        let mut out = Vec::new();
        for arg in args {
            append_arg(&mut out, &arg.encode_utf16().collect::<Vec<_>>());
        }
        String::from_utf16(&out).unwrap()
    }

    #[test]
    fn arguments_survive_the_command_line() {
        assert_eq!(
            line(&["cmd.exe", "/d", "/c", "probe.cmd"]),
            "cmd.exe /d /c probe.cmd"
        );
        assert_eq!(
            line(&["C:\\Program Files\\x.exe"]),
            "\"C:\\Program Files\\x.exe\""
        );
        assert_eq!(line(&["a", ""]), "a \"\"");
        assert_eq!(line(&["say \"hi\""]), "\"say \\\"hi\\\"\"");
        assert_eq!(
            line(&["C:\\dir with space\\"]),
            "\"C:\\dir with space\\\\\""
        );
        assert_eq!(line(&["a\\\\\"b"]), "\"a\\\\\\\\\\\"b\"");
        assert_eq!(line(&["C:\\plain\\path"]), "C:\\plain\\path");
    }

    #[test]
    fn only_executables_start_directly() {
        assert!(is_executable(std::path::Path::new("C:\\x\\tool.EXE")));
        assert!(is_executable(std::path::Path::new("tool.com")));
        assert!(!is_executable(std::path::Path::new("npx.cmd")));
        assert!(!is_executable(std::path::Path::new("run.bat")));
        assert!(!is_executable(std::path::Path::new("tool")));
    }

    #[test]
    #[cfg(not(windows))]
    fn elsewhere_it_is_unavailable() {
        let c = Confinement {
            read: &[],
            write: &[],
            network: false,
        };
        assert!(matches!(
            run(&c, OsStr::new("x"), &[]),
            Err(Error::Unavailable(_))
        ));
    }
}
