use crate::error::{AppError, AppResult};
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::TcpStream;
use tokio::process::{Child, Command};
use tracing::{debug, warn};

const LOG_RING_CAP: usize = 200;

#[cfg(windows)]
struct JobGuard(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
unsafe impl Send for JobGuard {}
#[cfg(windows)]
unsafe impl Sync for JobGuard {}

#[cfg(windows)]
impl Drop for JobGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }
}

#[cfg(windows)]
fn try_attach_job_object(child: &Child, label: &str) -> Option<JobGuard> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_ALL_ACCESS};

    let pid = child.id()?;
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            warn!("[{}] CreateJobObjectW failed; falling back to kill_on_drop", label);
            return None;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const _,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        if ok == 0 {
            warn!("[{}] SetInformationJobObject failed; falling back to kill_on_drop", label);
            CloseHandle(job);
            return None;
        }

        let proc_handle = OpenProcess(PROCESS_ALL_ACCESS, 0, pid);
        if proc_handle.is_null() {
            // Process may have exited immediately; do NOT return an error so stderr/exit code surface!
            warn!(
                "[{}] OpenProcess({}) failed (process may have exited quickly); keeping handle for exit/stderr capture",
                label, pid
            );
            CloseHandle(job);
            return None;
        }

        let assigned = AssignProcessToJobObject(job, proc_handle);
        CloseHandle(proc_handle);
        if assigned == 0 {
            // Common if process exited fast or inside a restricted nested job.
            warn!(
                "[{}] AssignProcessToJobObject failed (pid={}); stderr & exit code will still be captured",
                label, pid
            );
            CloseHandle(job);
            return None;
        }

        Some(JobGuard(job))
    }
}

pub struct ManagedChild {
    label: String,
    child: Child,
    stdout_buf: Arc<Mutex<VecDeque<String>>>,
    stderr_buf: Arc<Mutex<VecDeque<String>>>,
    stdout_task: Option<tokio::task::JoinHandle<()>>,
    stderr_task: Option<tokio::task::JoinHandle<()>>,
    #[cfg(windows)]
    _job: Option<JobGuard>,
    #[cfg(unix)]
    pgid: Option<i32>,
}

impl ManagedChild {
    pub fn spawn(label: &str, program: &Path, args: &[String]) -> AppResult<Self> {
        let mut cmd = Command::new(program);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        #[cfg(unix)]
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }

        let mut child = cmd.spawn().map_err(|e| {
            AppError::Engine(format!(
                "[{}] Failed to spawn '{}': {}",
                label,
                program.display(),
                e
            ))
        })?;

        let stdout_buf = Arc::new(Mutex::new(VecDeque::with_capacity(LOG_RING_CAP)));
        let stderr_buf = Arc::new(Mutex::new(VecDeque::with_capacity(LOG_RING_CAP)));

