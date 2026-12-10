//! The operating-system side of processes (SPEC 7): existence, start time,
//! memory, CPU time, boot time, signal delivery and spawning.
//!
//! This is one of the two files where `unsafe` and `#[cfg(target_os)]` live
//! (AGENTS.md H12).

use std::fs::{File, OpenOptions};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};

#[derive(Debug, Clone, Copy, Default)]
pub struct Stats {
    pub rss_mb: Option<u64>,
    pub cpu_seconds: Option<u64>,
}

/// Start time of the machine, in whole seconds since the epoch.
pub fn boot_time() -> i64 {
    sysinfo::System::boot_time() as i64
}

/// Start time and resident memory of a live process, from the operating system.
pub fn process_info(pid: i64) -> Option<(i64, u64)> {
    if pid <= 0 {
        return None;
    }
    let system = sysinfo::System::new_all();
    let process = system.process(sysinfo::Pid::from_u32(pid as u32))?;
    Some((process.start_time() as i64, process.memory()))
}

/// The figures the brief shows for an orphan. A figure that cannot be read is
/// left out (SPEC 8.2).
pub fn stats(pid: i64, proc_start: i64, boot_time_stored: i64) -> Stats {
    let _ = boot_time_stored;
    let Some((start, rss)) = process_info(pid) else {
        return Stats::default();
    };
    if proc_start != 0 && (start - proc_start).abs() >= 3 {
        return Stats::default();
    }
    Stats {
        rss_mb: Some(rss / (1024 * 1024)),
        cpu_seconds: cpu_seconds(pid),
    }
}

#[cfg(target_os = "linux")]
fn cpu_seconds(pid: i64) -> Option<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The command name may contain spaces and parentheses: the fields that
    // matter come after the last ')'.
    let rest = stat.rsplit(')').next()?;
    let fields: Vec<&str> = rest.split_whitespace().collect();
    let utime: u64 = fields.get(11)?.parse().ok()?;
    let stime: u64 = fields.get(12)?.parse().ok()?;
    // SAFETY: sysconf with a constant name is a pure query of the C library.
    let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    let hz = if ticks > 0 { ticks as u64 } else { 100 };
    Some((utime + stime) / hz)
}

#[cfg(target_os = "macos")]
fn cpu_seconds(pid: i64) -> Option<u64> {
    // `proc_pid_rusage` is the in-kernel query `ps` itself uses; it needs no
    // entitlement for one's own processes. The buffer must be a
    // `rusage_info_v4` when the flavor is `RUSAGE_INFO_V4`.
    // SAFETY: zeroing a plain C struct of integers, a byte array and a uuid
    // is a valid representation.
    let mut info: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
    // SAFETY: the flavor and the pointed-to type match, and the call only
    // writes into the buffer we own.
    let rc = unsafe {
        libc::proc_pid_rusage(
            pid as libc::c_int,
            libc::RUSAGE_INFO_V4,
            &mut info as *mut libc::rusage_info_v4 as *mut libc::rusage_info_t,
        )
    };
    if rc != 0 {
        return None;
    }
    // Both fields are in nanoseconds.
    Some((info.ri_user_time + info.ri_system_time) / 1_000_000_000)
}

/// Sends a signal to the process group led by `pid`.
pub fn signal_group(pid: i64, signal: i32) {
    if pid <= 0 {
        return;
    }
    // SAFETY: a negative pid addresses the process group, which is what
    // SPEC 7.3 requires; an invalid pid is simply refused by the kernel.
    unsafe {
        libc::kill(-(pid as i32), signal);
    }
}

pub fn signal(pid: i64, signal: i32) {
    if pid <= 0 {
        return;
    }
    // SAFETY: kill on a plain pid; the kernel ignores an unknown pid.
    unsafe {
        libc::kill(pid as i32, signal);
    }
}

/// Spawns `/bin/sh -c <command>` in its own session, with stdout and stderr
/// appended to `log` (SPEC 7.1).
pub fn spawn(program: &str, args: &[String], cwd: &Path, log: &Path) -> std::io::Result<Child> {
    if let Some(parent) = log.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let out = OpenOptions::new().create(true).append(true).open(log)?;
    let err = out.try_clone()?;
    let mut cmd = Command::new(program);
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err));
    // SAFETY: setsid is async-signal-safe and only touches this child's
    // session, before exec.
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    cmd.spawn()
}

