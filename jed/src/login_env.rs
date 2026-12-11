//! The user's login shell environment for a jed-gui started by launchd (Finder, the Dock, `open`),
//! which has a bare `PATH` without Homebrew or the user's own tools: language servers, git and
//! tasks wouldn't find them. [`import`] runs `$SHELL -l -i -c` once, parses the `env -0` it prints
//! between markers and sets the result in the process. Skipped from a terminal, where the
//! environment is already the user's (including the detached copy of a terminal launch).
//!
//! Blocking, and fine here: it runs from `Process::start` before the runtime, the logging thread
//! or any window exist, so nothing waits on it but the launch itself (bounded by `TIMEOUT`).

use std::ffi::OsString;
use std::io::Read;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::process::{Command, Stdio};
use std::time::Duration;

const START: &[u8] = b"__JED_ENV_START__";
const END: &[u8] = b"__JED_ENV_END__";
/// How long the shell may take (its rc files may be slow or wait for input).
const TIMEOUT: Duration = Duration::from_secs(5);
/// Variables the process keeps as launchd gave them: the shell's own per-session state, and `TERM`
/// (there is no terminal).
const KEEP: &[&str] = &["PWD", "OLDPWD", "SHLVL", "_", "TERM", "TERM_PROGRAM", "TERM_SESSION_ID"];

/// Whether to import: a jed-gui with no terminal on stdin or stderr that wasn't re-run by a terminal
/// launch (`foreground`, `JED_GUI_FOREGROUND`: that copy inherited the terminal's environment).
pub fn should_import(gui: bool, stdin_tty: bool, stderr_tty: bool, foreground: bool) -> bool {
    gui && !stdin_tty && !stderr_tty && !foreground
}

/// The variables in `out`, the shell's stdout: everything between the first start marker and the
/// last end marker (rc files may print before and after), `KEY=VALUE` entries separated by NUL.
/// `None` without both markers.
pub fn parse_env(out: &[u8]) -> Option<Vec<(OsString, OsString)>> {
    let start = find(out, START)? + START.len();
    let end = rfind(out, END)?;
    let body = out.get(start..end)?;
    Some(
        body.split(|&b| b == 0)
            .filter_map(|entry| {
                let eq = entry.iter().position(|&b| b == b'=')?;
                (eq > 0).then(|| {
                    (
                        OsString::from_vec(entry[..eq].to_vec()),
                        OsString::from_vec(entry[eq + 1..].to_vec()),
                    )
                })
            })
            .collect(),
    )
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn rfind(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).rposition(|w| w == needle)
}

/// `vars` without the ones the process keeps (`KEEP`) and without `JED_*`.
pub fn importable(vars: Vec<(OsString, OsString)>) -> Vec<(OsString, OsString)> {
    vars.into_iter()
        .filter(|(k, _)| {
            let k = k.as_bytes();
            !KEEP.iter().any(|keep| keep.as_bytes() == k) && !k.starts_with(b"JED_")
        })
        .collect()
}

/// The login shell's environment: `shell -l -i -c`, killed after `TIMEOUT`.
///
/// Blocking: waits for the shell.
fn read(shell: &str) -> Result<Vec<(OsString, OsString)>, String> {
    let script = "printf '%s' __JED_ENV_START__; env -0; printf '%s' __JED_ENV_END__";
    let mut child = Command::new(shell)
        .args(["-l", "-i", "-c", script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("can't run {shell}: {e}"))?;
    let mut stdout = child.stdout.take().ok_or("no stdout")?;
    // The reader sends what it has read once the end marker is in (or at EOF): a daemon an rc file
    // started can hold the pipe open after the shell exits, so we never wait for EOF alone.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut out, mut chunk) = (Vec::new(), [0u8; 8192]);
        while let Ok(n) = stdout.read(&mut chunk) {
            if n == 0 {
                break;
            }
            out.extend_from_slice(&chunk[..n]);
            if out.ends_with(END) {
                break;
            }
        }
        let _ = tx.send(out);
    });
    let got = rx.recv_timeout(TIMEOUT);
    // Never leave the shell running (a hung one, or one still exiting), and reap it.
    let _ = child.kill();
    let _ = child.wait();
    match got {
        Ok(out) => parse_env(&out).ok_or_else(|| format!("{shell} printed no environment")),
        Err(_) => Err(format!("{shell} took more than {}s", TIMEOUT.as_secs())),
    }
}

/// The shell to ask: `$SHELL`, else the platform's default.
fn shell(var: Option<OsString>) -> String {
    var.and_then(|s| s.into_string().ok())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if cfg!(target_os = "macos") {
                "/bin/zsh"
            } else {
                "/bin/sh"
            }
            .into()
        })
}

