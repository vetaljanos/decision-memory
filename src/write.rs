//! Writing record files: the lock on the decision directory and atomic replacement and creation.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process;

use crate::error::{Error, Result};
use crate::textio;

/// The exclusive lock on a decision directory, held until this is dropped.
pub struct Lock {
    _file: File,
}

/// Waits for the lock on `dir`.
pub fn lock(dir: &Path) -> Result<Lock> {
    let locked = lock_target(dir).and_then(|file| file.lock().map(|()| file));
    match locked {
        Ok(file) => Ok(Lock { _file: file }),
        Err(error) => {
            let shown = textio::display(dir);
            let reason = textio::os_message(&error);
            let message = format!("cannot lock {shown}: {reason}");
            Err(Error::refusal("internal", message))
        }
    }
}

#[cfg(not(windows))]
fn lock_target(dir: &Path) -> io::Result<File> {
    File::open(dir)
}

/// Windows cannot lock a directory: a file in the user's temporary directory stands for it.
#[cfg(windows)]
fn lock_target(dir: &Path) -> io::Result<File> {
    // FNV-1a, written out because std's hasher may change between Rust releases.
    let real = textio::resolve(dir);
    let hash = real
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        });
    let path = std::env::temp_dir().join(format!("decision-memory-{hash:016x}.lock"));
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
}

/// New content for a file, complete in a temporary file next to it, which is removed on drop.
pub struct Staged {
    temporary: PathBuf,
    target: PathBuf,
    /// The content that `target` must still have; none when it must not exist yet.
    old: Option<String>,
}

impl Staged {
    /// `new` for the existing file `target`, which held `old` when it was read. `target` is a
    /// resolved path, so that a symlink to it stays one.
    pub fn replacement(target: &Path, old: &str, new: &str) -> Result<Self> {
        Self::write(target, Some(old.to_owned()), new).map_err(|e| cannot_write(target, &e))
    }

    /// `text` for the new file `target`.
    pub fn creation(target: &Path, text: &str) -> Result<Self> {
        Self::write(target, None, text).map_err(|e| cannot_write(target, &e))
    }

    fn write(target: &Path, old: Option<String>, new: &str) -> io::Result<Self> {
        let (mut file, temporary) = temporary_file(target)?;
        let staged = Self {
            temporary,
            target: target.to_owned(),
            old,
        };
        #[cfg(unix)]
        if staged.old.is_some() {
            file.set_permissions(fs::metadata(target)?.permissions())?;
        }
        file.write_all(new.as_bytes())?;
        file.sync_all()?;
        Ok(staged)
    }

    /// Puts the new content in place, unless another program has touched the target.
    pub fn commit(self) -> Result<()> {
        let target = &self.target;
        let Some(old) = &self.old else {
            // Renaming would replace a file that has just appeared; an empty one of our own is safe.
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(target)
                .map_err(|error| match error.kind() {
                    io::ErrorKind::AlreadyExists => {
                        let shown = textio::display(target);
                        let message = format!("{shown} already exists; nothing written");
                        Error::refusal("exists", message).with("file", shown)
                    }
                    _ => cannot_write(target, &error),
                })?;
            return fs::rename(&self.temporary, target).map_err(|error| {
                let _ = fs::remove_file(target);
                cannot_write(target, &error)
            });
        };
        let current = fs::read(target).map_err(|error| cannot_write(target, &error))?;
        if current != old.as_bytes() {
            let shown = textio::display(target);
            let message = format!("{shown} changed since it was read and was not overwritten");
            return Err(Error::refusal("internal", message).with("file", shown));
        }
        fs::rename(&self.temporary, target).map_err(|error| cannot_write(target, &error))
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        // After a successful rename there is nothing left to remove.
        let _ = fs::remove_file(&self.temporary);
    }
}

/// A new empty file next to `target`, under a name that no command takes for a record.
fn temporary_file(target: &Path) -> io::Result<(File, PathBuf)> {
    let mut n = 0;
    loop {
        let path = target.with_file_name(format!(".dm-{}-{n}.tmp", process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            // Left behind by a killed process with the same number.
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => n += 1,
            result => return result.map(|file| (file, path)),
        }
    }
}

fn cannot_write(target: &Path, error: &io::Error) -> Error {
    let shown = textio::display(target);
    let message = format!("cannot write {shown}: {}", textio::os_message(error));
    Error::refusal("internal", message).with("file", shown)
}
