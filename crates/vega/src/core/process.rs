use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use super::Result;

const KEPT_STDERR: usize = 2000;
const CLOSE_WAIT: Duration = Duration::from_secs(2);
const LAST_WORDS_WAIT: Duration = Duration::from_secs(2);
const PACE: Duration = Duration::from_millis(20);

pub(super) type Input = Sender<String>;

#[derive(Debug)]
pub(super) struct Process {
    child: Arc<Mutex<Child>>,
}

pub(super) struct Lines {
    child: Arc<Mutex<Child>>,
    stdout: Box<dyn Read + Send>,
    said: Receiver<String>,
}

pub(super) fn spawn(command: &mut Command) -> Result<(Process, Input, Lines)> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (stdin, stdout, stderr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    let child = Arc::new(Mutex::new(child));
    let (last_words, said) = mpsc::channel();
    thread::spawn(move || {
        let _ = last_words.send(stderr.map(tail).unwrap_or_default());
    });
    let (input, queued) = mpsc::channel();
    if let Some(stdin) = stdin {
        thread::spawn(move || feed(stdin, &queued));
    }
    let lines = Lines {
        child: Arc::clone(&child),
        stdout: stdout.map_or_else(
            || Box::new(std::io::empty()) as Box<dyn Read + Send>,
            |out| Box::new(out),
        ),
        said,
    };
    Ok((Process { child }, input, lines))
}

fn feed(mut stdin: impl Write, queued: &Receiver<String>) {
    for text in queued {
        if stdin.write_all(text.as_bytes()).is_err() || stdin.flush().is_err() {
            return;
        }
    }
}

fn tail(mut stderr: impl Read) -> String {
    let mut tail = Vec::new();
    let mut chunk = [0u8; 4096];
    while let Some(read) = stderr.read(&mut chunk).ok().filter(|read| *read > 0) {
        tail.extend_from_slice(&chunk[..read]);
        let over = tail.len().saturating_sub(KEPT_STDERR);
        tail.drain(..over);
    }
    String::from_utf8_lossy(&tail).trim().to_owned()
}

impl Lines {
    pub(super) fn read(self, mut take: impl FnMut(&[u8]) -> bool) -> String {
        let mut reader = BufReader::with_capacity(1 << 20, self.stdout);
        let mut line = Vec::new();
        while reader.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
            if !take(&line) {
                break;
            }
            line.clear();
        }
        if ended_well(&self.child) {
            String::new()
        } else {
            self.said.recv_timeout(LAST_WORDS_WAIT).unwrap_or_default()
        }
    }
}

fn ended_well(child: &Mutex<Child>) -> bool {
    loop {
        let Ok(status) = child.lock().map(|mut child| child.try_wait()) else {
            return true;
        };
        match status {
            Ok(Some(status)) => return status.success(),
            Ok(None) => thread::sleep(PACE),
            Err(_) => return true,
        }
    }
}

impl Process {
    pub(super) fn close(&self) {
        let deadline = Instant::now() + CLOSE_WAIT;
        loop {
            let Ok(mut child) = self.child.lock() else {
                return;
            };
            match child.try_wait() {
                Ok(None) if Instant::now() < deadline => {}
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return;
                }
                _ => return,
            }
            drop(child);
            thread::sleep(PACE);
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.close();
    }
}