        // Immediately attach async readers BEFORE Job Object setup so fast exits never lose stderr.
        let stdout_task = child.stdout.take().map(|stdout| {
            let buf = stdout_buf.clone();
            let lbl = label.to_string();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    debug!("[{}:out] {}", lbl, line);
                    push_ring(&buf, line);
                }
            })
        });

        let stderr_task = child.stderr.take().map(|stderr| {
            let buf = stderr_buf.clone();
            let lbl = label.to_string();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    debug!("[{}:err] {}", lbl, line);
                    push_ring(&buf, line);
                }
            })
        });

        #[cfg(windows)]
        let job = try_attach_job_object(&child, label);

        #[cfg(unix)]
        let pgid = child.id().map(|id| id as i32);

        Ok(Self {
            label: label.to_string(),
            child,
            stdout_buf,
            stderr_buf,
            stdout_task,
            stderr_task,
            #[cfg(windows)]
            _job: job,
            #[cfg(unix)]
            pgid,
        })
    }

    pub fn recent_stdout(&self) -> Vec<String> {
        self.stdout_buf
            .lock()
            .map(|g| g.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn recent_stderr(&self) -> Vec<String> {
        self.stderr_buf
            .lock()
            .map(|g| g.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub async fn drain_logs_briefly(&mut self) {
        if let Some(t) = self.stdout_task.take() {
            let _ = tokio::time::timeout(Duration::from_millis(250), t).await;
        }
        if let Some(t) = self.stderr_task.take() {
            let _ = tokio::time::timeout(Duration::from_millis(250), t).await;
        }
    }

    #[allow(dead_code)]
    pub fn try_wait(&mut self) -> AppResult<Option<std::process::ExitStatus>> {
        Ok(self.child.try_wait()?)
    }

    #[cfg(test)]
    pub async fn wait_with_output_summary(&mut self) -> AppResult<(std::process::ExitStatus, String)> {
        let status = self.child.wait().await?;
        self.drain_logs_briefly().await;
        let stderr = self.recent_stderr().join("\n");
        Ok((status, stderr))
    }

    /// Waits until `addr` accepts a TCP connection OR the child exits early (returning real exit code + stderr).
    pub async fn wait_tcp_ready_or_exit(
        &mut self,
        addr: SocketAddr,
        timeout: Duration,
    ) -> AppResult<()> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = self.child.try_wait()? {
                self.drain_logs_briefly().await;
                let stderr = self.recent_stderr().join("\n");
                let stdout = self.recent_stdout().join("\n");
                let detail = if !stderr.is_empty() { stderr } else { stdout };
                return Err(AppError::Engine(format!(
                    "[{}] Exited early with {} before listening on {}. Output:\n{}",
                    self.label, status, addr, detail
                )));
            }

            if TcpStream::connect(addr).await.is_ok() {
                return Ok(());
            }

            if Instant::now() >= deadline {
                let stderr = self.recent_stderr().join("\n");
                return Err(AppError::Engine(format!(
                    "[{}] Timed out after {:?} waiting for {}. Recent stderr:\n{}",
                    self.label, timeout, addr, stderr
                )));
            }

            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    pub async fn stop(&mut self) {
        #[cfg(unix)]
        if let Some(pgid) = self.pgid {
            unsafe {
                libc::killpg(pgid, libc::SIGTERM);
            }
            tokio::time::sleep(Duration::from_millis(120)).await;
            if let Ok(None) = self.child.try_wait() {
                unsafe {
                    libc::killpg(pgid, libc::SIGKILL);
                }
            }
        }

        let _ = self.child.kill().await;
        let _ = self.child.wait().await;
        self.drain_logs_briefly().await;
    }
}

impl Drop for ManagedChild {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(pgid) = self.pgid {
            unsafe {
                libc::killpg(pgid, libc::SIGKILL);
            }
        }
        let _ = self.child.start_kill();
    }
}

fn push_ring(buf: &Arc<Mutex<VecDeque<String>>>, line: String) {
    if let Ok(mut g) = buf.lock() {
        if g.len() >= LOG_RING_CAP {
            g.pop_front();
        }
        g.push_back(line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[tokio::test]
    async fn fast_exit_captures_stderr_and_exit_code() {
        let (program, args) = if cfg!(windows) {
            (
                PathBuf::from("cmd.exe"),
                vec![
                    "/C".to_string(),
                    "echo fast-fail-sentinel 1>&2 && exit /b 42".to_string(),
                ],
            )
        } else {
            (
                PathBuf::from("sh"),
                vec![
                    "-c".to_string(),
                    "echo fast-fail-sentinel >&2; exit 42".to_string(),
                ],
            )
        };

        let mut child = ManagedChild::spawn("test-fast-exit", &program, &args).unwrap();
        let (status, stderr) = child.wait_with_output_summary().await.unwrap();
        assert_eq!(status.code(), Some(42));
        assert!(
            stderr.contains("fast-fail-sentinel"),
            "Expected stderr sentinel, got: {}",
            stderr
        );
    }
}
