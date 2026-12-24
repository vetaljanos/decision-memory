//! Record discovery, identity, order and the next free ID.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde_json::json;

use crate::config::{Config, Layout};
use crate::error::{Error, Result};
use crate::refs::{self, Number};
use crate::textio;

pub const ALL_LAYOUTS: [Layout; 2] = [Layout::SingleFile, Layout::MultiDecision];

/// A Markdown file of the decision directory, as read.
pub struct File {
    /// File name inside the decision directory.
    pub path: String,
    /// Where the file really is, with symlinks followed.
    pub real: PathBuf,
    pub text: String,
}

pub struct Record {
    pub id: String,
    pub number: Number,
    pub layout: Layout,
    /// File name inside the decision directory.
    pub path: String,
    /// Line of the record's heading; 1 for a single-file record.
    pub line: usize,
    /// Byte offset of `text` in the file.
    pub start: usize,
    pub text: String,
}

/// An ID used by a heading inside another decision's single-file record: taken, but not a record.
struct Reserved {
    id: String,
    number: Number,
    path: String,
    line: usize,
}

/// The records in the configured layouts, ordered by number. An ID used twice is refused.
pub fn discover(config: &Config) -> Result<Vec<Record>> {
    records(&read_files(config, &config.layouts)?, config)
}

/// Like `discover`, for files already in memory.
pub fn records(files: &[File], config: &Config) -> Result<Vec<Record>> {
    let (records, reserved) = parse(files, &config.layouts, &config.id_prefix);
    check_duplicates(&records, &reserved)?;
    Ok(records)
}

/// Refuses an ID of the file `path` that is in use elsewhere in either layout, as `next_id` counts.
pub fn check_added(files: &[File], path: &str, config: &Config) -> Result<()> {
    let (mut records, mut reserved) = parse(files, &ALL_LAYOUTS, &config.id_prefix);
    let own_records = records.iter().filter(|r| r.path == path);
    let own_reserved = reserved.iter().filter(|r| r.path == path);
    let numbers: BTreeSet<Number> = own_records
        .map(|r| r.number.clone())
        .chain(own_reserved.map(|r| r.number.clone()))
        .collect();
    records.retain(|r| numbers.contains(&r.number));
    reserved.retain(|r| numbers.contains(&r.number));
    check_duplicates(&records, &reserved)
}

/// One past the highest number in use in either layout, whatever the configuration says.
pub fn next_id(config: &Config) -> Result<String> {
    Ok(free_id(&read_files(config, &ALL_LAYOUTS)?, config))
}

/// Like `next_id`, for the files read with `ALL_LAYOUTS`.
pub fn free_id(files: &[File], config: &Config) -> String {
    let (records, reserved) = parse(files, &ALL_LAYOUTS, &config.id_prefix);
    let highest = records
        .into_iter()
        .map(|r| r.number)
        .chain(reserved.into_iter().map(|r| r.number))
        .max()
        .unwrap_or(Number::zero());
    highest.next().to_id(&config.id_prefix)
}

/// The files that can hold records in `layouts`.
pub fn read_files(config: &Config, layouts: &[Layout]) -> Result<Vec<File>> {
    let mut files = Vec::new();
    for name in textio::markdown_names(&config.decision_dir)? {
        // Containment is checked before anything is read, also for files that hold no records.
        let real = textio::resolve_inside(&config.decision_dir, &name)?;
        if !real.is_file() {
            continue;
        }
        let path = name.to_string_lossy().into_owned();
        if single_file_id(&path, &config.id_prefix).is_none()
            && !layouts.contains(&Layout::MultiDecision)
        {
            continue;
        }
        let text = textio::read_strict(&config.decision_dir.join(&name))?;
        files.push(File { path, real, text });
    }
    Ok(files)
}

fn parse(files: &[File], layouts: &[Layout], prefix: &str) -> (Vec<Record>, Vec<Reserved>) {
    let mut records = Vec::new();
    let mut reserved = Vec::new();
    for File { path, text, .. } in files {
        let own = single_file_id(path, prefix);
        if own.is_none() && !layouts.contains(&Layout::MultiDecision) {
            continue;
        }
        let headings = headings(text, prefix);
        let Some((own_id, own_number)) = own else {
            let ends = headings.iter().skip(1).map(|h| h.start);
            let ends: Vec<usize> = ends.chain([text.len()]).collect();
            for (heading, end) in headings.into_iter().zip(ends) {
                records.push(Record {
                    id: heading.id,
                    number: heading.number,
                    layout: Layout::MultiDecision,
                    path: path.clone(),
                    line: heading.line,
                    start: heading.start,
                    text: text[heading.start..end].to_owned(),
                });
            }
            continue;
        };
        for heading in headings.into_iter().filter(|h| h.number != own_number) {
            reserved.push(Reserved {
                id: heading.id,
                number: heading.number,
                path: path.clone(),
                line: heading.line,
            });
        }
        if layouts.contains(&Layout::SingleFile) {
            records.push(Record {
                id: own_id,
                number: own_number,
                layout: Layout::SingleFile,
                path: path.clone(),
                line: 1,
                start: 0,
                text: text.clone(),
            });
        }
    }
    records.sort_by(|a, b| (&a.number, a.id.len(), &a.path).cmp(&(&b.number, b.id.len(), &b.path)));
    (records, reserved)
}

/// The ID in a file name of the form `<ID>-<slug>.md`.
fn single_file_id(name: &str, prefix: &str) -> Option<(String, Number)> {
    let (id, number, rest) = refs::leading_id(name, prefix)?;
    let slug = rest.strip_prefix('-')?.strip_suffix(".md")?;
    (!slug.is_empty() && !slug.contains('\n')).then(|| (id.to_owned(), number))
}

struct Heading {
    id: String,
    number: Number,
    line: usize,
    start: usize,
}

/// `## <ID>` headings outside code fences.
fn headings(text: &str, prefix: &str) -> Vec<Heading> {
    textio::lines_outside_fences(text)
        .filter_map(|(line, start, content)| {
            let (id, number, rest) = refs::leading_id(content.strip_prefix("## ")?, prefix)?;
            let ends_here = !rest.bytes().next().is_some_and(refs::is_word_byte);
            ends_here.then(|| Heading {
                id: id.to_owned(),
                number,
                line,
                start,
            })
        })
        .collect()
}

fn check_duplicates(records: &[Record], reserved: &[Reserved]) -> Result<()> {
    let mut uses: BTreeMap<&Number, Vec<(&str, &str, usize)>> = BTreeMap::new();
    let records = records.iter().map(|r| (&r.number, &r.id, &r.path, r.line));
    let reserved = reserved.iter().map(|r| (&r.number, &r.id, &r.path, r.line));
    for (number, id, path, line) in records.chain(reserved) {
        uses.entry(number).or_default().push((id, path, line));
    }
    let Some(places) = uses.into_values().find(|places| places.len() > 1) else {
        return Ok(());
    };
    let id = places[0].0;
    let listed: Vec<String> = places
        .iter()
        .map(|(id, path, line)| format!("{id} at {path}:{line}"))
        .collect();
    let sources: Vec<_> = places
        .iter()
        .map(|(_, path, line)| json!({"path": path, "line": line}))
        .collect();
    let message = format!("duplicate decision ID {id}: {}", listed.join(", "));
    Err(Error::refusal("duplicate-id", message)
        .with("id", id)
        .with("sources", sources))
}
