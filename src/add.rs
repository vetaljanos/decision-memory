//! The `add` command: creates a single-file record with the next free ID.

use std::io::{self, Read};
use std::path::Path;

use serde_json::Map;
use time::{Date, OffsetDateTime};
use unicode_normalization::UnicodeNormalization;

use crate::commands::Output;
use crate::config::{Config, Layout};
use crate::error::{Error, Result};
use crate::language;
use crate::scan::{self, File};
use crate::status::Graph;
use crate::textio;
use crate::write::{self, Staged};

/// Longest slug in a file name, in characters.
const SLUG_CAP: usize = 60;

pub fn run(
    config: &Config,
    title: &str,
    summary: &str,
    status: &str,
    body: Option<&Path>,
) -> Result<Output> {
    if !config.layouts.contains(&Layout::SingleFile) {
        let name = Layout::SingleFile.name();
        let message = format!("add creates {name} records, and 'layouts' does not list '{name}'");
        return Err(Error::disabled("layout-disabled", message));
    }
    // Read before locking: standard input may take its time.
    let body = body.map(read_body).transpose()?;
    if let Some(language) = config.language {
        language::check(language, title, summary, body.as_deref())?;
    }

    let _lock = write::lock(&config.decision_dir)?;
    let mut files = scan::read_files(config, &scan::ALL_LAYOUTS)?;
    let id = scan::free_id(&files, config);
    let date = today();
    let mut text =
        format!("# {id}: {title}\n\nSummary: {summary}\nStatus: {status}\nDate: {date}\n");
    if let Some(body) = body {
        text.push_str(&format!("\n{}\n", body.trim_end_matches('\n')));
    }
    let path = format!("{id}-{}.md", slug(title));
    let real = textio::resolve(&config.decision_dir).join(&path);
    files.push(File {
        path: path.clone(),
        real: real.clone(),
        text: text.clone(),
    });
    check(&files, config, &path, &id, status)?;
    Staged::creation(&real, &text)?.commit()?;

    Ok(Output {
        text: format!("{id} {path}\n"),
        data: Map::from_iter([
            ("id".to_owned(), id.into()),
            ("path".to_owned(), path.into()),
        ]),
    })
}

/// The user's calendar day, or the UTC one when the local offset cannot be found. Prints as
/// `YYYY-MM-DD`.
fn today() -> Date {
    OffsetDateTime::now_local()
        .unwrap_or_else(|_| OffsetDateTime::now_utc())
        .date()
}

/// The text of `--body` with `\n` line ends.
fn read_body(path: &Path) -> Result<String> {
    let text = if path == Path::new("-") {
        let shown = "standard input";
        let mut data = Vec::new();
        let read = io::stdin().lock().read_to_end(&mut data);
        read.map_err(|error| textio::unreadable(shown, &error))?;
        textio::decode(data, shown)?
    } else {
        textio::read_strict(path)?
    };
    if text.chars().all(textio::is_blank) {
        let message = "argument --body must not be blank".to_owned();
        return Err(Error::usage(message).with("argument", "body"));
    }
    Ok(text.replace("\r\n", "\n"))
}

/// Refuses when the body makes an ID ambiguous or gives the new record another status.
fn check(files: &[File], config: &Config, path: &str, id: &str, status: &str) -> Result<()> {
    let records = scan::records(files, config)?;
    scan::check_added(files, path, config)?;
    let graph = Graph::new(&records, &config.id_prefix);
    let new = records.iter().find(|record| record.id == id);
    if new.is_some_and(|record| graph.own_status(&record.number) == status) {
        return Ok(());
    }
    let message = format!("{id} would not have the status {status}; nothing written");
    Err(Error::refusal("internal", message).with("id", id))
}

/// Lowercase letters and digits of any script; everything else becomes one `-`.
fn slug(title: &str) -> String {
    let mut slug = String::new();
    for c in title.to_lowercase().nfc() {
        if c.is_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let mut slug = slug.trim_end_matches('-');
    if let Some((cap, next)) = slug.char_indices().nth(SLUG_CAP) {
        let kept = &slug[..cap];
        slug = match kept.rfind('-') {
            Some(word_end) if next != '-' => &kept[..word_end],
            _ => kept,
        };
    }
    if slug.is_empty() { "decision" } else { slug }.to_owned()
}