/// Imports the login shell's environment into this process. `Err` is a warning to log once logging
/// is up (the environment stays as it was).
///
/// Blocking: call before the runtime and before any other thread exists.
pub fn import() -> Result<usize, String> {
    let vars = importable(read(&shell(std::env::var_os("SHELL")))?);
    let n = vars.len();
    for (k, v) in vars {
        // SAFETY: called from `Process::start` before the tokio runtime, the logging appender or
        // any window thread exists (`read`'s reader thread only reads a pipe and has finished with
        // the result, or we returned `Err` before getting here), so no other thread touches the
        // environment.
        unsafe { std::env::set_var(k, v) };
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(k: &str, v: &str) -> (OsString, OsString) {
        (k.into(), v.into())
    }

    #[test]
    fn parses_nul_separated_entries_between_markers() {
        let out = b"__JED_ENV_START__PATH=/opt/homebrew/bin:/usr/bin\0HOME=/Users/alice\0__JED_ENV_END__";
        assert_eq!(
            parse_env(out).unwrap(),
            vec![pair("PATH", "/opt/homebrew/bin:/usr/bin"), pair("HOME", "/Users/alice")]
        );
    }

    #[test]
    fn ignores_junk_the_rc_files_print() {
        let out = b"Last login: today\nwelcome __JED_ENV_END__ x\n__JED_ENV_START__A=1\0B=2\0__JED_ENV_END__\nbye\n";
        assert_eq!(parse_env(out).unwrap(), vec![pair("A", "1"), pair("B", "2")]);
    }

    #[test]
    fn values_keep_newlines_and_equals_signs() {
        let out = b"__JED_ENV_START__A=x=y\0B=line1\nline2\0C=\0__JED_ENV_END__";
        assert_eq!(
            parse_env(out).unwrap(),
            vec![pair("A", "x=y"), pair("B", "line1\nline2"), pair("C", "")]
        );
    }

    #[test]
    fn skips_entries_without_a_key() {
        let out = b"__JED_ENV_START__\0=oops\0noequals\0K=v\0__JED_ENV_END__";
        assert_eq!(parse_env(out).unwrap(), vec![pair("K", "v")]);
    }

    #[test]
    fn missing_markers_or_empty_environment() {
        assert_eq!(parse_env(b"__JED_ENV_START__A=1\0"), None, "no end marker");
        assert_eq!(parse_env(b"A=1\0__JED_ENV_END__"), None, "no start marker");
        assert_eq!(
            parse_env(b"__JED_ENV_END__ __JED_ENV_START__"),
            None,
            "end before start"
        );
        assert_eq!(parse_env(b"__JED_ENV_START____JED_ENV_END__").unwrap(), vec![]);
    }

    #[test]
    fn keeps_the_process_own_variables() {
        let vars = vec![
            pair("PATH", "/opt/homebrew/bin"),
            pair("PWD", "/Users/alice"),
            pair("SHLVL", "2"),
            pair("TERM", "xterm"),
            pair("JED_GUI_FOREGROUND", "1"),
            pair("LANG", "en_US.UTF-8"),
        ];
        assert_eq!(
            importable(vars),
            vec![pair("PATH", "/opt/homebrew/bin"), pair("LANG", "en_US.UTF-8")]
        );
    }

    #[test]
    fn imports_only_from_a_gui_without_a_terminal() {
        assert!(should_import(true, false, false, false), "Finder");
        assert!(!should_import(true, true, false, false), "terminal stdin");
        assert!(!should_import(true, false, true, false), "terminal stderr");
        assert!(
            !should_import(true, false, false, true),
            "detached copy of a terminal launch"
        );
        assert!(!should_import(false, false, false, false), "the terminal UI");
    }

    #[test]
    fn shell_falls_back_to_the_platform_default() {
        assert_eq!(shell(Some("/bin/bash".into())), "/bin/bash");
        assert!(shell(None).starts_with("/bin/"));
        assert!(shell(Some("".into())).starts_with("/bin/"));
    }

    /// Runs a script of our own as the "shell" (not the user's `$SHELL`: its rc files vary): one
    /// that leaves a background process holding the pipe must not make `read` wait for EOF.
    #[test]
    fn read_returns_when_a_daemon_holds_the_pipe_open() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fakeshell");
        std::fs::write(
            &path,
            "#!/bin/sh\nsleep 20 &\nprintf '__JED_ENV_START__A=1\\0__JED_ENV_END__'\n",
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        let vars = read(path.to_str().unwrap()).unwrap();
        assert_eq!(vars, vec![pair("A", "1")]);
    }
}
