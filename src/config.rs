//! `decision-memory.toml`: where it is found and what it may hold.

use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};

use toml::{Table, Value};

use crate::error::{Error, Result};
use crate::language::Language;
use crate::textio;

pub const FILE_NAME: &str = "decision-memory.toml";
pub const DEFAULT_DIR: &str = "docs/decisions";
pub const DEFAULT_PREFIX: &str = "D";
pub const PREFIX_GRAMMAR: &str = "[A-Za-z][A-Za-z0-9]{0,15}";
const KEYS: [&str; 5] = [
    "decision_dir",
    "id_prefix",
    "language",
    "layouts",
    "spec_sources",
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// One decision per file, `<ID>-<slug>.md`.
    SingleFile,
    /// Any number of `## <ID>` sections per file.
    MultiDecision,
}

impl Layout {
    pub fn name(self) -> &'static str {
        match self {
            Layout::SingleFile => "single-file",
            Layout::MultiDecision => "multi-decision",
        }
    }
}

pub struct Config {
    /// The directory of the config file; relative paths in it start here.
    pub base: PathBuf,
    pub decision_dir: PathBuf,
    /// `decision_dir` as the config writes it.
    pub decision_dir_text: String,
    pub id_prefix: String,
    /// The language that new records must have; none when any will do.
    pub language: Option<Language>,
    pub layouts: Vec<Layout>,
    /// Existing directories and `*.md` files whose sections `search` finds too.
    pub spec_sources: Vec<PathBuf>,
}

/// Loads `file`, or else the nearest `decision-memory.toml` at or above the current directory.
pub fn load(file: Option<&Path>) -> Result<Config> {
    if file.is_some_and(|f| f.as_os_str().is_empty()) {
        return Err(Error::usage("--config must not be empty".to_owned()));
    }
    let cwd = current_dir()?;
    let path = match file {
        Some(file) => normalize(&cwd.join(file)),
        None => nearest(&cwd).ok_or_else(|| {
            let start = textio::display(&cwd);
            let message = format!(
                "no {FILE_NAME} in {start} or any directory above it; \
                 run `decision-memory init` at the project root or pass --config FILE"
            );
            Error::config("config", message)
        })?,
    };
    read(&path, &textio::display(file.unwrap_or(&path)), false)
}

/// Like `load` without a file, for `init`: none when there is no config, and the decision directory
/// may be missing.
pub fn load_for_init(cwd: &Path) -> Result<Option<Config>> {
    let path = nearest(cwd);
    path.map(|path| read(&path, &textio::display(&path), true))
        .transpose()
}

pub fn current_dir() -> Result<PathBuf> {
    env::current_dir().map_err(|error| {
        let reason = textio::os_message(&error);
        let message = format!("cannot find the current directory: {reason}");
        Error::config("config", message)
    })
}

fn nearest(cwd: &Path) -> Option<PathBuf> {
    cwd.ancestors()
        .map(|dir| dir.join(FILE_NAME))
        .find(|path| path.is_file())
}

/// Reads the config file `path`; `shown` names it in messages.
fn read(path: &Path, shown: &str, dir_may_be_missing: bool) -> Result<Config> {
    if !path.is_file() {
        let message = format!("config file {shown} does not exist or is not a regular file");
        return Err(Error::config("config", message));
    }
    let unreadable = |reason: String| {
        Error::config(
            "config",
            format!("cannot read config file {shown}: {reason}"),
        )
    };
    let text = fs::read_to_string(path).map_err(|e| unreadable(textio::os_message(&e)))?;
    let table: Table = text
        .parse()
        .map_err(|e: toml::de::Error| unreadable(e.to_string().trim_end().to_owned()))?;

    let mut unknown: Vec<&String> = table.keys().filter(|k| !KEYS.contains(&&***k)).collect();
    unknown.sort();
    if let Some(key) = unknown.first() {
        let message = format!("unknown config key '{key}' in {shown}");
        return Err(Error::config(key, message));
    }
    let base = path.parent().unwrap_or(path);
    let decision_dir_text = decision_dir_text(table.get("decision_dir"))?;
    let decision_dir = normalize(&base.join(&decision_dir_text));
    check_decision_dir(&decision_dir, dir_may_be_missing)?;
    Ok(Config {
        decision_dir,
        decision_dir_text,
        layouts: layouts(table.get("layouts"))?,
        id_prefix: id_prefix(table.get("id_prefix"))?,
        language: language(table.get("language"))?,
        spec_sources: spec_sources(table.get("spec_sources"), base)?,
        base: base.to_owned(),
    })
}

