//! Byte-exact edits of the header lines of one record: which line changes and where a new one goes.
//!
//! Lines in code fences are never edited and never chosen as the place for a new line.

use std::ops::Range;

use crate::refs::Number;
use crate::scan::Record;
use crate::{status, textio};

/// One replaced or added line.
pub struct Change {
    /// The line after the change.
    pub text: String,
    /// The line before the change; none when it is new.
    pub old: Option<String>,
    /// Its number in the edited file, set by `apply`.
    pub line: usize,
    range: Range<usize>,
    inserted: String,
}

struct Line<'a> {
    /// Offsets in the file: the start, and the end with the line end.
    start: usize,
    end: usize,
    text: &'a str,
    in_fence: bool,
}

/// The place for a new line: below the line with this index, or else at the start of the record.
#[derive(Clone, Copy)]
pub struct Place<'a> {
    below: Option<usize>,
    bullet: &'a str,
}

pub struct Editor<'a> {
    file: &'a str,
    start: usize,
    prefix: &'a str,
    lines: Vec<Line<'a>>,
    pub changes: Vec<Change>,
}

impl<'a> Editor<'a> {
    /// `file` is the text of the file that holds `record`.
    pub fn new(file: &'a str, record: &'a Record, prefix: &'a str) -> Self {
        let mut open = textio::lines_outside_fences(&record.text).peekable();
        let mut lines: Vec<Line> = textio::lines(&record.text)
            .map(|(start, text)| Line {
                start: record.start + start,
                end: 0,
                text,
                in_fence: open.next_if(|(_, at, _)| *at == start).is_none(),
            })
            .collect();
        let mut end = record.start + record.text.len();
        for line in lines.iter_mut().rev() {
            line.end = end;
            end = line.start;
        }
        Self {
            file,
            start: record.start,
            prefix,
            lines,
            changes: Vec::new(),
        }
    }

    /// Makes `value` the value of the first status line, or adds such a line.
    pub fn set_status(&mut self, value: &str) {
        match self.first("Status") {
            Some(index) => self.replace_value(index, "Status", value),
            None => {
                let place = self.header_end();
                self.insert(place, &format!("Status: {value}"));
            }
        }
    }

