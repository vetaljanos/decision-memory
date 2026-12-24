//! Status lines, supersession links, derived status, cites and the evidence label.
//!
//! The own status is the first `Status:` value when it is exactly `draft`, `in-force` or
//! `superseded`, otherwise `unknown`. A link counts when the successor's own status is `in-force` or
//! `superseded`; any other successor is pending. `Superseded-by:` lines are for readers and not read.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::refs::{self, Number};
use crate::scan::Record;
use crate::textio;

/// How much of the old decision a new one replaces.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Full,
    Partial,
}

struct Links<'a> {
    id: &'a str,
    status_raw: Option<&'a str>,
    supersedes: Vec<Number>,
    partially_supersedes: Vec<Number>,
}

impl<'a> Links<'a> {
    /// Status and link lines count wherever they stand in the record, also inside code fences.
    fn parse(record: &'a Record, prefix: &str) -> Self {
        let mut links = Links {
            id: &record.id,
            status_raw: None,
            supersedes: Vec::new(),
            partially_supersedes: Vec::new(),
        };
        for (_, line) in textio::lines(&record.text) {
            if let Some(value) = textio::line_value(line, "Status") {
                links.status_raw.get_or_insert(value);
            } else if let Some(value) = textio::line_value(line, "Supersedes") {
                links.supersedes.extend(link_targets(value, prefix));
            } else if let Some(value) = textio::line_value(line, "Partially-supersedes") {
                let targets = link_targets(value, prefix);
                links.partially_supersedes.extend(targets);
            }
        }
        links
    }

    fn own_status(&self) -> &'static str {
        match self.status_raw {
            Some("draft") => "draft",
            Some("in-force") => "in-force",
            Some("superseded") => "superseded",
            _ => "unknown",
        }
    }
}

/// The IDs of a link line, separated by commas or blanks; none when the value is anything else.
pub fn link_targets(value: &str, prefix: &str) -> Vec<Number> {
    let mut numbers = Vec::new();
    for part in value.split(',') {
        let mut tokens = part.split([' ', '\t']).filter(|t| !t.is_empty()).peekable();
        if tokens.peek().is_none() {
            return Vec::new();
        }
        for token in tokens {
            match refs::id_number(token, prefix) {
                Some(number) => numbers.push(number),
                None => return Vec::new(),
            }
        }
    }
    numbers
}

pub struct Status {
    pub status: &'static str,
    pub own_status: &'static str,
    pub status_raw: Option<String>,
    pub successor_kind: Option<&'static str>,
    pub successors: Vec<String>,
    pub pending_successors: Vec<String>,
}

/// The status and link lines of every record of the project.
pub struct Graph<'a>(BTreeMap<&'a Number, Links<'a>>);

impl<'a> Graph<'a> {
    pub fn new(records: &'a [Record], prefix: &str) -> Self {
        let links = records.iter().map(|r| (&r.number, Links::parse(r, prefix)));
        Self(links.collect())
    }

    /// The status that the record `number` states itself.
    pub fn own_status(&self, number: &Number) -> &'static str {
        self.0[number].own_status()
    }

    /// Whether the record `new` names `old` in a link line of this kind.
    pub fn names(&self, new: &Number, kind: Kind, old: &Number) -> bool {
        let links = &self.0[new];
        match kind {
            Kind::Full => links.supersedes.contains(old),
            Kind::Partial => links.partially_supersedes.contains(old),
        }
    }

    /// The IDs on a shortest way from `start` to `goal`, each superseding the next in any kind.
    pub fn path(&self, start: &'a Number, goal: &Number) -> Option<Vec<&'a str>> {
        let mut ways = VecDeque::from([vec![start]]);
        let mut seen = BTreeSet::from([start]);
        while let Some(way) = ways.pop_front() {
            let last = way[way.len() - 1];
            if last == goal {
                return Some(way.iter().map(|n| self.0[*n].id).collect());
            }
            let links = &self.0[last];
            let targets = links.supersedes.iter().chain(&links.partially_supersedes);
            for target in targets.collect::<BTreeSet<_>>() {
                if let Some((&number, _)) = self.0.get_key_value(target)
                    && seen.insert(number)
                {
                    ways.push_back([way.as_slice(), &[number]].concat());
                }
            }
        }
        None
    }
}

/// The status of `record`, one of the records of `graph`.
pub fn derive(Graph(graph): &Graph, record: &Record) -> Status {
    let mut full = BTreeSet::new();
    let mut partial = BTreeSet::new();
    let mut pending = BTreeSet::new();
    for (&number, links) in graph {
        if *number == record.number {
            continue;
        }
        let counts = matches!(links.own_status(), "in-force" | "superseded");
        for (targets, successors) in [
            (&links.supersedes, &mut full),
            (&links.partially_supersedes, &mut partial),
        ] {
            if targets.contains(&record.number) {
                let successors = if counts { successors } else { &mut pending };
                successors.insert(number);
            }
        }
    }
    let own = &graph[&record.number];
    let (status, successor_kind, successors) = if !full.is_empty() {
        ("superseded", Some("full"), full)
    } else if !partial.is_empty() {
        ("partially superseded", Some("partial"), partial)
    } else {
        (own.own_status(), None, BTreeSet::new())
    };
    let ids = |numbers: BTreeSet<&Number>| -> Vec<String> {
        numbers.iter().map(|n| graph[n].id.to_owned()).collect()
    };
    Status {
        status,
        own_status: own.own_status(),
        status_raw: own.status_raw.map(str::to_owned),
        successor_kind,
        successors: ids(successors),
        pending_successors: ids(pending),
    }
}

/// The other decisions that the record's text names, by number; each spelling once.
pub fn cites(record: &Record, prefix: &str) -> Vec<(Number, String)> {
    let mut found: Vec<(Number, String)> = refs::ids_in(&record.text, prefix)
        .into_iter()
        .filter(|(_, number)| *number != record.number)
        .map(|(id, number)| (number, id.to_owned()))
        .collect();
    found.sort_by(|(a, a_id), (b, b_id)| (a, a_id.len(), a_id).cmp(&(b, b_id.len(), b_id)));
    found.dedup();
    found
}

/// The IDs of the records whose text names `record`, in record order.
pub fn cited_by<'a>(records: &'a [Record], record: &Record, prefix: &str) -> Vec<&'a str> {
    let names_it = |other: &&Record| {
        let cites = cites(other, prefix);
        cites.iter().any(|(number, _)| *number == record.number)
    };
    let citing = records.iter().filter(names_it);
    citing.map(|other| other.id.as_str()).collect()
}

/// Whether the record's only `Evidence:` line outside code fences says `unverified`.
pub fn is_unverified(record: &Record) -> bool {
    let mut values = textio::lines_outside_fences(&record.text)
        .filter_map(|(_, _, line)| textio::line_value(line, "Evidence"));
    let first = values
        .next()
        .map(|value| value.trim_matches(textio::is_blank));
    first == Some("unverified") && values.next().is_none()
}
