//! The language of the records, told by script: the check of a new record and the share of Cyrillic.

use crate::error::{Error, Result};
use crate::instructions::{run, without_containers};

/// Longest excerpt in a refusal, in characters.
const EXCERPT_CAP: usize = 60;
/// How much of a word may come before its first offending letter in an excerpt, in characters.
const LEAD_CAP: usize = 20;
/// With fewer letters than this no language is proposed.
const MIN_LETTERS: usize = 200;
/// Start and end of a quote, and what it cannot go on over: a blank line or any line end.
const QUOTES: [(char, char, &str); 3] = [('«', '»', "\n\n"), ('"', '"', "\n"), ('“', '”', "\n\n")];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Language {
    English,
    Russian,
}

impl Language {
    /// The language that the config or the command line calls `key`.
    pub fn from_key(key: &str) -> Option<Self> {
        [Self::English, Self::Russian]
            .into_iter()
            .find(|language| language.key() == key)
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Russian => "ru",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Russian => "Russian",
        }
    }

    /// The line of the config that sets this language.
    pub fn config_line(self) -> String {
        format!("language = \"{}\"", self.key())
    }

    /// The byte offset of the first letter in `text` that shows another language. `text` is without
    /// code. English terms are normal in Russian, so there only a text without any Cyrillic counts.
    fn offence(self, text: &str) -> Option<usize> {
        match self {
            Self::English => text.find(is_cyrillic),
            Self::Russian if text.contains(is_cyrillic) => None,
            Self::Russian => text.find(char::is_alphabetic),
        }
    }
}

/// Refuses a new record that is not in `language`.
pub fn check(language: Language, title: &str, summary: &str, body: Option<&str>) -> Result<()> {
    // A Russian title may consist of English terms only.
    if language == Language::English
        && let Some(at) = language.offence(&without_spans(title))
    {
        return Err(refusal(language, "title", title, at));
    }
    if let Some(at) = language.offence(&without_spans(summary)) {
        return Err(refusal(language, "summary", summary, at));
    }
    if let Some(body) = body
        && let Some(at) = language.offence(&without_code(body))
    {
        return Err(refusal(language, "body", body, at));
    }
    Ok(())
}

/// The refusal of `part`, whose `text` has the first offending letter at the byte offset `at`.
fn refusal(language: Language, part: &str, text: &str, at: usize) -> Error {
    let line = (part == "body").then(|| text[..at].matches('\n').count() + 1);
    let place = match line {
        Some(line) => format!("line {line} of the body"),
        None => format!("the {part}"),
    };
    let problem = match language {
        Language::English => "has Cyrillic letters",
        Language::Russian if line.is_some() => "is not in Russian, nor is the rest",
        Language::Russian => "is not in Russian",
    };
    let message = format!(
        "{place} {problem}: \"{}\"; the decisions of this project are in {}: translate the text \
         (names and interface texts can stay as they are in `backticks`); nothing written",
        excerpt(text, at),
        language.name()
    );
    let error = Error::refusal("language", message).with("part", part);
    match line {
        Some(line) => error.with("line", line),
        None => error,
    }
}

/// The line of `text` from the word at the byte offset `at` on, clipped.
fn excerpt(text: &str, at: usize) -> String {
    let word = text[..at]
        .char_indices()
        .rev()
        .take(LEAD_CAP)
        .take_while(|(_, c)| !c.is_whitespace())
        .last()
        .map_or(at, |(start, _)| start);
    let line = text[word..].lines().next().unwrap_or("").trim_end();
    match line.char_indices().nth(EXCERPT_CAP) {
        Some((cap, _)) => format!("{}…", &line[..cap]),
        None => line.to_owned(),
    }
}

/// How many letters of the records are Cyrillic.
pub struct Share {
    cyrillic: usize,
    /// Cyrillic and Latin ones.
    letters: usize,
}

impl Share {
    /// Counts the letters of `records` outside code and quotes.
    pub fn of<'a>(records: impl Iterator<Item = &'a str>) -> Self {
        let mut share = Self {
            cyrillic: 0,
            letters: 0,
        };
        for record in records {
            for c in without_quotes(&without_code(record)).chars() {
                let cyrillic = is_cyrillic(c);
                share.cyrillic += usize::from(cyrillic);
                share.letters += usize::from(cyrillic || is_latin(c));
            }
        }
        share
    }

    /// The language to propose; none when there is little text or the languages are mixed.
    pub fn proposal(&self) -> Option<Language> {
        if self.letters < MIN_LETTERS {
            None
        } else if self.cyrillic * 100 < self.letters * 5 {
            Some(Language::English)
        } else if self.cyrillic * 2 >= self.letters {
            Some(Language::Russian)
        } else {
            None
        }
    }

    /// As `4.9%`: rounded down, so that it never reaches a limit that the share itself does not.
    pub fn percent(&self) -> String {
        let tenths = self.cyrillic * 1000 / self.letters.max(1);
        format!("{}.{}%", tenths / 10, tenths % 10)
    }
}