fn decision_dir_text(value: Option<&Value>) -> Result<String> {
    match value {
        None => Ok(DEFAULT_DIR.to_owned()),
        Some(Value::String(text)) if !text.is_empty() => Ok(text.clone()),
        Some(_) => {
            let message = "config key 'decision_dir' must be a non-empty string".to_owned();
            Err(Error::config("decision_dir", message))
        }
    }
}

/// Refuses a `dir` that is no directory; with `may_be_missing` one that can be created is fine.
pub fn check_decision_dir(dir: &Path, may_be_missing: bool) -> Result<()> {
    if dir.is_dir() || may_be_missing && can_be_created(dir) {
        return Ok(());
    }
    let shown = textio::display(dir);
    let message = format!("decision_dir {shown} is not an existing directory");
    Err(Error::config("decision_dir", message))
}

/// Whether nothing has the name `dir` and the nearest existing entry above it is a directory.
fn can_be_created(dir: &Path) -> bool {
    let exists = |path: &&Path| fs::symlink_metadata(path).is_ok();
    let nearest = dir.ancestors().find(exists);
    nearest.is_some_and(|found| found != dir && found.is_dir())
}

fn layouts(value: Option<&Value>) -> Result<Vec<Layout>> {
    let Some(value) = value else {
        return Ok(vec![Layout::SingleFile]);
    };
    parse_layouts(value).ok_or_else(|| {
        let message = "config key 'layouts' must be a non-empty list of unique values \
                       from 'single-file', 'multi-decision'";
        Error::config("layouts", message.to_owned())
    })
}

fn parse_layouts(value: &Value) -> Option<Vec<Layout>> {
    let mut layouts = Vec::new();
    for item in value.as_array()? {
        let name = item.as_str()?;
        let layout = [Layout::SingleFile, Layout::MultiDecision]
            .into_iter()
            .find(|layout| layout.name() == name)?;
        if layouts.contains(&layout) {
            return None;
        }
        layouts.push(layout);
    }
    (!layouts.is_empty()).then_some(layouts)
}

fn id_prefix(value: Option<&Value>) -> Result<String> {
    match value {
        None => Ok(DEFAULT_PREFIX.to_owned()),
        Some(Value::String(prefix)) if is_prefix(prefix) => Ok(prefix.clone()),
        Some(_) => {
            let message = "config key 'id_prefix' must match ".to_owned() + PREFIX_GRAMMAR;
            Err(Error::config("id_prefix", message))
        }
    }
}

fn language(value: Option<&Value>) -> Result<Option<Language>> {
    let Some(value) = value else {
        return Ok(None);
    };
    let language = value.as_str().and_then(Language::from_key);
    language.map(Some).ok_or_else(|| {
        let message = "config key 'language' must be 'en' or 'ru'";
        Error::config("language", message.to_owned())
    })
}

fn spec_sources(value: Option<&Value>, base: &Path) -> Result<Vec<PathBuf>> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let error = |message: String| Error::config("spec_sources", message);
    let texts = value.as_array().and_then(|items| {
        let texts = items.iter().map(|item| item.as_str());
        texts.collect::<Option<Vec<&str>>>()
    });
    let texts = texts.filter(|t| !t.is_empty() && !t.contains(&""));
    let texts = texts.ok_or_else(|| {
        let message = "config key 'spec_sources' must be a non-empty list of non-empty paths";
        error(message.to_owned())
    })?;
    let mut paths = Vec::new();
    for text in texts {
        let path = normalize(&base.join(text));
        if !path.is_dir() && !(path.is_file() && textio::is_markdown(path.as_os_str())) {
            let shown = textio::display(&path);
            let problem = if path.exists() {
                "is neither a directory nor a *.md file"
            } else {
                "does not exist"
            };
            return Err(error(format!("spec_sources entry {shown} {problem}")));
        }
        paths.push(path);
    }
    Ok(paths)
}

pub fn is_prefix(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text.len() <= 16
        && text.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// Resolves `.` and `..` by name only, without following symlinks.
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            _ => out.push(part),
        }
    }
    out
}
