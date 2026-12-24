//! The `supersede` command: records in both decisions that one replaces the other.

use serde_json::{Map, json};

use crate::commands::{self, Output};
use crate::config::Config;
use crate::edit::{self, Change, Editor};
use crate::error::{Error, Result};
use crate::scan::{self, File, Record};
use crate::status::{Graph, Kind};
use crate::textio;
use crate::write::{self, Staged};

const REASON: &str = "Supersession reason";

/// The names of one kind of link.
struct Names {
    kind: &'static str,
    verb: &'static str,
    /// The line in the new decision.
    forward: &'static str,
    /// The line in the old decision.
    back: &'static str,
}

fn names(kind: Kind) -> Names {
    match kind {
        Kind::Full => Names {
            kind: "full",
            verb: "supersedes",
            forward: "Supersedes",
            back: "Superseded-by",
        },
        Kind::Partial => Names {
            kind: "partial",
            verb: "partially supersedes",
            forward: "Partially-supersedes",
            back: "Partially-superseded-by",
        },
    }
}

pub fn run(
    config: &Config,
    new_id: &str,
    old_id: &str,
    kind: Kind,
    reason: Option<&str>,
) -> Result<Output> {
    let prefix = &config.id_prefix;
    commands::check_id(new_id, prefix, "new")?;
    commands::check_id(old_id, prefix, "old")?;
    if new_id == old_id {
        let message = format!("{new_id} cannot supersede itself");
        return Err(Error::refusal("self-reference", message).with("id", new_id));
    }
    let _lock = write::lock(&config.decision_dir)?;
    let mut files = scan::read_files(config, &config.layouts)?;
    let records = scan::records(&files, config)?;
    let (new, old) = find(&records, new_id, old_id)?;
    let graph = Graph::new(&records, prefix);
    check(&graph, new, old, kind, prefix)?;

    let (new_changes, old_changes) = changes(&files, &graph, new, old, kind, reason, prefix)?;
    let mut changes: Vec<(&Record, Change)> = Vec::new();
    changes.extend(new_changes.into_iter().map(|c| (new, c)));
    changes.extend(old_changes.into_iter().map(|c| (old, c)));

    let mut paths = vec![&new.path];
    if old.path != new.path {
        paths.push(&old.path);
    }
    let mut edited = Vec::new();
    for path in paths {
        let of_file: Vec<&mut Change> = changes
            .iter_mut()
            .filter(|(record, _)| record.path == *path)
            .map(|(_, change)| change)
            .collect();
        if of_file.is_empty() {
            continue;
        }
        let file = file_mut(&mut files, path)?;
        let text = edit::apply(&file.text, of_file);
        let before = std::mem::replace(&mut file.text, text);
        edited.push((path, before));
    }
    let status_before = graph.own_status(&old.number);
    check_edited(&files, config, new, old, kind, status_before)?;

    // Everything that can fail early does so before the first file is replaced.
    let mut staged = Vec::new();
    for (path, before) in &edited {
        let file = file_mut(&mut files, path)?;
        staged.push(Staged::replacement(&file.real, before, &file.text)?);
    }
    for (index, staged) in staged.into_iter().enumerate() {
        staged.commit().map_err(|mut error| {
            if index > 0 {
                error.message.push_str(&format!(
                    "; {new_id} is already written, repeat the command to complete the link"
                ));
            }
            error
        })?;
    }
    Ok(output(new_id, old_id, &names(kind), &changes))
}

fn find<'a>(records: &'a [Record], new_id: &str, old_id: &str) -> Result<(&'a Record, &'a Record)> {
    let by_id = |id: &str| records.iter().find(|r| r.id == id);
    let (new, old) = (by_id(new_id), by_id(old_id));
    if let (Some(new), Some(old)) = (new, old) {
        return Ok((new, old));
    }
    let mut missing = Vec::new();
    if new.is_none() {
        missing.push(new_id);
    }
    if old.is_none() {
        missing.push(old_id);
    }
    let message = format!("decision not found: {}", missing.join(", "));
    Err(Error::refusal("not-found", message).with("id", missing[0]))
}

/// The refusals that depend on what the two records say already.
fn check(graph: &Graph, new: &Record, old: &Record, kind: Kind, prefix: &str) -> Result<()> {
    let (new_id, old_id) = (&new.id, &old.id);
    let status = graph.own_status(&new.number);
    if !matches!(status, "in-force" | "superseded") {
        let message = format!(
            "the status of {new_id} is {status}, so its link would not count; \
             it must be in-force or superseded"
        );
        return Err(Error::refusal("not-in-force", message).with("id", new_id.as_str()));
    }
    let other = match kind {
        Kind::Full => Kind::Partial,
        Kind::Partial => Kind::Full,
    };
    let recorded = |message: String| {
        Err(Error::refusal("already-recorded", message).with("id", new_id.as_str()))
    };
    let complete =
        graph.names(&new.number, kind, &old.number) && old_side(graph, new, old, kind, prefix);
    if complete || graph.names(&new.number, other, &old.number) {
        return recorded(format!(
            "{new_id} already names {old_id} in a supersession line"
        ));
    }
    let other_back = names(other).back;
    if edit::has_link(old, other_back, &new.number, prefix) {
        return recorded(format!(
            "{old_id} already names {new_id} in a {other_back} line"
        ));
    }
    if let Some(path) = graph.path(&old.number, &new.number) {
        let path = [vec![new_id.as_str()], path].concat();
        let message = format!("supersession cycle: {}", path.join(" -> "));
        return Err(Error::refusal("cycle", message).with("path", path));
    }
    Ok(())
}

