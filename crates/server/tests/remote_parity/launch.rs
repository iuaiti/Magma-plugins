use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use calcite_parity::vanilla_server;

use super::MANIFEST_DIR;

pub const STDOUT_LOG: &str = "stdout.log";
const STARTUP_LIMIT: Duration = Duration::from_secs(240);
const STOP_LIMIT: Duration = Duration::from_secs(60);

pub struct Server {
    child: Child,
    lines: Receiver<String>,
    log: File,
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

pub fn free_port() -> u16 {
    TcpListener::bind(("127.0.0.1", 0)).and_then(|listener| listener.local_addr()).expect("a local port is free").port()
}

pub fn prepare(dir: &Path, properties: &str) {
    fs::write(dir.join("server.properties"), properties).expect("the scratch dir is writable");
    fs::write(dir.join("eula.txt"), "eula=true\n").expect("the scratch dir is writable");
}

pub fn vanilla(dir: &Path) -> Command {
    vanilla_server(MANIFEST_DIR, dir, &["nogui"])
}

pub fn ours(dir: &Path) -> Command {
    calcite_parity::provide_game_jar(MANIFEST_DIR, dir);
    let mut command = Command::new(env!("CARGO_BIN_EXE_magma-plugin"));
    command.arg("nogui").current_dir(dir);
    command
}

impl Server {
    pub fn start(mut command: Command, dir: &Path) -> Server {
        let log = File::create(dir.join(STDOUT_LOG)).expect("the log is writable");
        let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("the server starts");
        let stdout = child.stdout.take().expect("stdout is piped");
        let (sender, lines) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    return;
                }
            }
        });
        Server { child, lines, log }
    }

    pub fn wait_for(&mut self, text: &str) {
        let deadline = Instant::now() + STARTUP_LIMIT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = self.lines.recv_timeout(left).unwrap_or_else(|_| panic!("the server never printed {text}"));
            writeln!(self.log, "{line}").expect("the log is writable");
            if line.contains(text) {
                return;
            }
        }
    }

    pub fn stop(mut self) {
        let mut stdin = self.child.stdin.take().expect("stdin is piped");
        stdin.write_all(b"stop\n").expect("the server reads its console");
        let deadline = Instant::now() + STOP_LIMIT;
        while let Ok(line) = self.lines.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            writeln!(self.log, "{line}").expect("the log is writable");
        }
        drop(stdin);
        let _ = self.child.wait();
    }
}