/// A pipe used by `run --detach` to hand the process id back to the caller.
pub fn pipe() -> (i32, i32) {
    let mut fds = [0i32; 2];
    // SAFETY: fds is a valid array of two integers.
    let rc = unsafe { libc::pipe(fds.as_mut_ptr()) };
    if rc != 0 {
        return (-1, -1);
    }
    (fds[0], fds[1])
}

pub fn close(fd: i32) {
    if fd >= 0 {
        // SAFETY: closing an owned descriptor is sound.
        unsafe {
            libc::close(fd);
        }
    }
}

/// Forks. Returns 0 in the child and the child pid in the parent.
pub fn fork() -> i32 {
    // SAFETY: fork is called before any Relate store is opened in this process.
    unsafe { libc::fork() }
}

pub fn write_fd(fd: i32, bytes: &[u8]) {
    if fd < 0 {
        return;
    }
    // SAFETY: fd is the pipe writer we created; the buffer is valid.
    unsafe {
        libc::write(fd, bytes.as_ptr().cast(), bytes.len());
    }
}

pub fn read_line(fd: i32) -> String {
    let mut buffer = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        // SAFETY: fd is the pipe reader; reading one byte into a local buffer.
        let n = unsafe { libc::read(fd, byte.as_mut_ptr().cast(), 1) };
        if n <= 0 {
            break;
        }
        if byte[0] == b'\n' {
            break;
        }
        buffer.push(byte[0]);
    }
    String::from_utf8_lossy(&buffer).to_string()
}

/// Whether this process is the session leader created by a fork.
pub fn detach_from_terminal() {
    // SAFETY: setsid in a forked child; it cannot fail for a non-leader.
    unsafe {
        libc::setsid();
    }
}

/// Ends the process with `exit`, without running destructors: a forked
/// supervisor must not run the parent's pending work twice.
pub fn exit_now(code: i32) -> ! {
    // SAFETY: _exit is the async-signal-safe exit; no Rust destructor is run.
    unsafe {
        libc::_exit(code);
    }
}

static CHILD_PGID: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

extern "C" fn forward_signal(signal: libc::c_int) {
    let pgid = CHILD_PGID.load(std::sync::atomic::Ordering::SeqCst);
    if pgid > 0 {
        // SAFETY: kill is async-signal-safe; a dead group is ignored by the kernel.
        unsafe {
            libc::kill(-pgid, signal);
        }
    }
}

/// Makes a foreground `run` pass SIGINT and SIGTERM on to the command's
/// process group instead of dying alone (SPEC 7.1 step 6).
pub fn forward_terminal_signals(pgid: i64) {
    CHILD_PGID.store(pgid as i32, std::sync::atomic::Ordering::SeqCst);
    // SAFETY: installing a handler for two signals at the start of the wait;
    // the handler only calls kill, which is async-signal-safe.
    unsafe {
        libc::signal(libc::SIGINT, forward_signal as *const () as usize);
        libc::signal(libc::SIGTERM, forward_signal as *const () as usize);
    }
}

/// Points standard input, output and error at /dev/null. A detached
/// supervisor must not keep the caller's pipes open, or `jalon run --detach`
/// would not return until the command ends (SPEC 7.1).
pub fn detach_stdio() {
    // SAFETY: opening /dev/null and replacing the three standard descriptors is
    // the standard way to detach a forked supervisor; the fd is closed after.
    unsafe {
        let fd = libc::open(c"/dev/null".as_ptr(), libc::O_RDWR);
        if fd >= 0 {
            libc::dup2(fd, 0);
            libc::dup2(fd, 1);
            libc::dup2(fd, 2);
            if fd > 2 {
                libc::close(fd);
            }
        }
    }
}

/// Opens a log file for the supervisor's own messages.
pub fn ensure_log(path: &Path) -> std::io::Result<File> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    OpenOptions::new().create(true).append(true).open(path)
}