/// Whether the old record already says all it has to.
fn old_side(graph: &Graph, new: &Record, old: &Record, kind: Kind, prefix: &str) -> bool {
    edit::has_link(old, names(kind).back, &new.number, prefix)
        && (kind == Kind::Partial || graph.own_status(&old.number) == "superseded")
}

/// The missing parts of the link, in the new and in the old record.
fn changes(
    files: &[File],
    graph: &Graph,
    new: &Record,
    old: &Record,
    kind: Kind,
    reason: Option<&str>,
    prefix: &str,
) -> Result<(Vec<Change>, Vec<Change>)> {
    let names = names(kind);
    let (new_file, old_file) = (file(files, &new.path)?, file(files, &old.path)?);
    if new.path != old.path && new_file.real == old_file.real {
        let message = format!("{} and {} are the same file", new.path, old.path);
        return Err(internal(message));
    }

    let mut editor = Editor::new(&new_file.text, new, prefix);
    let linked = graph.names(&new.number, kind, &old.number);
    let link = if linked {
        editor.link(names.forward, &old.number)
    } else {
        Some(editor.add_link(names.forward, &old.id))
    };
    if let Some(reason) = reason {
        let Some(link) = link else {
            let message = format!(
                "{} names {} only in a code fence, where no reason can be added",
                new.id, old.id
            );
            return Err(internal(message));
        };
        // A repeated command finds the reason that the interrupted one has written.
        if !(linked && editor.has_line_at(link, REASON, reason)) {
            editor.insert(link, &format!("{REASON}: {reason}"));
        }
    }
    let new_changes = editor.changes;

    let mut editor = Editor::new(&old_file.text, old, prefix);
    if kind == Kind::Full && graph.own_status(&old.number) != "superseded" {
        editor.set_status("superseded");
    }
    if !edit::has_link(old, names.back, &new.number, prefix) {
        editor.add_link(names.back, &new.id);
    }
    Ok((new_changes, editor.changes))
}

/// Reads the edited texts again and refuses unless both records tell the same.
fn check_edited(
    files: &[File],
    config: &Config,
    new: &Record,
    old: &Record,
    kind: Kind,
    status_before: &str,
) -> Result<()> {
    let prefix = &config.id_prefix;
    let records = scan::records(files, config)?;
    let (new, old) = find(&records, &new.id, &old.id)?;
    let graph = Graph::new(&records, prefix);
    let counts = matches!(graph.own_status(&new.number), "in-force" | "superseded");
    let status = match kind {
        Kind::Full => "superseded",
        Kind::Partial => status_before,
    };
    if counts
        && graph.names(&new.number, kind, &old.number)
        && edit::has_link(old, names(kind).back, &new.number, prefix)
        && graph.own_status(&old.number) == status
    {
        return Ok(());
    }
    Err(internal(format!(
        "{} and {} would not agree after the edit; \
         a status line in a code fence counts but is not edited",
        new.id, old.id
    )))
}

fn internal(message: String) -> Error {
    Error::refusal("internal", format!("{message}; nothing written"))
}

fn file<'a>(files: &'a [File], path: &str) -> Result<&'a File> {
    let found = files.iter().find(|file| file.path == path);
    found.ok_or_else(|| internal(format!("{path} was not read")))
}

fn file_mut<'a>(files: &'a mut [File], path: &str) -> Result<&'a mut File> {
    let found = files.iter_mut().find(|file| file.path == path);
    found.ok_or_else(|| internal(format!("{path} was not read")))
}

fn output(new_id: &str, old_id: &str, names: &Names, changes: &[(&Record, Change)]) -> Output {
    let mut text = format!("{new_id} {} {old_id}\n", names.verb);
    let mut listed = Vec::new();
    for (Record { path, .. }, change) in changes {
        text.push_str(&format!("  {path}:{}: {}", change.line, change.text));
        let mut data = json!({"path": path, "line": change.line, "text": change.text});
        if let Some(old) = &change.old {
            data["old"] = old.as_str().into();
            if let Some(value) = textio::line_value(old, "Status") {
                text.push_str(&format!(" (was: {value})"));
            }
        }
        text.push('\n');
        listed.push(data);
    }
    let data = Map::from_iter([
        ("new".to_owned(), new_id.into()),
        ("old".to_owned(), old_id.into()),
        ("kind".to_owned(), names.kind.into()),
        ("changes".to_owned(), listed.into()),
    ]);
    Output { data, text }
}
