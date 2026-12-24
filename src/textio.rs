//! Reading record files: strict UTF-8, lines, containment and how paths are shown.

use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::error::{Error, Result};

/// The file's text, unchanged; anything but valid UTF-8 is refused.
pub fn read_strict(path: &Path) -> Result<String> {
    let shown = display(path);
    let data = fs::read(path).map_err(|error| unreadable(&shown, &error))?;
    decode(data, &shown)
}

/// The refusal of a file or stream that cannot be read; `shown` names it.
pub fn unreadable(shown: &str, error: &io::Error) -> Error {
    let message = format!("cannot read {shown}: {}", os_message(error));
    Error::refusal("encoding", message).with("file", shown)
}

/// `data` as text; `shown` names its source in the refusal.
pub fn decode(data: Vec<u8>, shown: &str) -> Result<String> {
    String::from_utf8(data).map_err(|error| {
        let start = error.utf8_error().valid_up_to();
        let reason = match (error.utf8_error().error_len(), error.as_bytes()[start]) {
            (None, _) => "unexpected end of data",
            (Some(_), 0xC2..=0xF4) => "invalid continuation byte",
            (Some(_), _) => "invalid start byte",
        };
        let message = format!("{shown} is not valid UTF-8 ({reason} at byte {start})");
        Error::refusal("encoding", message).with("file", shown)
    })
}

pub fn is_markdown(path: &OsStr) -> bool {
    path.as_encoded_bytes().ends_with(b".md")
}

/// Names of the visible `.md` entries of `dir`, in byte order.
pub fn markdown_names(dir: &Path) -> Result<Vec<OsString>> {
    let list = || -> io::Result<Vec<OsString>> {
        fs::read_dir(dir)?
            .map(|entry| Ok(entry?.file_name()))
            .collect()
    };
    let mut names = list().map_err(|error| {
        let message = format!("cannot list {}: {}", display(dir), os_message(&error));
        Error::refusal("internal", message)
    })?;
    names.retain(|name| is_markdown(name) && !name.as_encoded_bytes().starts_with(b"."));
    names.sort_by(|a, b| a.as_encoded_bytes().cmp(b.as_encoded_bytes()));
    Ok(names)
}

/// The system's own words, without the ` (os error N)` that Rust appends.
pub fn os_message(error: &io::Error) -> String {
    let message = error.to_string();
    match message.find(" (os error ") {
        Some(at) => message[..at].to_owned(),
        None => message,
    }
}

/// White space, including the four ASCII separator controls, as the reference tool has it.
pub fn is_blank(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

/// Lines as (byte offset, content without its `\n` or `\r\n`). Only `\n` ends a line.
///
/// Unlike `str::lines`, a `\r` at the very end of the text is removed too.
pub fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut offset = 0;
    text.split_inclusive('\n').map(move |raw| {
        let start = offset;
        offset += raw.len();
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        (start, line.strip_suffix('\r').unwrap_or(line))
    })
}

/// Lines with their offsets that are neither a code fence nor inside one, numbered from 1.
pub fn lines_outside_fences(text: &str) -> impl Iterator<Item = (usize, usize, &str)> {
    let mut in_fence = false;
    lines(text).zip(1..).filter_map(move |((start, line), n)| {
        if line.starts_with("```") || line.starts_with("~~~") {
            in_fence = !in_fence;
            return None;
        }
        (!in_fence).then_some((n, start, line))
    })
}

/// `line` split after its list bullet; the bullet is empty when there is none.
pub fn split_bullet(line: &str) -> (&str, &str) {
    let bulleted = ["- ", "* ", "+ "].iter().any(|b| line.starts_with(b));
    line.split_at(if bulleted { 2 } else { 0 })
}

/// What follows the colon of a `Key: value` line with an optional list bullet.
pub fn after_key<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    split_bullet(line).1.strip_prefix(key)?.strip_prefix(':')
}

/// The value of a `Key: value` line with an optional list bullet, trimmed of spaces and tabs.
pub fn line_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    Some(after_key(line, key)?.trim_matches([' ', '\t']))
}

/// The real path of the entry `name` of `dir`; refused when it lies outside `dir`.
pub fn resolve_inside(dir: &Path, name: &OsString) -> Result<PathBuf> {
    let root = resolve(dir);
    let real = resolve(&root.join(name));
    if real.starts_with(&root) {
        return Ok(real);
    }
    let shown = display(&dir.join(name));
    let message = format!(
        "{shown} resolves outside the decision directory ({})",
        display(&real)
    );
    Err(Error::refusal("escapes-decision-dir", message).with("file", shown))
}

/// `path` with all symlinks followed. A path that does not exist is followed as far as it goes, so
/// that a dangling link still shows where it points.
pub fn resolve(path: &Path) -> PathBuf {
    if let Ok(real) = fs::canonicalize(path) {
        return without_verbatim(&real);
    }
    let parts = |p: &Path| -> Vec<OsString> { p.iter().rev().map(OsString::from).collect() };
    let mut real = PathBuf::new();
    let mut rest = parts(path);
    let mut followed = HashSet::new();
    while let Some(part) = rest.pop() {
        if part == "." {
            continue;
        }
        if part == ".." {
            real.pop();
            continue;
        }
        let next = real.join(&part);
        // A bare Windows prefix is left alone: `C:` means the current directory of that drive, and
        // the root that follows would cut off all but the prefix of what replaced it.
        let is_prefix = matches!(
            Path::new(&part).components().next(),
            Some(Component::Prefix(_))
        );
        match fs::read_link(&next) {
            // Each link is followed once, so that loops end; a loop stays unresolved.
            Ok(target) if followed.insert(next.clone()) => rest.extend(parts(&target)),
            // What exists gets the form that `canonicalize` gives, such as long for short names.
            _ if next.has_root() && !is_prefix => {
                real = fs::canonicalize(&next).map_or(next, |found| without_verbatim(&found));
            }
            _ => real = next,
        }
    }
    without_verbatim(&real)
}

/// Windows reports real paths in the `\\?\` form; everything here uses the ordinary one.
fn without_verbatim(path: &Path) -> PathBuf {
    match path.to_str() {
        Some(text) if cfg!(windows) => match text.strip_prefix(r"\\?\UNC\") {
            Some(share) => PathBuf::from(format!(r"\\{share}")),
            None => PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(text)),
        },
        _ => path.to_owned(),
    }
}

/// A path for people and JSON: `/` as the separator on every system.
pub fn display(path: &Path) -> String {
    let text = without_verbatim(path).to_string_lossy().into_owned();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text
    }
}
