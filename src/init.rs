//! The `init` command: sets up a project and the instructions for its agents.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, json};
use toml::Value;

use crate::commands::Output;
use crate::config::{self, Config, Layout};
use crate::error::{Error, Result};
use crate::instructions::{self, Problem};
use crate::language::{Language, Share};
use crate::scan;
use crate::textio;
use crate::write::Staged;

const AGENTS: &str = "AGENTS.md";
const CODEX_OVERRIDE: &str = "AGENTS.override.md";
const CLAUDE: &str = "CLAUDE.md";
/// Where Claude Code looks for a project's instructions, and how each place can import AGENTS.md.
const CLAUDE_FILES: [(&str, &[&str]); 2] = [
    (CLAUDE, &["@AGENTS.md", "@./AGENTS.md"]),
    (".claude/CLAUDE.md", &["@../AGENTS.md"]),
];

/// One file of the project, and what has to be written to it.
struct Planned {
    /// As it is shown, relative to the project root.
    path: String,
    /// With symlinks followed.
    real: PathBuf,
    /// The present content; none when the file does not exist.
    old: Option<String>,
    new: String,
    /// It is the same file as AGENTS.md, which writes it.
    shared: bool,
}

impl Planned {
    fn action(&self) -> &'static str {
        match &self.old {
            None => "created",
            Some(old) if *old == self.new => "unchanged",
            Some(_) => "updated",
        }
    }

    /// A file that is there and stays as it is, whatever it holds.
    fn unchanged(path: &str, real: PathBuf) -> Self {
        Self {
            path: path.to_owned(),
            real,
            old: Some(String::new()),
            new: String::new(),
            shared: false,
        }
    }

    fn stage(&self) -> Result<Option<Staged>> {
        if self.shared {
            return Ok(None);
        }
        match &self.old {
            None => Staged::creation(&self.real, &self.new).map(Some),
            Some(old) if *old == self.new => Ok(None),
            Some(old) => Staged::replacement(&self.real, old, &self.new).map(Some),
        }
    }
}

pub fn run(dir: Option<&Path>, prefix: Option<&str>, language: Option<&str>) -> Result<Output> {
    let cwd = config::current_dir()?;
    check_arguments(dir, prefix)?;
    let language = language.map(parse_language).transpose()?;
    let (config, is_new) = match config::load_for_init(&cwd)? {
        Some(config) => {
            check_same(&config, &cwd, dir, prefix)?;
            check_same_language(&config, language)?;
            (config, false)
        }
        None => (new_config(&cwd, dir, prefix, language)?, true),
    };
    let root = textio::resolve(&config.base);
    let dir_shown = match config.decision_dir.strip_prefix(&config.base) {
        Ok(inside) if inside.as_os_str().is_empty() => ".".to_owned(),
        Ok(inside) => textio::display(inside),
        Err(_) => textio::display(Path::new(&config.decision_dir_text)),
    };
    let block = instructions::block(&config, &dir_shown);

    let agents = agents_file(&root, &block)?;
    let claude = claude_file(&root, &block, &agents)?;
    let real_dir = textio::resolve(&config.decision_dir);
    let config_path = textio::resolve(&root.join(config::FILE_NAME));
    let mut config_file = Planned::unchanged(config::FILE_NAME, config_path);
    if is_new {
        config_file.old = None;
        config_file.new = config_text(&config);
    }
    let mut files = vec![config_file, agents, claude];
    if files.iter().any(|file| lies_in(&real_dir, &file.real)) {
        let message = format!("the decision directory {dir_shown} has the name of another file");
        return Err(Error::config("decision_dir", message));
    }
    if let Some(keep) = keep_file(&config, &real_dir, &dir_shown)? {
        files.insert(1, keep);
    }
    check_distinct(&root, &files)?;

    // Everything that can fail early does so before the first write.
    let parent = |file: &Planned| file.real.parent().map(Path::to_owned);
    let (ready, waiting): (Vec<&Planned>, Vec<&Planned>) = files
        .iter()
        .partition(|file| parent(file).is_some_and(|dir| dir.is_dir()));
    let mut staged = Vec::new();
    for file in ready {
        staged.extend(file.stage()?.map(|staged| (file.path.as_str(), staged)));
    }
    let parents = waiting.iter().filter_map(|file| parent(file));
    for dir in parents.chain([real_dir]) {
        fs::create_dir_all(&dir).map_err(|error| {
            let shown = textio::display(&dir);
            let reason = textio::os_message(&error);
            let message = format!("cannot create {shown}: {reason}");
            Error::refusal("internal", message).with("file", shown)
        })?;
    }
    for file in waiting {
        staged.extend(file.stage()?.map(|staged| (file.path.as_str(), staged)));
    }
    let mut written = Vec::new();
    for (path, staged) in staged {
        staged.commit().map_err(|mut error| {
            if !written.is_empty() {
                error.message.push_str(&format!(
                    "; already written: {}; repeat the command to complete the setup",
                    written.join(", ")
                ));
            }
            error
        })?;
        written.push(path);
    }

    let mut notes = Vec::new();
    if root.join(CODEX_OVERRIDE).exists() {
        notes.push(format!(
            "Codex reads {CODEX_OVERRIDE} instead of {AGENTS}, so it does not see these \
             instructions; {CODEX_OVERRIDE} was not changed"
        ));
    }
    notes.extend(language_note(&config));
    Ok(output(&config.base, &files, &notes))
}

