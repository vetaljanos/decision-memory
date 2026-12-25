//! The `search` command: records and spec sections that match a text best.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::commands::Output;
use crate::config::Config;
use crate::error::{Error, Result};
use crate::scan::{self, Record};
use crate::specs::{self, Section};
use crate::status::{self, Graph};
use crate::textio::is_blank;
use crate::{chunking, fields, lexical};

/// The text output when there is nothing to show.
pub const NO_MATCH: &str = "no matching decisions\n";
const MAX_RESULTS: usize = 5;
/// The share of the best linked record's score that a record gets on top of its own.
const LINK: f64 = 0.1;
/// What is left of the score of a superseded record, and of a partly superseded one.
const SUPERSEDED: f64 = 0.6;
const PARTIALLY_SUPERSEDED: f64 = 0.9;
/// Longest forms in the text output, in characters. JSON is never cut.
const ID_CAP: usize = 40;
const SUMMARY_CAP: usize = 400;
const SOURCE_CAP: usize = 300;

enum Entry<'a> {
    Record(&'a Record),
    Section(&'a Section),
}

/// The query made of the words on the command line.
pub fn query(words: &[String]) -> Result<String> {
    let query = words.join(" ");
    if query.chars().all(is_blank) {
        let message = "argument TEXT must not be blank".to_owned();
        return Err(Error::usage(message).with("argument", "text"));
    }
    Ok(query)
}

pub fn run(config: &Config, query: &str) -> Result<Output> {
    let prefix = &config.id_prefix;
    let records = scan::discover(config)?;
    let sections = specs::sections(config)?;
    let entries: Vec<Entry> = records
        .iter()
        .map(Entry::Record)
        .chain(sections.iter().map(Entry::Section))
        .collect();
    let graph = Graph::new(&records, prefix);
    let mut text = String::new();
    let mut candidates = Vec::new();
    for index in best(&entries, &graph, query, prefix) {
        let (lines, data) = match entries[index] {
            Entry::Record(record) => describe_record(record, &records, &graph, prefix),
            Entry::Section(section) => describe_section(section),
        };
        text.push_str(&lines);
        candidates.push(data);
    }
    if candidates.is_empty() {
        text.push_str(NO_MATCH);
    }
    let data = Map::from_iter([
        ("query".to_owned(), query.into()),
        ("candidates".to_owned(), candidates.into()),
    ]);
    Ok(Output { data, text })
}

/// The indexes of the best entries; equal scores keep the order of `entries`.
fn best(entries: &[Entry], graph: &Graph, query: &str, prefix: &str) -> Vec<usize> {
    let texts: Vec<lexical::Entry> = entries.iter().map(ranked_text).collect();
    let own = lexical::scores(&texts, query);
    let linked = best_linked(entries, &own, prefix);
    let mut found: Vec<(usize, f64)> = own
        .iter()
        .zip(linked)
        .enumerate()
        .filter(|(_, (own, _))| **own > 0.0)
        .map(|(index, (own, linked))| {
            let score = (own + LINK * linked) * status_factor(&entries[index], graph);
            (index, score)
        })
        .collect();
    found.sort_by(|(_, a), (_, b)| b.total_cmp(a));
    found.truncate(MAX_RESULTS);
    found.into_iter().map(|(index, _)| index).collect()
}

fn status_factor(entry: &Entry, graph: &Graph) -> f64 {
    let Entry::Record(record) = entry else {
        return 1.0;
    };
    match status::derive(graph, record).status {
        "superseded" => SUPERSEDED,
        "partially superseded" => PARTIALLY_SUPERSEDED,
        _ => 1.0,
    }
}

fn ranked_text<'a>(entry: &Entry<'a>) -> lexical::Entry<'a> {
    let (head, text) = match entry {
        Entry::Record(record) => {
            let title = fields::title(record);
            let summary = fields::summary(record).unwrap_or_default();
            (format!("{}\n{title}\n{summary}", record.id), &record.text)
        }
        Entry::Section(section) => (section.title.clone(), &section.text),
    };
    let chunks = chunking::chunks(text);
    lexical::Entry { head, chunks }
}