    /// The place below the first `key` line that names `number`.
    pub fn link(&self, key: &str, number: &Number) -> Option<Place<'a>> {
        let index = self.position(|line| {
            let value = textio::line_value(line.text, key);
            value.is_some_and(|v| status::link_targets(v, self.prefix).contains(number))
        })?;
        Some(self.below(index))
    }

    /// Adds `id` to the `key` line, or adds such a line; returns the place below it.
    pub fn add_link(&mut self, key: &str, id: &str) -> Place<'a> {
        let new_value = |line: &Line| match textio::line_value(line.text, key)? {
            "" | "-" => Some(id.to_owned()),
            value if status::link_targets(value, self.prefix).is_empty() => None,
            value => Some(format!("{value}, {id}")),
        };
        let editable = self.position(|line| new_value(line).is_some());
        if let Some(index) = editable
            && let Some(value) = new_value(&self.lines[index])
        {
            self.replace_value(index, key, &value);
            return self.below(index);
        }
        let place = match self.last(key).or_else(|| self.first("Status")) {
            Some(index) => self.below(index),
            None => self.header_end(),
        };
        self.insert(place, &format!("{key}: {id}"));
        place
    }

    /// Whether a `key` line with this value stands in the run of `key` lines at `place`.
    pub fn has_line_at(&self, place: Place, key: &str, value: &str) -> bool {
        let from = place.below.map_or(0, |index| index + 1);
        self.lines[from..]
            .iter()
            .map_while(|line| textio::line_value(line.text, key))
            .any(|found| found == value)
    }

    /// Adds a line at `place`; a later one at the same place goes below it.
    pub fn insert(&mut self, place: Place, line: &str) {
        let text = format!("{}{line}", place.bullet);
        let (at, inserted) = match place.below.map(|index| &self.lines[index]) {
            None => {
                let end = self.lines.first().map_or("\n", |l| self.line_end(l));
                (self.start, format!("{text}{end}"))
            }
            Some(above) if self.file[..above.end].ends_with('\n') => {
                (above.end, format!("{text}{}", self.line_end(above)))
            }
            // The file has no final line end, and it gets none.
            Some(above) => (above.end, format!("{}{text}", self.line_end(above))),
        };
        self.changes.push(Change {
            text,
            old: None,
            line: 0,
            range: at..at,
            inserted,
        });
    }

    fn replace_value(&mut self, index: usize, key: &str, value: &str) {
        let line = &self.lines[index];
        let after_key = textio::after_key(line.text, key).unwrap_or("");
        let blanks = [' ', '\t'];
        let start = line.text.len() - after_key.trim_start_matches(blanks).len();
        let end = start + after_key.trim_matches(blanks).len();
        let space = if after_key.is_empty() { " " } else { "" };
        let inserted = format!("{space}{value}");
        let text = format!("{}{inserted}{}", &line.text[..start], &line.text[end..]);
        if text == line.text {
            return;
        }
        self.changes.push(Change {
            text,
            old: Some(line.text.to_owned()),
            line: 0,
            range: line.start + start..line.start + end,
            inserted,
        });
    }

    fn position(&self, matches: impl Fn(&Line) -> bool) -> Option<usize> {
        self.lines.iter().position(|l| !l.in_fence && matches(l))
    }

    fn first(&self, key: &str) -> Option<usize> {
        self.position(|line| textio::after_key(line.text, key).is_some())
    }

    fn last(&self, key: &str) -> Option<usize> {
        self.lines
            .iter()
            .rposition(|l| !l.in_fence && textio::after_key(l.text, key).is_some())
    }

    /// The place below a line and the indented lines that continue it.
    fn below(&self, index: usize) -> Place<'a> {
        let continues =
            |l: &&Line| !l.in_fence && l.text.starts_with([' ', '\t']) && !l.text.trim().is_empty();
        let more = self.lines[index + 1..].iter().take_while(continues).count();
        Place {
            below: Some(index + more),
            bullet: textio::split_bullet(self.lines[index].text).0,
        }
    }

    /// The place below the header lines that follow the heading, or else below the heading.
    fn header_end(&self) -> Place<'a> {
        let count = self.lines.len();
        let blank = |i: usize| self.lines[i].text.chars().all(textio::is_blank);
        let hash = |i: usize| !self.lines[i].in_fence && self.lines[i].text.starts_with('#');
        let header = |i: usize| !self.lines[i].in_fence && is_header(self.lines[i].text);
        let paragraph = |i: usize| i < count && !self.lines[i].in_fence && !blank(i) && !hash(i);
        let marks = |i: usize| self.lines[i].text.trim_matches(textio::is_blank) == "---";

        let mut next = (0..count).find(|i| !blank(*i)).unwrap_or(count);
        // Front matter: the heading is the first one after it.
        if next < count
            && marks(next)
            && let Some(close) = (next + 1..count).find(|i| marks(*i))
        {
            next = (close + 1..count).find(|i| hash(*i)).unwrap_or(close);
        }
        if next < count && hash(next) {
            next += 1;
        } else {
            while paragraph(next) && !header(next) {
                next += 1;
            }
        }
        let body = (next..count).find(|i| !blank(*i));
        let Some(first) = body.filter(|i| header(*i)) else {
            return Place {
                below: next.checked_sub(1),
                bullet: "",
            };
        };
        // A header line may be wrapped, so the header ends where its paragraph does.
        let mut last = first;
        let mut below = first;
        while paragraph(below + 1) {
            below += 1;
            if header(below) {
                last = below;
            }
        }
        Place {
            below: Some(below),
            bullet: textio::split_bullet(self.lines[last].text).0,
        }
    }

    /// The line end for a new line next to `line`.
    fn line_end(&self, line: &Line) -> &'static str {
        let raw = &self.file[line.start..line.end];
        // In a last line without a line end the line above decides; a lone `\r` is half of one.
        let example = if raw.ends_with(['\n', '\r']) {
            raw
        } else {
            &self.file[..line.start]
        };
        if example.ends_with("\r\n") {
            "\r\n"
        } else {
            "\n"
        }
    }
}

/// `Key: value` with a key of at most three words.
fn is_header(line: &str) -> bool {
    let Some((key, value)) = textio::split_bullet(line).1.split_once(':') else {
        return false;
    };
    let in_key = |c: char| c.is_alphanumeric() || c == ' ' || c == '-' || c == '_';
    key.starts_with(char::is_alphabetic)
        && key.chars().all(in_key)
        && key.split_whitespace().count() <= 3
        && (value.is_empty() || value.starts_with([' ', '\t']))
}

/// Whether a `key` line of `record` outside code fences names `number`.
pub fn has_link(record: &Record, key: &str, number: &Number, prefix: &str) -> bool {
    textio::lines_outside_fences(&record.text)
        .filter_map(|(_, _, line)| textio::line_value(line, key))
        .any(|value| status::link_targets(value, prefix).contains(number))
}

/// The text of `file` with all `changes`, whose line numbers are set on the way.
pub fn apply(file: &str, mut changes: Vec<&mut Change>) -> String {
    // A value added at the very end of the file shares its offset with the lines added below it.
    changes.sort_by_key(|change| (change.range.start, change.old.is_none()));
    let mut out = String::with_capacity(file.len() + 200);
    let mut done = 0;
    for change in changes {
        out.push_str(&file[done..change.range.start]);
        out.push_str(&change.inserted);
        done = change.range.end;
        let below = usize::from(change.inserted.ends_with('\n'));
        change.line = 1 + out.matches('\n').count() - below;
    }
    out.push_str(&file[done..]);
    out
}
