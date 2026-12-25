use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::process::{
    Child, ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus, Output, Stdio,
};

use super::{fresh_dir, TestPath};

#[derive(Debug)]
pub struct TestCommand {
    command: Command,
    home: Option<TestPath>,
    leases: Vec<TestPath>,
    launched: bool,
    home_override: bool,
    stdin_set: bool,
    stdout_set: bool,
    stderr_set: bool,
}

impl TestCommand {
    pub(super) fn from_raw(command: Command) -> Self {
        Self {
            command,
            home: None,
            leases: super::TestScope::active_paths(),
            launched: false,
            home_override: false,
            stdin_set: false,
            stdout_set: false,
            stderr_set: false,
        }
    }
    pub fn new(mut command: Self) -> Self {
        let home = fresh_dir("home");
        command.command.env("HOME", &home);
        command.home = Some(home);
        command
    }
    pub fn lease(&mut self, path: &TestPath) -> &mut Self {
        if !self.leases.iter().any(|p| p.shares_owner(path)) {
            self.leases.push(path.clone());
        }
        self
    }
    fn capture_active(&mut self) {
        for path in super::TestScope::active_paths() {
            self.lease(&path);
        }
    }
    pub fn home(&self) -> Option<TestPath> {
        self.home.clone()
    }
    pub fn arg(&mut self, arg: impl AsRef<OsStr>) -> &mut Self {
        self.capture_active();
        self.command.arg(arg);
        self
    }
    pub fn args<I, S>(&mut self, args: I) -> &mut Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        for arg in args {
            self.arg(arg);
        }
        self
    }
    pub fn env(&mut self, key: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> &mut Self {
        self.capture_active();
        if key.as_ref() == OsStr::new("HOME") {
            self.home_override = true;
        }
        self.command.env(key, value);
        self
    }
    pub fn envs<I, K, V>(&mut self, vars: I) -> &mut Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<OsStr>,
        V: AsRef<OsStr>,
    {
        for (k, v) in vars {
            self.env(k, v);
        }
        self
    }
    pub fn env_remove(&mut self, key: impl AsRef<OsStr>) -> &mut Self {
        if key.as_ref() == OsStr::new("HOME") {
            self.home_override = true;
        }
        self.command.env_remove(key);
        self
    }
    pub fn env_clear(&mut self) -> &mut Self {
        self.command.env_clear();
        self.home_override = false;
        if let Some(home) = &self.home {
            self.command.env("HOME", home);
        }
        for name in ["DEVSCOUT_TEST_TMP_ROOT", "DEVSCOUT_TEST_KEEP_FAILED"] {
            if let Some(value) = std::env::var_os(name) {
                self.command.env(name, value);
            }
        }
        self
    }
    pub fn current_dir(&mut self, path: impl AsRef<Path>) -> &mut Self {
        self.capture_active();
        self.command.current_dir(path);
        self
    }
    pub fn stdin(&mut self, io: impl Into<Stdio>) -> &mut Self {
        self.stdin_set = true;
        self.command.stdin(io);
        self
    }
    pub fn stdout(&mut self, io: impl Into<Stdio>) -> &mut Self {
        self.stdout_set = true;
        self.command.stdout(io);
        self
    }
    pub fn stderr(&mut self, io: impl Into<Stdio>) -> &mut Self {
        self.stderr_set = true;
        self.command.stderr(io);
        self
    }
    pub fn get_envs(&self) -> impl Iterator<Item = (&OsStr, Option<&OsStr>)> {
        self.command.get_envs()
    }
    pub fn get_program(&self) -> &OsStr {
        self.command.get_program()
    }
    pub fn get_args(&self) -> impl Iterator<Item = &OsStr> {
        self.command.get_args()
    }
    pub fn get_current_dir(&self) -> Option<&Path> {
        self.command.get_current_dir()
    }
    #[cfg(unix)]
    pub fn arg0(&mut self, arg: impl AsRef<OsStr>) -> &mut Self {
        use std::os::unix::process::CommandExt;
        self.command.arg0(arg);
        self
    }
    fn prepare(&mut self) {
        if self.launched && self.home.is_some() {
            self.home = Some(fresh_dir("home"));
            if !self.home_override {
                self.command.env("HOME", self.home.as_ref().unwrap());
            }
        }
        self.launched = true;
    }
    pub fn output(&mut self) -> io::Result<Output> {
        if !self.stdin_set {
            self.command.stdin(Stdio::null());
        }
        if !self.stdout_set {
            self.command.stdout(Stdio::piped());
        }
        if !self.stderr_set {
            self.command.stderr(Stdio::piped());
        }
        let child = self.spawn();
        if !self.stdin_set {
            self.command.stdin(Stdio::inherit());
        }
        if !self.stdout_set {
            self.command.stdout(Stdio::inherit());
        }
        if !self.stderr_set {
            self.command.stderr(Stdio::inherit());
        }
        child?.wait_with_output()
    }
    pub fn status(&mut self) -> io::Result<ExitStatus> {
        self.spawn()?.wait()
    }
    pub fn spawn(&mut self) -> io::Result<TestChild> {
        if super::TestScope::optional().is_none() {
            super::inputs_from(&std::env::vars_os().collect::<Vec<_>>())
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        }
        self.prepare();
        let child = self.command.spawn()?;
        let mut leases = self.leases.clone();
        leases.extend(super::TestScope::active_paths());
        leases.extend(self.home.iter().cloned());
        Ok(TestChild::new(child, leases))
    }
}