/// Proposes a language for records that nearly all have the same one, when the config sets none.
fn language_note(config: &Config) -> Option<String> {
    if config.language.is_some() {
        return None;
    }
    // The setup does not depend on the records, so broken ones only leave this out.
    let records = scan::discover(config).ok()?;
    let share = Share::of(records.iter().map(|record| record.text.as_str()));
    let language = share.proposal()?;
    Some(format!(
        "{} of the letters in the existing decisions are Cyrillic, quotes and code left out. To keep \
         new decisions in {}, add the line `{}` to {} and run `decision-memory init` again",
        share.percent(),
        language.name(),
        language.config_line(),
        config::FILE_NAME
    ))
}

/// Whether `path` is `file` or would be below it. Names that differ in case only are the same file on
/// most disks of macOS and Windows.
fn lies_in(path: &Path, file: &Path) -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        let folded = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
        folded(path).starts_with(folded(file))
    } else {
        path.starts_with(file)
    }
}

/// Refuses two files that would be written to one place, or one below the other.
fn check_distinct(root: &Path, files: &[Planned]) -> Result<()> {
    let own: Vec<&Planned> = files.iter().filter(|file| !file.shared).collect();
    for (index, file) in own.iter().enumerate() {
        for other in &own[..index] {
            if lies_in(&file.real, &other.real) || lies_in(&other.real, &file.real) {
                let message = format!(
                    "{} and {} lead to the same place ({}); nothing written",
                    other.path,
                    file.path,
                    textio::display(&file.real)
                );
                let shown = textio::display(&root.join(&file.path));
                return Err(Error::refusal("same-file", message).with("file", shown));
            }
        }
    }
    Ok(())
}

/// The errors of the command line that do not depend on the project.
fn check_arguments(dir: Option<&Path>, prefix: Option<&str>) -> Result<()> {
    if let Some(dir) = dir {
        let text = dir.to_str().unwrap_or("");
        if text.is_empty() || text.contains(char::is_control) || dir.has_root() {
            return Err(dir_error(
                "must be a relative path without control characters",
            ));
        }
    }
    if prefix.is_some_and(|prefix| !config::is_prefix(prefix)) {
        let message = format!("argument --prefix must match {}", config::PREFIX_GRAMMAR);
        return Err(Error::usage(message).with("argument", "prefix"));
    }
    Ok(())
}

fn parse_language(key: &str) -> Result<Language> {
    Language::from_key(key).ok_or_else(|| {
        let message = "argument --language must be en or ru".to_owned();
        Error::usage(message).with("argument", "language")
    })
}

fn dir_error(problem: &str) -> Error {
    Error::usage(format!("argument --dir {problem}")).with("argument", "dir")
}

