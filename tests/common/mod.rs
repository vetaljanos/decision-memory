//! A temporary project and runs of the built executable in it.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};

/// A temporary directory of its own, removed on drop.
pub struct Project(pub PathBuf);

impl Project {
    pub fn empty() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("decision-memory-test-{}-{n}", std::process::id());
        let root = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    /// A config at the root and the records in the default decision directory.
    #[allow(dead_code)]
    pub fn new(config: &str, records: &[(&str, &str)]) -> Self {
        let project = Self::empty();
        project.write("decision-memory.toml", config);
        fs::create_dir_all(project.path("docs/decisions")).unwrap();
        for (name, text) in records {
            project.write(&format!("docs/decisions/{name}"), text);
        }
        project
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        relative.split('/').fold(self.0.clone(), |p, s| p.join(s))
    }

    pub fn write(&self, relative: &str, content: impl AsRef<[u8]>) {
        let path = self.path(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    pub fn run(&self, args: &[&str]) -> Run {
        run_in(&self.0, args)
    }

    /// Like `run`, in the time zone `zone`. Windows does not read `TZ`.
    #[allow(dead_code)]
    pub fn run_in_zone(&self, zone: &str, args: &[&str]) -> Run {
        finished(command(&self.0, args).env("TZ", zone).output().unwrap())
    }

    /// Like `run`, with `input` on standard input.
    #[allow(dead_code)]
    pub fn run_with_input(&self, args: &[&str], input: &[u8]) -> Run {
        let mut child = command(&self.0, args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // A command that refuses early may close the pipe before everything is written.
        let _ = child.stdin.take().unwrap().write_all(input);
        finished(child.wait_with_output().unwrap())
    }

    /// Every entry of the project with its content, a symlink with its target.
    #[allow(dead_code)]
    pub fn snapshot(&self) -> BTreeMap<String, Vec<u8>> {
        let mut entries = BTreeMap::new();
        let mut open = vec![self.0.clone()];
        while let Some(dir) = open.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                let relative = path.strip_prefix(&self.0).unwrap().iter();
                let parts: Vec<_> = relative.map(|p| p.to_string_lossy()).collect();
                let kind = fs::symlink_metadata(&path).unwrap().file_type();
                let content = if kind.is_symlink() {
                    let target = fs::read_link(&path).unwrap();
                    format!("-> {}", target.display()).into_bytes()
                } else if kind.is_dir() {
                    open.push(path.clone());
                    b"<dir>".to_vec()
                } else {
                    fs::read(&path).unwrap()
                };
                entries.insert(parts.join("/"), content);
            }
        }
        entries
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug)]
pub struct Run {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

fn command(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_decision-memory"));
    command.args(args).current_dir(dir);
    command
}

pub fn run_in(dir: &Path, args: &[&str]) -> Run {
    finished(command(dir, args).output().unwrap())
}

fn finished(out: Output) -> Run {
    Run {
        code: out.status.code(),
        stdout: String::from_utf8(out.stdout).unwrap(),
        stderr: String::from_utf8(out.stderr).unwrap(),
    }
}

impl Run {
    /// Stdout of a successful run.
    pub fn ok(&self) -> &str {
        assert_eq!((self.code, self.stderr.as_str()), (Some(0), ""), "{self:?}");
        &self.stdout
    }

    pub fn json(&self) -> Value {
        serde_json::from_str(self.ok()).unwrap()
    }

    /// The `error` object of a failed `--json` run: one line on stdout, the message on stderr.
    pub fn error(&self, exit: i32, command: &str) -> Value {
        assert_eq!(self.code, Some(exit), "{self:?}");
        assert_eq!(self.stdout.matches('\n').count(), 1, "{self:?}");
        assert!(self.stdout.ends_with('\n'), "{self:?}");
        let object: Value = serde_json::from_str(&self.stdout).unwrap();
        let error = object["error"].clone();
        let envelope =
            json!({"schema_version": 1, "command": command, "ok": false, "error": error});
        assert_eq!(object, envelope);
        let message = error["message"].as_str().unwrap();
        assert_eq!(self.stderr, format!("error: {message}\n"));
        error
    }
}
