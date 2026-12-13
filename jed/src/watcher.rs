//! File watching. notify's callback is synchronous; it forwards paths into the app's channel.

use std::path::{Path, PathBuf};

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};

/// Stops watching when dropped.
pub struct Watcher {
    inner: RecommendedWatcher,
}

impl Watcher {
    /// Also watches `path` (recursively), reporting through the same callback: the git
    /// directory when it's outside the workspace root.
    pub fn watch(&mut self, path: &Path) -> notify::Result<()> {
        self.inner.watch(path, RecursiveMode::Recursive)
    }

    /// Also watches `path`'s direct children, not its subdirectories: the user config directory,
    /// whose `settings.toml` and `keybindings.toml` reload live (its `languages/` don't).
    pub fn watch_dir(&mut self, path: &Path) -> notify::Result<()> {
        self.inner.watch(path, RecursiveMode::NonRecursive)
    }
}

/// A `RecommendedWatcher` that doesn't follow symbolic links when watching recursively: a
/// large root such as `$HOME` holds link loops (a container's `/sys`), which notify would walk
/// into watch by watch. In tests it waits (up to 30 s) for a free inotify instance
/// when the per-user limit (`fs.inotify.max_user_instances`, often 128) is used up: several
/// parallel test runs each start hundreds of watching apps, and a test whose watcher failed
/// would wait out its settle for events that never come.
fn new_watcher(handler: impl notify::EventHandler + Clone) -> notify::Result<RecommendedWatcher> {
    #[cfg(test)]
    {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            match RecommendedWatcher::new(handler.clone(), config()) {
                Err(e) if out_of_instances(&e) && std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                r => return r,
            }
        }
    }
    #[cfg(not(test))]
    RecommendedWatcher::new(handler, config())
}

fn config() -> notify::Config {
    notify::Config::default().with_follow_symlinks(false)
}

/// How many watch errors are logged one by one before they are only counted.
const ERRORS_LOGGED: u32 = 10;
/// How often, at most, the count of the errors not logged is.
const ERROR_SUMMARY_EVERY: Duration = Duration::from_secs(30);

/// Rate-limits a watcher's `watch error` warnings: a recursive watch of a large root can fail
/// on hundreds of thousands of entries (permissions, vanished files), each a log line. The first
/// `ERRORS_LOGGED` are logged; after that, the next error at least `ERROR_SUMMARY_EVERY` after
/// the last summary logs how many were held back since, with its own text.
#[derive(Clone, Default)]
struct ErrorLog(Arc<Mutex<ErrorCount>>);

#[derive(Default)]
struct ErrorCount {
    logged: u32,
    held: u64,
    last_summary: Option<Instant>,
}

impl ErrorLog {
    fn report(&self, e: &notify::Error) {
        if let Some(line) = self.line(e, Instant::now()) {
            tracing::warn!("{line}");
        }
    }

    /// The line to log for `e` at `now`, if any.
    fn line(&self, e: &notify::Error, now: Instant) -> Option<String> {
        let mut c = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if c.logged < ERRORS_LOGGED {
            c.logged += 1;
            if c.logged == ERRORS_LOGGED {
                c.last_summary = Some(now);
                return Some(format!("watch error: {e} (further watch errors are counted)"));
            }
            return Some(format!("watch error: {e}"));
        }
        c.held += 1;
        if c.last_summary
            .is_some_and(|t| now.duration_since(t) < ERROR_SUMMARY_EVERY)
        {
            return None;
        }
        let held = std::mem::take(&mut c.held);
        c.last_summary = Some(now);
        Some(format!("{held} more watch errors, the latest: {e}"))
    }
}

/// EMFILE from `inotify_init`: the user's inotify instances are all in use.
#[cfg(test)]
fn out_of_instances(e: &notify::Error) -> bool {
    matches!(&e.kind, notify::ErrorKind::Io(io) if io.raw_os_error() == Some(24))
}

/// Whether `root` is the user's home directory (`home`, normally `std::env::home_dir()`), compared
/// after resolving symlinks: a workspace there isn't watched recursively, as that would watch
/// everything under `$HOME` (and use up inotify watches on Linux).
pub fn is_home(root: &Path, home: Option<&Path>) -> bool {
    let Some(home) = home.filter(|h| !h.as_os_str().is_empty()) else {
        return false;
    };
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    canon(root) == canon(home)
}

/// Watches `root` recursively, or, with `None` (the workspace is `$HOME`), nothing yet: further
/// paths are added with `Watcher::watch` / `watch_dir`. Blocking: call from spawn_blocking (the
/// first watch walks the whole tree, which takes seconds on a large root).
pub fn start(root: Option<&Path>, on_change: impl Fn(Vec<PathBuf>) + Send + Sync + 'static) -> notify::Result<Watcher> {
    let on_change = std::sync::Arc::new(on_change);
    let errors = ErrorLog::default();
    let mut w = new_watcher(move |res: notify::Result<notify::Event>| match res {
        Ok(ev) if !matches!(ev.kind, EventKind::Access(_)) => on_change(ev.paths),
        Ok(_) => {}
        Err(e) => errors.report(&e),
    })?;
    if let Some(root) = root {
        w.watch(root, RecursiveMode::Recursive)?;
    }
    Ok(Watcher { inner: w })
}