/// For each entry the highest score in `own` among the records that it cites or that cite it, else 0.
fn best_linked(entries: &[Entry], own: &[f64], prefix: &str) -> Vec<f64> {
    let mut linked = vec![0.0_f64; entries.len()];
    // A record that does not match neither gets nor gives a score, so its text need not be read.
    let matching: BTreeMap<_, _> = entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| match entry {
            Entry::Record(record) if own[index] > 0.0 => Some((&record.number, (index, *record))),
            _ => None,
        })
        .collect();
    for &(citing, record) in matching.values() {
        for (number, _) in status::cites(record, prefix) {
            if let Some(&(cited, _)) = matching.get(&number) {
                linked[citing] = linked[citing].max(own[cited]);
                linked[cited] = linked[cited].max(own[citing]);
            }
        }
    }
    linked
}

/// The line that stands for a record in text output, without a line end.
pub fn headline(record: &Record, status: &str) -> String {
    let summary = fields::summary(record).map(|s| clip_words(s, SUMMARY_CAP));
    format!(
        "{} [{status}] {}",
        clip(&record.id, ID_CAP),
        summary.unwrap_or_else(|| fields::title(record))
    )
}

fn describe_record(
    record: &Record,
    records: &[Record],
    graph: &Graph,
    prefix: &str,
) -> (String, Value) {
    let status = status::derive(graph, record);
    let title = fields::title(record);
    let summary = fields::summary(record);
    let commits = fields::commits(record);
    let cites = status::cites(record, prefix);
    let cites: Vec<&str> = cites.iter().map(|(_, id)| id.as_str()).collect();
    let cited_by = status::cited_by(records, record, prefix);
    let unverified = status::is_unverified(record);

    let mut links = Vec::new();
    if !commits.is_empty() {
        links.push(format!("commit: {}", ids(&commits)));
    }
    links.push(format!("cites: {}", ids(&cites)));
    links.push(format!("cited-by: {}", ids(&cited_by)));
    if !status.successors.is_empty() {
        links.push(format!("superseded-by: {}", ids(&status.successors)));
    }
    if !status.pending_successors.is_empty() {
        links.push(format!("pending: {}", ids(&status.pending_successors)));
    }
    let mut text = format!(
        "{}\n  {}\n",
        headline(record, status.status),
        links.join(" | ")
    );
    if unverified {
        text.push_str("  evidence: unverified\n");
    }

    let mut data = json!({
        "id": record.id,
        "kind": "decision",
        "title": title,
        "summary": summary,
        "status": status.status,
        "successors": status.successors,
        "pending_successors": status.pending_successors,
        "cites": cites,
        "cited_by": cited_by,
        "commits": commits,
        "path": record.path,
        "line": record.line,
    });
    if unverified {
        data["evidence"] = "unverified".into();
    }
    (text, data)
}

fn describe_section(section: &Section) -> (String, Value) {
    let summary = specs::summary(section);
    let text = format!(
        "{} [spec {}] {}\n",
        clip(&section.id, ID_CAP),
        clip(&format!("{}:{}", section.path, section.line), SOURCE_CAP),
        clip_words(&summary, SUMMARY_CAP)
    );
    let data = json!({
        "id": section.id,
        "kind": "spec",
        "title": section.title,
        "summary": summary,
        "path": section.path,
        "line": section.line,
    });
    (text, data)
}

fn ids(values: &[impl AsRef<str>]) -> String {
    if values.is_empty() {
        return "—".to_owned();
    }
    let clipped: Vec<String> = values.iter().map(|v| clip(v.as_ref(), ID_CAP)).collect();
    clipped.join(", ")
}

/// `text` in at most `cap` characters; an ellipsis marks a cut.
fn clip(text: &str, cap: usize) -> String {
    match kept(text, cap) {
        Some((kept, _)) => format!("{kept}…"),
        None => text.to_owned(),
    }
}

/// Like `clip`, but cuts between words when there is more than one.
fn clip_words(text: &str, cap: usize) -> String {
    let Some((mut kept, rest)) = kept(text, cap) else {
        return text.to_owned();
    };
    if !rest.starts_with(is_blank)
        && let Some(space) = kept.rfind(is_blank).filter(|at| *at > 0)
    {
        kept = &kept[..space];
    }
    format!("{}…", kept.trim_end_matches(is_blank))
}

/// `text` split so that the first part and an ellipsis have `cap` characters; none when it fits.
fn kept(text: &str, cap: usize) -> Option<(&str, &str)> {
    text.chars().nth(cap)?;
    let (at, _) = text.char_indices().nth(cap - 1)?;
    Some(text.split_at(at))
}
