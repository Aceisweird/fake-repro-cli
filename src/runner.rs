use crate::{
    error::{Blocked, Result},
    local::{self, Files},
    recipe::{Recipe, filenames},
};
use process_wrap::std::{CommandWrap, KillOnDrop};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    env, fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

pub static CANCELLED: AtomicBool = AtomicBool::new(false);

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Fail,
    Pass,
    Invalid,
    Other,
    Error,
}

pub struct Limits {
    pub timeout: Duration,
    pub total_timeout: Option<u32>,
    pub max_review_bytes: Option<u32>,
    pub repeat: u32,
    pub max_tests: u32,
}

impl Limits {
    pub fn new(timeout: f64, repeat: u32, max_tests: u32) -> Result<Self> {
        if !(timeout > 0.0 && timeout <= 3600.0 && (2..=100).contains(&repeat) && max_tests > 0) {
            return Err(Blocked::input(
                "limits",
                "Check the test limits.",
                "Use 0 < timeout <= 3600, 2-100 repeats and a positive test budget.",
            ));
        }
        Ok(Self {
            timeout: Duration::from_secs_f64(timeout),
            total_timeout: None,
            max_review_bytes: None,
            repeat,
            max_tests,
        })
    }
}

pub(crate) fn classify(success: bool, output: &[u8], marker: &str) -> Verdict {
    if !success {
        return Verdict::Error;
    }
    let line = output
        .strip_suffix(b"\r\n")
        .or_else(|| output.strip_suffix(b"\n"))
        .unwrap_or(output);
    match line {
        b"PASS" => Verdict::Pass,
        b"INVALID" => Verdict::Invalid,
        _ if line == marker.as_bytes() => Verdict::Fail,
        _ if line.starts_with(b"FAIL ") => Verdict::Other,
        _ => Verdict::Error,
    }
}

pub fn interpreter(recipe: &mut Recipe) -> Result<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    let mut runtimes = vec![recipe.runtime.clone()];
    if recipe.runtime == "python" {
        runtimes.push("python3".to_owned());
    }
    if cfg!(windows) && recipe.python() {
        runtimes.push("py".to_owned());
    }
    for runtime in runtimes {
        let name = format!("{runtime}{}", env::consts::EXE_SUFFIX);
        for dir in env::split_paths(&path).filter(|p| p.is_absolute()) {
            let bin = dir.join(&name);
            if cfg!(windows)
                && runtime.starts_with("python")
                && dir
                    .file_name()
                    .is_some_and(|d| d.eq_ignore_ascii_case("WindowsApps"))
            {
                continue;
            }
            if !dir.to_string_lossy().starts_with(r"\\")
                && !dir.to_string_lossy().starts_with("//")
                && bin.is_file()
            {
                recipe.runtime = runtime;
                return if recipe.runtime == "py" {
                    locate_python(&bin)
                } else {
                    Ok(bin)
                };
            }
        }
    }
    Err(Blocked::input(
        "runtime",
        "The configured runtime is unavailable.",
        "Install the local interpreter and check your PATH.",
    ))
}

// The Windows launcher needs the real profile for per-user Python installs.
// Resolve it before staging any inputs, then run the check with a private home.
fn locate_python(launcher: &Path) -> Result<PathBuf> {
    let work = local::workdir()?;
    let args = [
        "-3",
        "-I",
        "-S",
        "-B",
        "-c",
        "import sys;sys.stdout.buffer.write(sys.executable.encode('utf-8'))",
    ]
    .map(String::from);
    let result = execute(
        launcher,
        &args,
        work.path(),
        Duration::from_secs(5),
        Purpose::LocatePython,
    );
    local::cleanup(work)?;
    let (success, bytes) = result?;
    if success && let Ok(text) = std::str::from_utf8(&bytes) {
        let path = Path::new(text);
        if path.is_absolute()
            && local::local(path)
            && path.is_file()
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        {
            return Ok(path.to_owned());
        }
    }
    Err(Blocked::input(
        "runtime",
        "The Windows launcher could not find Python 3.",
        "Install Python 3 or activate a virtual environment.",
    ))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    LocatePython,
    Check,
}