fn is_cyrillic(c: char) -> bool {
    c.is_alphabetic()
        && matches!(c, '\u{400}'..='\u{52f}' | '\u{1c80}'..='\u{1c8f}' | '\u{1d2b}' | '\u{1d78}'
            | '\u{2de0}'..='\u{2dff}' | '\u{a640}'..='\u{a69f}' | '\u{1e030}'..='\u{1e08f}')
}

fn is_latin(c: char) -> bool {
    c.is_ascii_alphabetic()
        || c.is_alphabetic()
            && matches!(c, 'ª' | 'º' | 'À'..='\u{24f}' | '\u{1e00}'..='\u{1eff}'
                | '\u{2c60}'..='\u{2c7f}' | '\u{a720}'..='\u{a7ff}' | '\u{fb00}'..='\u{fb06}')
}

/// `text` with blanks for everything but its line ends, so that offsets and lines stay the same.
fn blank(text: &str) -> String {
    let blanks = |c: char| match c {
        '\n' => "\n".to_owned(),
        _ => " ".repeat(c.len_utf8()),
    };
    text.chars().map(blanks).collect()
}

/// `text` with blanks for its closed code fences and its code spans. This is simpler than Markdown: in
/// doubt a line is text, so that it is checked.
fn without_code(text: &str) -> String {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut rest = &lines[..];
    let mut out = String::with_capacity(text.len());
    while let Some((line, after)) = rest.split_first() {
        if let Some(len) = fence_len(line, after) {
            out.extend(rest[..len].iter().map(|line| blank(line)));
            rest = &rest[len..];
        } else {
            out.push_str(&without_spans(line));
            rest = after;
        }
    }
    out
}

/// How many lines the code fence has that `line` opens and one of the lines `after` it closes. Both
/// marks stand in the same column, so that a fence left open in a list does not end at a later one.
fn fence_len(line: &str, after: &[&str]) -> Option<usize> {
    let fence = |line: &str| {
        let (content, _) = without_containers(line);
        let (mark, len, rest) = run(content);
        (line.len() - content.len(), mark, len, rest.to_owned())
    };
    let (column, mark, len, info) = fence(line);
    if len < 3 || !(mark == '~' || mark == '`' && !info.contains('`')) {
        return None;
    }
    let end = after.iter().position(|line| {
        let (end_column, end_mark, end_len, rest) = fence(line);
        (end_column, end_mark) == (column, mark) && end_len >= len && rest.trim().is_empty()
    })?;
    Some(end + 2)
}

/// `line` with blanks for its code spans.
fn without_spans(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find('`') {
        let escaped = rest[..at].ends_with('\\');
        out.push_str(&rest[..at]);
        let found = &rest[at..];
        let (_, len, after) = run(found);
        let end = if escaped { None } else { span_end(after, len) };
        let kept = if escaped { 1 } else { len };
        rest = match end {
            Some(end) => {
                out.push_str(&blank(&found[..len + end]));
                &after[end..]
            }
            None => {
                out.push_str(&found[..kept]);
                &found[kept..]
            }
        };
    }
    out + rest
}

/// The end of the code span that `len` backticks have opened before `text`.
fn span_end(text: &str, len: usize) -> Option<usize> {
    let mut at = 0;
    while let Some(next) = text[at..].find('`') {
        let (_, found, rest) = run(&text[at + next..]);
        at = text.len() - rest.len();
        if found == len {
            return Some(at);
        }
    }
    None
}

/// `text` without quoted lines and closed quotes.
fn without_quotes(text: &str) -> String {
    let lines = text.lines().map(str::trim);
    let lines = lines.map(|line| if line.starts_with('>') { "" } else { line });
    let text = lines.collect::<Vec<&str>>().join("\n");
    let mut out = String::new();
    let mut rest = &text[..];
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        let quote = QUOTES.iter().find(|(start, ..)| *start == c);
        let closed = quote.and_then(|(_, end, limit)| {
            let (_, unquoted) = after.split_once(*end)?;
            let quoted = &after[..after.len() - unquoted.len()];
            (!quoted.contains(limit)).then_some(unquoted)
        });
        if closed.is_none() {
            out.push(c);
        }
        rest = closed.unwrap_or(after);
    }
    out
}
