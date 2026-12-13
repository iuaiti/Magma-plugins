use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use calcite_parity::{FolderRun, scratch_label, vanilla_server};

use super::MANIFEST_DIR;

pub const STDOUT_LOG: &str = "stdout.log";
pub const STDERR_LOG: &str = "stderr.log";
const STOP: &str = "stop\n";
const STARTS: &str = "starts";
const FAILS: &str = "fails";
const READY: &str = "]: Done (";
const CRASHED: &str = "]: Exception stopping the server";
const STARTUP_LIMIT: Duration = Duration::from_secs(240);
const STOP_LIMIT: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(50);

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        if let Ok(None) = self.0.try_wait() {
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}

pub fn prepare(dir: &Path, properties: &str) {
    fs::write(dir.join("server.properties"), properties).expect("the scratch dir is writable");
    fs::write(dir.join("eula.txt"), "eula=true\n").expect("the scratch dir is writable");
}

pub fn vanilla(dir: &Path, args: &[&str]) -> Command {
    vanilla_server(MANIFEST_DIR, dir, args)
}

pub fn ours(dir: &Path, args: &[&str]) -> Command {
    calcite_parity::provide_game_jar(MANIFEST_DIR, dir);
    let mut command = Command::new(env!("CARGO_BIN_EXE_magma-plugin"));
    command.args(args).current_dir(dir).env_remove("DISPLAY");
    command
}

pub fn vanilla_start_and_stop(dir: &Path, args: &[&str], starts: bool, note: impl FnOnce() -> String) -> String {
    let mut recipe: Vec<&[u8]> = args.iter().map(|argument| argument.as_bytes()).collect();
    recipe.extend([STOP.as_bytes(), if starts { STARTS } else { FAILS }.as_bytes(), include_bytes!("launch.rs").as_slice()]);
    FolderRun { manifest_dir: MANIFEST_DIR, label: &scratch_label(dir), recipe: &recipe, dir, texts: &[STDOUT_LOG, STDERR_LOG] }.run(|| {
        start_and_stop(vanilla(dir, args), dir, "vanilla", starts);
        note()
    })
}

pub fn start_and_stop(command: Command, dir: &Path, what: &str, starts: bool) {
    start_and_type(command, dir, what, starts, STOP);
}

pub fn start_and_type(mut command: Command, dir: &Path, what: &str, starts: bool, typed: &str) {
    let mut log = File::create(dir.join(STDOUT_LOG)).expect("the log is writable");
    let errors = File::create(dir.join(STDERR_LOG)).expect("the log is writable");
    let mut child = Running(
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(errors)
            .spawn()
            .unwrap_or_else(|error| panic!("{what} can't start: {error}")),
    );
    let stdout = child.0.stdout.take().expect("stdout is piped");
    let (lines, received) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if lines.send(line).is_err() {
                return;
            }
        }
    });
    let deadline = Instant::now() + STARTUP_LIMIT;
    let mut stdin = child.0.stdin.take();
    let mut stopping_by = None;
    let mut crashed = false;
    loop {
        match received.recv_timeout(POLL) {
            Ok(line) => {
                writeln!(log, "{line}").expect("the log is writable");
                crashed |= line.contains(CRASHED);
                if line.contains(READY)
                    && let Some(mut input) = stdin.take()
                {
                    input.write_all(typed.as_bytes()).expect("the server reads its console");
                    stopping_by = Some(Instant::now() + STOP_LIMIT);
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if crashed {
                    child.0.kill().expect("a crashed server can be killed");
                    break;
                }
                let limit = stopping_by.unwrap_or(deadline);
                assert!(Instant::now() < limit, "{what} didn't {} in time", if stopping_by.is_some() { "stop" } else { "start" });
            }
        }
    }
    let status = child.0.wait().expect("the server exits");
    assert_eq!(stopping_by.is_some(), starts, "{what} exited with {status}, and was expected to start: {starts}");
}
