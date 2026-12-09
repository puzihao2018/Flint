//! A spawned command together with every process it starts.
//!
//! - Unix: the command leads a new process group. Stop sends SIGINT to the
//!   group, then SIGTERM, then SIGKILL.
//! - Windows: the command is put in a Job Object that kills its members when
//!   Flint closes it, so the tree also dies if Flint itself crashes. Windows has
//!   no reliable way to deliver Ctrl-C to a windowless child, so stop ends the
//!   whole job at once.
use std::{
    io,
    process::{Child, Command, ExitStatus},
    time::Duration,
};
#[cfg(unix)]
use std::{thread, time::Instant};

/// How long a service gets to exit after an interrupt before it is forced.
pub const GRACE: Duration = Duration::from_secs(5);

pub struct ProcessTree {
    child: Child,
    #[cfg(windows)]
    job: windows::Job,
}

impl ProcessTree {
    /// Spawns `cmd` as the root of a new, separately killable process tree.
    pub fn spawn(cmd: &mut Command) -> io::Result<Self> {
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            use windows_sys::Win32::System::Threading::{
                CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW,
            };
            cmd.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
        }
        #[allow(unused_mut)]
        let mut child = cmd.spawn()?;
        #[cfg(windows)]
        let job = match windows::Job::containing(&child) {
            Ok(job) => job,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        };
        Ok(Self {
            child,
            #[cfg(windows)]
            job,
        })
    }

    /// The root process ID.
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }

    /// Whether `pid` is the root or one of its descendants that stayed in the tree.
    pub fn contains(&self, pid: u32) -> bool {
        if pid == self.id() {
            return true;
        }
        #[cfg(unix)]
        {
            let group = unsafe { libc::getpgid(pid as libc::pid_t) };
            group >= 0 && group as u32 == self.id()
        }
        #[cfg(windows)]
        {
            self.job.contains(pid)
        }
    }

    /// Kills whatever is left of the tree after the root has exited.
    pub fn kill_remaining(&self) {
        #[cfg(unix)]
        signal_group(self.id(), libc::SIGKILL);
        #[cfg(windows)]
        self.job.terminate();
    }

    /// Asks the tree to stop, waits up to `grace`, then forces it.
    pub fn terminate(&mut self, grace: Duration) {
        #[cfg(unix)]
        {
            signal_group(self.id(), libc::SIGINT);
            let deadline = Instant::now() + grace;
            while Instant::now() < deadline {
                if self.child.try_wait().ok().flatten().is_some() {
                    self.kill_remaining();
                    return;
                }
                thread::sleep(Duration::from_millis(100));
            }
            signal_group(self.id(), libc::SIGTERM);
            thread::sleep(Duration::from_millis(500));
        }
        #[cfg(windows)]
        let _ = grace;
        self.kill_remaining();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(unix)]
fn signal_group(pid: u32, signal: i32) {
    unsafe {
        libc::kill(-(pid as i32), signal);
    }
}

/// Whether a process with this ID is still running. A zombie (exited but not yet
/// reaped, which happens under container init processes that never reap) counts
/// as not running.
pub fn is_running(pid: u32) -> bool {
    #[cfg(unix)]
    {
        if unsafe { libc::kill(pid as libc::pid_t, 0) } != 0 {
            return false;
        }
        #[cfg(target_os = "linux")]
        if let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) {
            if let Some((_, rest)) = stat.rsplit_once(')') {
                return !rest.trim_start().starts_with('Z');
            }
        }
        true
    }
    #[cfg(windows)]
    {
        windows::is_running(pid)
    }
}

#[cfg(windows)]
mod windows {
    use std::{io, os::windows::io::AsRawHandle, process::Child};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE, STILL_ACTIVE},
        System::{
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob,
                JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
                JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            },
            Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    };

    /// A Job Object that kills its processes when the last handle closes.
    pub struct Job(HANDLE);
    // The handle is only an identifier for a kernel object; it may move between threads.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    impl Job {
        pub fn containing(child: &Child) -> io::Result<Self> {
            unsafe {
                let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if handle.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let job = Job(handle);
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                if SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const core::ffi::c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                ) == 0
                    || AssignProcessToJobObject(handle, child.as_raw_handle() as HANDLE) == 0
                {
                    return Err(io::Error::last_os_error());
                }
                Ok(job)
            }
        }
        pub fn terminate(&self) {
            unsafe {
                TerminateJobObject(self.0, 1);
            }
        }
        pub fn contains(&self, pid: u32) -> bool {
            unsafe {
                let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if process.is_null() {
                    return false;
                }
                let mut result = 0;
                let ok = IsProcessInJob(process, self.0, &mut result);
                CloseHandle(process);
                ok != 0 && result != 0
            }
        }
    }
    impl Drop for Job {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    pub fn is_running(pid: u32) -> bool {
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return false;
            }
            let mut code = 0u32;
            let ok = GetExitCodeProcess(process, &mut code);
            CloseHandle(process);
            ok != 0 && code == STILL_ACTIVE as u32
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    fn sleeper(seconds: u32) -> Command {
        #[cfg(unix)]
        {
            let mut cmd = Command::new("/bin/sh");
            // A child that ignores SIGINT, under a parent that does not.
            cmd.args(["-c", &format!("(trap '' INT; sleep {seconds}) & wait")]);
            cmd
        }
        #[cfg(windows)]
        {
            let mut cmd = Command::new("cmd.exe");
            cmd.args([
                "/D",
                "/C",
                &format!("ping -n {} 127.0.0.1 >NUL", seconds + 1),
            ]);
            cmd
        }
    }

    #[test]
    fn terminate_stops_the_whole_tree() {
        let mut tree = ProcessTree::spawn(&mut sleeper(60)).unwrap();
        let root = tree.id();
        assert!(is_running(root));
        assert!(tree.contains(root));
        thread::sleep(Duration::from_millis(300));
        tree.terminate(Duration::from_millis(500));
        thread::sleep(Duration::from_millis(200));
        assert!(!is_running(root));
        assert!(!tree.contains(u32::MAX - 1));
    }
}