/// Refuses options that differ from the existing config.
fn check_same(config: &Config, cwd: &Path, dir: Option<&Path>, prefix: Option<&str>) -> Result<()> {
    let same_dir = dir.is_none_or(|dir| {
        let dir = config::normalize(&cwd.join(dir));
        textio::resolve(&dir) == textio::resolve(&config.decision_dir)
    });
    if same_dir && prefix.is_none_or(|prefix| prefix == config.id_prefix) {
        return Ok(());
    }
    let shown = textio::display(&config.base.join(config::FILE_NAME));
    let message = format!(
        "{shown} already sets the decision directory {} and the prefix {}; nothing written",
        textio::display(&config.decision_dir),
        config.id_prefix
    );
    Err(Error::refusal("already-configured", message).with("file", shown))
}

/// Refuses a `language` option that differs from the existing config.
fn check_same_language(config: &Config, language: Option<Language>) -> Result<()> {
    let Some(wanted) = language.filter(|_| language != config.language) else {
        return Ok(());
    };
    let shown = textio::display(&config.base.join(config::FILE_NAME));
    let wanted = wanted.config_line();
    let problem = match config.language {
        Some(present) => format!(
            "already has the line `{}`; change it to `{wanted}`",
            present.config_line()
        ),
        None => format!("exists and sets no language; add the line `{wanted}` to it"),
    };
    let message =
        format!("{shown} {problem} and run `decision-memory init` again; nothing written");
    Err(Error::refusal("already-configured", message).with("file", shown))
}

/// The config of a new project at `root`.
fn new_config(
    root: &Path,
    dir: Option<&Path>,
    prefix: Option<&str>,
    language: Option<Language>,
) -> Result<Config> {
    let dir = dir.unwrap_or(Path::new(config::DEFAULT_DIR));
    let decision_dir = config::normalize(&root.join(dir));
    let leaves = || dir_error("must not leave the project");
    let inside = decision_dir.strip_prefix(root).map_err(|_| leaves())?;
    if !textio::resolve(&decision_dir).starts_with(textio::resolve(root)) {
        return Err(leaves());
    }
    config::check_decision_dir(&decision_dir, true)?;
    let path = root.join(config::FILE_NAME);
    if fs::symlink_metadata(&path).is_ok() {
        let shown = textio::display(&path);
        let message = format!("config file {shown} is not a regular file");
        return Err(Error::config("config", message));
    }
    let decision_dir_text = match textio::display(inside) {
        text if text.is_empty() => ".".to_owned(),
        text => text,
    };
    Ok(Config {
        base: root.to_owned(),
        decision_dir,
        decision_dir_text,
        id_prefix: prefix.unwrap_or(config::DEFAULT_PREFIX).to_owned(),
        language,
        layouts: vec![Layout::SingleFile],
        spec_sources: Vec::new(),
    })
}

fn config_text(config: &Config) -> String {
    let dir = Value::from(config.decision_dir_text.as_str());
    let prefix = Value::from(config.id_prefix.as_str());
    let mut text = format!("decision_dir = {dir}\nid_prefix = {prefix}\n");
    if let Some(language) = config.language {
        text.push_str(&language.config_line());
        text.push('\n');
    }
    text
}

/// The `.gitkeep` of the decision directory, when it has one or needs one.
fn keep_file(config: &Config, real_dir: &Path, dir_shown: &str) -> Result<Option<Planned>> {
    let real = real_dir.join(".gitkeep");
    let exists = fs::symlink_metadata(&real).is_ok();
    // The project root holds the config, though perhaps not yet.
    let is_root = real_dir == textio::resolve(&config.base);
    let filled = is_root
        || real_dir.is_dir()
            && holds_visible_file(real_dir).map_err(|error| {
                let shown = textio::display(&config.decision_dir);
                let message = format!("cannot list {shown}: {}", textio::os_message(&error));
                Error::refusal("internal", message)
            })?;
    let path = format!("{}/.gitkeep", dir_shown.trim_end_matches('/'));
    let mut keep = Planned::unchanged(&path, real);
    if !exists {
        keep.old = None;
    }
    Ok((exists || !filled).then_some(keep))
}

