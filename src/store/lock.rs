//! The exclusive lock of SPEC 3.6, on `.jalon/lock` or `<store>.lock`.
//!
//! `flock` is used through `libc`: it is the same call on Linux and on macOS,
//! it is released when the process dies, and it needs no other program.

use std::fs::{File, OpenOptions};
use std::os::unix::io::AsRawFd;
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::error::AppError;

/// Holds the lock until it is dropped.
pub struct LockGuard {
    file: File,
}

impl LockGuard {
    /// Takes the lock, retrying every 50 ms until `timeout_ms` has elapsed.
    pub fn acquire(path: &Path, timeout_ms: u64) -> Result<LockGuard, AppError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                AppError::store(
                    "store_problem",
                    format!("cannot create {}: {e}", parent.display()),
                    "check that the project directory is writable",
                )
            })?;
        }
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(path)
            .map_err(|e| {
                AppError::store(
                    "store_problem",
                    format!("cannot open the lock file {}: {e}", path.display()),
                    "check that the project directory is writable",
                )
            })?;
        let fd = file.as_raw_fd();
        let start = Instant::now();
        loop {
            // SAFETY: fd is a valid file descriptor owned by `file`, and
            // LOCK_EX | LOCK_NB only touches that descriptor's lock state.
            let rc = unsafe { libc::flock(fd, libc::LOCK_EX | libc::LOCK_NB) };
            if rc == 0 {
                return Ok(LockGuard { file });
            }
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() != Some(libc::EWOULDBLOCK) {
                return Err(AppError::store(
                    "store_problem",
                    format!("cannot lock {}: {err}", path.display()),
                    "check the permissions of the project directory",
                ));
            }
            if start.elapsed() >= Duration::from_millis(timeout_ms) {
                return Err(AppError::busy(timeout_ms));
            }
            sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        let fd = self.file.as_raw_fd();
        // SAFETY: fd is still owned by `self.file`; unlocking an owned
        // descriptor is always sound.
        unsafe {
            libc::flock(fd, libc::LOCK_UN);
        }
    }
}