fn execute(
    binary: &Path,
    args: &[String],
    root: &Path,
    timeout: Duration,
    purpose: Purpose,
) -> Result<(bool, Vec<u8>)> {
    let limit = if purpose == Purpose::Check {
        128
    } else {
        32768
    };
    let mut command = CommandWrap::with_new(binary, |cmd| {
        cmd.args(args)
            .current_dir(root)
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for key in [
            "PATH",
            "SystemRoot",
            "WINDIR",
            "SYSTEMDRIVE",
            "LANG",
            "LC_ALL",
            "TZ",
        ] {
            if let Some(value) = env::var_os(key) {
                cmd.env(key, value);
            }
        }
        for key in ["HOME", "USERPROFILE", "TMP", "TEMP", "TMPDIR"] {
            cmd.env(key, root);
        }
        if purpose == Purpose::LocatePython
            && let Some(profile) = env::var_os("USERPROFILE")
        {
            cmd.env("USERPROFILE", profile);
        }
    });
    #[cfg(windows)]
    command.wrap(process_wrap::std::JobObject);
    #[cfg(unix)]
    command.wrap(process_wrap::std::ProcessGroup::leader());
    command.wrap(KillOnDrop);
    let start = Instant::now();
    let mut child = command.spawn().map_err(|_| {
        Blocked::input(
            "runtime",
            "Could not start the check.",
            "Check the interpreter and local permissions.",
        )
    })?;
    let stdout = child
        .stdout()
        .take()
        .ok_or(io::ErrorKind::BrokenPipe)
        .map_err(io::Error::from)?;
    let (send, receive) = mpsc::channel();
    // A check may flood stdout or leave the pipe open in a descendant.
    thread::Builder::new().spawn(move || {
        let mut bytes = Vec::new();
        let read = stdout.take(limit + 1).read_to_end(&mut bytes);
        let _ = send.send(read.map(|_| bytes));
    })?;
    let mut output = None;
    loop {
        if CANCELLED.load(Ordering::Relaxed) {
            return Err(Blocked::interrupted());
        }
        let left = timeout.saturating_sub(start.elapsed());
        if left.is_zero() {
            return Err(Blocked::stop(
                "timeout",
                "A test exceeded the time limit.",
                "Check for lingering processes or increase --timeout.",
            ));
        }
        let step = left.min(Duration::from_millis(5));
        if output.is_none() {
            match receive.recv_timeout(step) {
                Ok(result) => output = Some(result?),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(io::Error::from(io::ErrorKind::BrokenPipe).into());
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
            }
        }
        if let Some(bytes) = &mut output {
            if bytes.len() > limit as usize {
                return Ok((false, Vec::new()));
            }
            if let Some(status) = child.try_wait()? {
                return Ok((status.success(), std::mem::take(bytes)));
            }
            thread::sleep(step);
        }
    }
}

pub struct Runner<'a> {
    pub recipe: &'a Recipe,
    pub calls: u32,
    pub stage: &'static str,
    limits: Limits,
    started: Instant,
    binary: PathBuf,
    progress: &'a mut dyn FnMut(&str, u32),
    seen: HashMap<[u8; 32], (Verdict, bool)>,
}

impl<'a> Runner<'a> {
    pub fn new(
        recipe: &'a Recipe,
        binary: PathBuf,
        limits: Limits,
        progress: &'a mut dyn FnMut(&str, u32),
    ) -> Self {
        Self {
            recipe,
            calls: 0,
            stage: "Check the failure",
            started: Instant::now(),
            limits,
            binary,
            progress,
            seen: HashMap::new(),
        }
    }

    fn remaining(&self) -> Result<Duration> {
        let Some(seconds) = self.limits.total_timeout else {
            return Ok(self.limits.timeout);
        };
        let left = Duration::from_secs(seconds.into()).saturating_sub(self.started.elapsed());
        if left.is_zero() {
            return Err(Blocked::stop(
                "total_timeout",
                "The verification time budget expired.",
                "Use a smaller input or increase --total-timeout.",
            ));
        }
        Ok(left.min(self.limits.timeout))
    }