/// Whether `dir` has a visible file at any depth. Hidden ones, such as `.DS_Store`, are often ignored
/// by git, and a fresh checkout would then lack the directory.
fn holds_visible_file(dir: &Path) -> io::Result<bool> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_name().as_encoded_bytes().starts_with(b".") {
            continue;
        }
        if !entry.file_type()?.is_dir() || holds_visible_file(&entry.path())? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn agents_file(root: &Path, block: &str) -> Result<Planned> {
    let (real, old) = read(root, AGENTS)?;
    with_block(root, AGENTS, real, old, block)
}

/// The file through which Claude Code gets the instructions.
fn claude_file(root: &Path, block: &str, agents: &Planned) -> Result<Planned> {
    let mut first = None;
    for (path, imports) in CLAUDE_FILES {
        let place = fs::symlink_metadata(root.join(path));
        // This also finds a place that AGENTS.md is a link to and that does not exist yet.
        if textio::resolve(&root.join(path)) == agents.real {
            if place.is_ok_and(|place| place.is_symlink()) {
                return Ok(Planned {
                    shared: true,
                    ..Planned::unchanged(path, agents.real.clone())
                });
            }
            return Ok(Planned {
                path: path.to_owned(),
                real: agents.real.clone(),
                old: agents.old.clone(),
                new: agents.new.clone(),
                shared: true,
            });
        }
        if place.is_err() {
            continue;
        }
        let (real, old) = read(root, path)?;
        let text = old.as_deref().unwrap_or("");
        if instructions::imports(text, imports) {
            return Ok(Planned::unchanged(path, real));
        }
        first.get_or_insert((path, real, old));
    }
    match first {
        Some((path, real, old)) => with_block(root, path, real, old, block),
        None => Ok(Planned {
            path: CLAUDE.to_owned(),
            real: root.join(CLAUDE),
            old: None,
            new: format!("@{AGENTS}\n"),
            shared: false,
        }),
    }
}

/// The real path of the instruction file `path` and its text, if it exists.
fn read(root: &Path, path: &str) -> Result<(PathBuf, Option<String>)> {
    let shown = root.join(path);
    let real = textio::resolve(&shown);
    if !real.starts_with(root) {
        let shown = textio::display(&shown);
        let target = textio::display(&real);
        let message = format!("{shown} resolves outside the project ({target}); nothing written");
        return Err(Error::refusal("escapes-project", message).with("file", shown));
    }
    let missing =
        fs::symlink_metadata(&real).is_err_and(|error| error.kind() == io::ErrorKind::NotFound);
    let text = (!missing)
        .then(|| textio::read_strict(&shown))
        .transpose()?;
    Ok((real, text))
}

fn with_block(
    root: &Path,
    path: &str,
    real: PathBuf,
    old: Option<String>,
    block: &str,
) -> Result<Planned> {
    let new = instructions::with_block(old.as_deref().unwrap_or(""), block).map_err(|problem| {
        let shown = textio::display(&root.join(path));
        let (code, problem) = match problem {
            Problem::Damaged(lines) => {
                let lines: Vec<String> = lines.iter().map(usize::to_string).collect();
                let problem = format!(
                    "must have one decision-memory:start line and one decision-memory:end line \
                     after it, but has such lines at {}; repair or remove them",
                    lines.join(", ")
                );
                ("damaged-block", problem)
            }
            Problem::OpenFence => {
                let problem = "has a code fence that is never closed; close it".to_owned();
                ("open-fence", problem)
            }
        };
        let message = format!("{shown} {problem}; nothing written");
        Error::refusal(code, message).with("file", shown)
    })?;
    Ok(Planned {
        path: path.to_owned(),
        real,
        old,
        new,
        shared: false,
    })
}

fn output(root: &Path, files: &[Planned], notes: &[String]) -> Output {
    let root = textio::display(root);
    let mut text = format!("Decision memory is set up in {root}\n");
    for file in files {
        text.push_str(&format!("  {} {}\n", file.action(), file.path));
    }
    for note in notes {
        text.push_str(&format!("Note: {note}\n"));
    }
    let files: Vec<_> = files
        .iter()
        .map(|file| json!({"path": file.path, "action": file.action()}))
        .collect();
    let data = Map::from_iter([
        ("root".to_owned(), root.into()),
        ("files".to_owned(), files.into()),
        ("notes".to_owned(), notes.into()),
    ]);
    Output { data, text }
}