pub struct TestChild {
    child: Child,
    pub stdin: Option<ChildStdin>,
    pub stdout: Option<ChildStdout>,
    pub stderr: Option<ChildStderr>,
    _leases: Vec<TestPath>,
    scope: Option<super::TestScope>,
}

impl TestChild {
    pub fn new(mut child: Child, leases: Vec<TestPath>) -> Self {
        Self {
            stdin: child.stdin.take(),
            stdout: child.stdout.take(),
            stderr: child.stderr.take(),
            child,
            _leases: leases,
            scope: super::TestScope::optional(),
        }
    }
    pub fn id(&self) -> u32 {
        self.child.id()
    }
    pub fn kill(&mut self) -> io::Result<()> {
        self.child.kill()
    }
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }
    pub fn wait(&mut self) -> io::Result<ExitStatus> {
        self.stdin.take();
        self.child.wait()
    }
    pub fn wait_with_output(mut self) -> io::Result<Output> {
        self.stdin.take();
        fn reader(
            pipe: Option<impl io::Read + Send + 'static>,
        ) -> std::thread::JoinHandle<io::Result<Vec<u8>>> {
            std::thread::spawn(move || {
                let mut bytes = Vec::new();
                if let Some(mut p) = pipe {
                    p.read_to_end(&mut bytes)?;
                }
                Ok(bytes)
            })
        }
        let stdout = reader(self.stdout.take());
        let stderr = reader(self.stderr.take());
        let status = self.child.wait();
        if status.is_err() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        let stdout = stdout.join();
        let stderr = stderr.join();
        Ok(Output {
            status: status?,
            stdout: stdout.map_err(|_| io::Error::other("stdout reader panicked"))??,
            stderr: stderr.map_err(|_| io::Error::other("stderr reader panicked"))??,
        })
    }
}

impl Drop for TestChild {
    fn drop(&mut self) {
        self.stdin.take();
        self.stdout.take();
        self.stderr.take();
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            if let Err(e) = self.child.wait() {
                let error = format!("test-child-reap-failed: {}: {e}", self.child.id());
                if let Some(scope) = &self.scope {
                    scope.resource_failure(error);
                } else {
                    eprintln!("{error}");
                }
            }
        }
    }
}