    fn observe(
        &mut self,
        files: &[(&str, &[u8])],
        names: &[String],
        replay: bool,
    ) -> Result<Verdict> {
        if CANCELLED.load(Ordering::Relaxed) {
            return Err(Blocked::interrupted());
        }
        if self.calls >= self.limits.max_tests {
            return Err(Blocked::stop(
                "budget",
                "Reached the test budget.",
                "Try a narrower input or raise --max-tests.",
            ));
        }
        self.remaining()?;
        self.calls += 1;
        (self.progress)(self.stage, self.calls);
        let work = local::workdir()?;
        let root = work.path();
        let result = self.staged(root, files, names, replay);
        local::cleanup(work)?;
        if CANCELLED.load(Ordering::Relaxed) {
            return Err(Blocked::interrupted());
        }
        self.remaining()?;
        result
    }

    fn staged(
        &self,
        root: &Path,
        files: &[(&str, &[u8])],
        names: &[String],
        replay: bool,
    ) -> Result<Verdict> {
        for (name, bytes) in files {
            local::create(&root.join(name), bytes)?;
        }
        let (success, output) = execute(
            &self.binary,
            &self.recipe.arguments(names),
            root,
            self.remaining()?,
            Purpose::Check,
        )?;
        if files
            .iter()
            .any(|(name, bytes)| !local::unchanged(&root.join(name), bytes))
        {
            return Err(Blocked::stop(
                "modified",
                "The test changed a staged file.",
                "Read inputs without modifying them.",
            ));
        }
        if replay && fs::read_dir(root)?.count() != files.len() {
            return Err(Blocked::stop(
                "side_effect",
                "The check left extra files during replay.",
                "Keep the replay folder unchanged so both commands work in sequence.",
            ));
        }
        Ok(classify(success, &output, &self.recipe.marker()))
    }

    fn stable(
        &mut self,
        files: &[(&str, &[u8])],
        names: &[String],
        want: Verdict,
        replay: bool,
        previous: Option<Verdict>,
    ) -> Result<Verdict> {
        let first = match previous {
            Some(p) => p,
            None => self.observe(files, names, replay)?,
        };
        if first == want {
            for _ in 1..self.limits.repeat {
                if self.observe(files, names, replay)? != first {
                    return Err(Blocked::stop(
                        "unstable",
                        "The same input produced conflicting results.",
                        "Remove time, randomness and external state from the test.",
                    ));
                }
            }
        }
        Ok(first)
    }

    pub fn test(&mut self, inputs: &[Vec<u8>], want: Verdict) -> Result<Verdict> {
        let mut hash = Sha256::new();
        for input in inputs {
            hash.update((input.len() as u64).to_be_bytes());
            hash.update(input);
        }
        let key: [u8; 32] = hash.finalize().into();
        let previous = self.seen.get(&key).copied();
        if let Some((result, confirmed)) = previous
            && (confirmed || result != want)
        {
            return Ok(result);
        }
        let names = filenames("input", inputs.len());
        let mut files: Vec<_> = names
            .iter()
            .zip(inputs)
            .map(|(n, b)| (n.as_str(), b.as_slice()))
            .collect();
        files.push((&self.recipe.script_name, self.recipe.script.as_bytes()));
        let verdict = self.stable(&files, &names, want, false, previous.map(|v| v.0))?;
        self.seen.insert(key, (verdict, verdict == want));
        Ok(verdict)
    }

    pub fn replay(&mut self, files: &Files) -> Result<()> {
        self.stage = "Replay in clean folders";
        let files: Vec<_> = files
            .iter()
            .map(|(name, b)| (name.as_str(), b.as_slice()))
            .collect();
        for (label, want) in [("failing", Verdict::Fail), ("control", Verdict::Pass)] {
            let names = filenames(label, self.recipe.count);
            if self.stable(&files, &names, want, true, None)? != want {
                return Err(Blocked::stop(
                    "replay",
                    "The exact bundle failed clean replay.",
                    "Remove dependencies on filenames, other files or external state.",
                ));
            }
        }
        Ok(())
    }
}