/// Watches only `file` (single file mode): its directory, not recursively — editors save by
/// renaming over the file, which a watch on its inode would miss — with only `file`'s events let
/// through, plus `config_dir`'s direct children (the user's `settings.toml` / `keybindings.toml`,
/// which reload live; `config_dir` itself is watched by `Watcher::watch_dir`).
pub fn start_file(
    file: &Path,
    config_dir: &Path,
    on_change: impl Fn(Vec<PathBuf>) + Send + Sync + 'static,
) -> notify::Result<Watcher> {
    let on_change = std::sync::Arc::new(on_change);
    let dir = file.parent().unwrap_or(Path::new("/")).to_path_buf();
    let target = file.to_path_buf();
    let config = config_dir.to_path_buf();
    let errors = ErrorLog::default();
    let mut w = new_watcher(move |res: notify::Result<notify::Event>| match res {
        Ok(ev) if !matches!(ev.kind, EventKind::Access(_)) => {
            let paths: Vec<PathBuf> = ev
                .paths
                .into_iter()
                .filter(|p| *p == target || p.parent().is_some_and(|d| d == config.as_path()))
                .collect();
            if !paths.is_empty() {
                on_change(paths);
            }
        }
        Ok(_) => {}
        Err(e) => errors.report(&e),
    })?;
    w.watch(&dir, RecursiveMode::NonRecursive)?;
    Ok(Watcher { inner: w })
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "linux")]
    use std::sync::mpsc;

    use super::*;

    fn error() -> notify::Error {
        notify::Error::generic("boom")
    }

    #[test]
    fn watch_errors_are_logged_then_counted() {
        let log = ErrorLog::default();
        let t0 = Instant::now();
        let lines: Vec<_> = (0..ERRORS_LOGGED).map(|_| log.line(&error(), t0)).collect();
        assert!(lines.iter().all(Option::is_some), "{lines:?}");
        assert!(lines.last().unwrap().as_ref().unwrap().contains("counted"));
        for _ in 0..1000 {
            assert_eq!(log.line(&error(), t0 + Duration::from_secs(1)), None);
        }
        let summary = log.line(&error(), t0 + ERROR_SUMMARY_EVERY).unwrap();
        assert!(summary.starts_with("1001 more watch errors, the latest: "), "{summary}");
        assert_eq!(
            log.line(&error(), t0 + ERROR_SUMMARY_EVERY + Duration::from_secs(1)),
            None
        );
    }

    /// A link to a folder outside the root isn't followed: a change there reports nothing. The
    /// outside file is written first, so an event for it (one inotify queue) would come before
    /// the root's.
    #[cfg(target_os = "linux")]
    #[test]
    fn recursive_watch_does_not_follow_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let outside = tmp.path().join("outside");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let _w = start(Some(&root), move |paths| {
            let _ = tx.lock().unwrap().send(paths);
        })
        .unwrap();
        std::fs::write(outside.join("away.txt"), "x").unwrap();
        std::fs::write(root.join("here.txt"), "x").unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let paths = rx
                .recv_timeout(deadline - Instant::now())
                .expect("no event for here.txt");
            assert!(!paths.iter().any(|p| p.ends_with("away.txt")), "{paths:?}");
            if paths.iter().any(|p| p.ends_with("here.txt")) {
                break;
            }
        }
    }

    #[test]
    fn is_home_matches_only_the_home_directory() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let sub = home.join("project");
        std::fs::create_dir_all(&sub).unwrap();
        assert!(is_home(&home, Some(&home)));
        assert!(
            is_home(&home.join("project/.."), Some(&home)),
            "compared after resolving"
        );
        assert!(!is_home(&sub, Some(&home)));
        assert!(!is_home(dir.path(), Some(&home)), "an ancestor of home is not home");
        assert!(!is_home(&home, None));
        assert!(!is_home(&home, Some(Path::new(""))));
    }

    /// `start(None, ..)` watches no root: only what `watch_dir` adds later reports. The file in
    /// the unwatched folder is written first, so an event for it (one inotify queue) would come
    /// before the watched one's.
    #[cfg(target_os = "linux")]
    #[test]
    fn start_without_root_watches_only_added_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let watched = tmp.path().join("config");
        let other = tmp.path().join("other");
        std::fs::create_dir_all(&watched).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let mut w = start(None, move |paths| {
            let _ = tx.lock().unwrap().send(paths);
        })
        .unwrap();
        w.watch_dir(&watched).unwrap();
        std::fs::write(other.join("away.txt"), "x").unwrap();
        std::fs::write(tmp.path().join("top.txt"), "x").unwrap();
        std::fs::write(watched.join("settings.toml"), "x").unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let paths = rx
                .recv_timeout(deadline - Instant::now())
                .expect("no event for settings.toml");
            assert!(
                !paths.iter().any(|p| p.ends_with("away.txt") || p.ends_with("top.txt")),
                "{paths:?}"
            );
            if paths.iter().any(|p| p.ends_with("settings.toml")) {
                break;
            }
        }
    }
}
