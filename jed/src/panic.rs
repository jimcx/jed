//! Panic hook: back up unsaved work, restore the terminal, log, then exit.

use std::backtrace::Backtrace;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, TryLockError};

use crate::backup::{self, Snapshot};
use crate::{logging, terminal};

/// Where the backups go and the dirty buffers' texts, refreshed by the app after each event
/// loop turn (rope clones are cheap).
struct Dirty {
    owner: u64,
    state_dir: PathBuf,
    snapshots: Vec<Snapshot>,
}

/// Each `App`'s task socket while jed listens on it, by workspace root (jed-gui has one `App` per
/// window); the hook removes every file.
static IPC_SOCKET: Mutex<BTreeMap<PathBuf, (u64, PathBuf)>> = Mutex::new(BTreeMap::new());

/// The owner of a slot no `App` holds (jed-gui's own socket); `next_owner` never returns it.
pub const NO_APP_OWNER: u64 = 0;

/// A fresh id for an `App` to name its slots by (a closed app's late shutdown must not clear a
/// newer app's slots on the same root). Never `NO_APP_OWNER`.
pub fn next_owner() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Records (or with `None`, forgets, only if `owner` still holds it) the socket file of the app
/// on `root` to remove if jed panics.
pub fn set_ipc_socket(owner: u64, root: PathBuf, path: Option<PathBuf>) {
    if let Ok(mut sockets) = IPC_SOCKET.lock() {
        match path {
            Some(path) => {
                sockets.insert(root, (owner, path));
            }
            None => {
                if sockets.get(&root).is_some_and(|(o, _)| *o == owner) {
                    sockets.remove(&root);
                }
            }
        }
    }
}

fn remove_ipc_sockets() {
    if let Ok(sockets) = IPC_SOCKET.try_lock() {
        for (_, path) in sockets.values() {
            crate::ipc::remove_socket(path);
        }
    }
}

#[cfg(test)]
thread_local! {
    /// `set_dirty` calls on this thread (tests count them to see a loop turn skip the call).
    pub static SET_DIRTY_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Per workspace root: one slot for each `App` in the process.
static DIRTY: Mutex<BTreeMap<PathBuf, Dirty>> = Mutex::new(BTreeMap::new());

/// The dirty buffers to back up if jed panics, into `state_dir`'s backups of the workspace at
/// `root` (the same files `backup` writes periodically). Replaces `root`'s previous slot only.
pub fn set_dirty(owner: u64, state_dir: PathBuf, root: PathBuf, snapshots: Vec<Snapshot>) {
    #[cfg(test)]
    SET_DIRTY_CALLS.with(|c| c.set(c.get() + 1));
    if let Ok(mut d) = DIRTY.lock() {
        d.insert(
            root,
            Dirty {
                owner,
                state_dir,
                snapshots,
            },
        );
    }
}

/// Forgets `root`'s slot if `owner` still holds it: its app has shut down and dealt with its
/// backups.
pub fn clear_dirty(owner: u64, root: &std::path::Path) {
    if let Ok(mut d) = DIRTY.lock()
        && d.get(root).is_some_and(|slot| slot.owner == owner)
    {
        d.remove(root);
    }
}

/// Install before entering raw mode.
pub fn install() {
    std::panic::set_hook(Box::new(|info| {
        let backtrace = Backtrace::force_capture();
        let backups = back_up_dirty();
        remove_ipc_sockets();
        terminal::restore();
        tracing::error!(target: "panic", "{info}\n{backtrace}");
        eprintln!("jed crashed: {info}\n\n{backtrace}");
        for path in backups {
            eprintln!("Unsaved changes backed up to {}", path.display());
        }
        eprintln!("Logs: {}", logging::log_dir().display());
        // Also covers panics in background threads, which would otherwise leave the UI running.
        std::process::exit(101);
    }));
}

/// Best effort: never blocks on the lock, never panics. `backup::write`, so the next start
/// offers them like the periodic backups.
pub(crate) fn back_up_dirty() -> Vec<PathBuf> {
    back_up(None)
}

/// `back_up_dirty` for one workspace's slot (tests: parallel tests' apps share the process).
#[cfg(test)]
pub(crate) fn back_up_root(root: &std::path::Path) -> Vec<PathBuf> {
    back_up(Some(root))
}

fn back_up(only: Option<&std::path::Path>) -> Vec<PathBuf> {
    let guard = match DIRTY.try_lock() {
        Ok(g) => g,
        Err(TryLockError::Poisoned(p)) => p.into_inner(),
        Err(TryLockError::WouldBlock) => return Vec::new(),
    };
    let time = crate::history::now_ms();
    guard
        .iter()
        .filter(|(root, _)| only.is_none_or(|o| o == root.as_path()))
        .flat_map(|(root, dirty)| {
            dirty
                .snapshots
                .iter()
                .filter_map(move |s| backup::write(&dirty.state_dir, root, s, time).ok())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn socket_of(root: &std::path::Path) -> Option<PathBuf> {
        IPC_SOCKET.lock().unwrap().get(root).map(|(_, path)| path.clone())
    }

    /// An older app forgetting its socket leaves a newer app's on the same root alone.
    #[test]
    fn ipc_socket_cleared_only_by_its_owner() {
        let root = PathBuf::from("/panic-tests/ipc-socket-owner");
        let (old, new) = (next_owner(), next_owner());
        set_ipc_socket(old, root.clone(), Some(PathBuf::from("/run/old.sock")));
        set_ipc_socket(new, root.clone(), Some(PathBuf::from("/run/new.sock")));
        set_ipc_socket(old, root.clone(), None);
        assert_eq!(socket_of(&root), Some(PathBuf::from("/run/new.sock")));
        set_ipc_socket(new, root.clone(), None);
        assert_eq!(socket_of(&root), None);
    }
}
