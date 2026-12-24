//! The sections of the Markdown files named by `spec_sources`. They are found by `search` only.
//!
//! A section runs from a `##` to `####` heading to the next heading of any level. The text before the
//! first such heading is section `§0`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

use crate::config::Config;
use crate::error::Result;
use crate::lexical::is_alphanumeric;
use crate::textio::{self, is_blank};

const PREAMBLE_ID: &str = "§0";
const SLUG_MAX: usize = 32;

pub struct Section {
    /// `§` and the number or the slug of the heading, qualified when it is used more than once.
    pub id: String,
    /// The file as it is shown.
    pub path: String,
    /// Line of the heading, or of the first text of a `§0`.
    pub line: usize,
    pub title: String,
    /// The title without its number when the ID has it.
    name: String,
    pub text: String,
}

/// Every section of every spec file, in source order.
pub fn sections(config: &Config) -> Result<Vec<Section>> {
    let base = textio::resolve(&config.base);
    let mut found = Vec::new();
    let mut files_with: HashMap<String, HashSet<usize>> = HashMap::new();
    for (index, file) in files(config)?.into_iter().enumerate() {
        let name = file_name(&file.path);
        let shown = match file.real.strip_prefix(&base) {
            Ok(relative) => textio::display(relative),
            Err(_) => name.clone(),
        };
        let text = textio::read_strict(&file.path)?;
        for section in split(&text, &shown, &name) {
            let files = files_with.entry(section.id.clone()).or_default();
            files.insert(index);
            found.push((section, name.clone()));
        }
    }
    let mut used: HashMap<String, usize> = HashMap::new();
    let qualified = found.into_iter().map(|(mut section, file_name)| {
        if files_with[&section.id].len() > 1 {
            section.id = format!("{}@{file_name}", section.id);
        }
        let count = used.entry(section.id.clone()).or_default();
        *count += 1;
        if *count > 1 {
            section.id = format!("{}~{count}", section.id);
        }
        section
    });
    Ok(qualified.collect())
}

struct File {
    path: PathBuf,
    real: PathBuf,
}

/// The spec files in configured order, directories by file name. A file reached twice counts once.
fn files(config: &Config) -> Result<Vec<File>> {
    let mut files = Vec::new();
    let mut seen = HashSet::new();
    for source in &config.spec_sources {
        let paths = if source.is_dir() {
            let names = textio::markdown_names(source)?.into_iter();
            let paths = names.map(|name| source.join(name));
            paths.filter(|path| path.is_file()).collect()
        } else {
            vec![source.clone()]
        };
        for path in paths {
            let real = textio::resolve(&path);
            if seen.insert(real.clone()) {
                files.push(File { path, real });
            }
        }
    }
    Ok(files)
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

struct Heading<'a> {
    line: usize,
    start: usize,
    level: usize,
    title: &'a str,
}

impl Heading<'_> {
    fn starts_section(&self) -> bool {
        (2..=4).contains(&self.level)
    }
}

/// The sections of one file, with IDs that are not yet qualified.
fn split(text: &str, path: &str, file_name: &str) -> Vec<Section> {
    let headings = headings(text);
    let section = |id: String, line: usize, title: &str, name: &str, text: &str| Section {
        id,
        path: path.to_owned(),
        line,
        title: title.to_owned(),
        name: name.to_owned(),
        text: text.to_owned(),
    };
    let mut sections = Vec::new();

    let first = headings.iter().position(Heading::starts_section);
    let end = first.map_or(text.len(), |at| headings[at].start);
    let above = &headings[..first.unwrap_or(headings.len())];
    let mut h1 = above.iter().filter(|h| h.level == 1);
    let body = textio::lines(&text[..end]).zip(1..).find(|((_, line), n)| {
        !line.trim_matches(is_blank).is_empty() && !h1.clone().any(|h| h.line == *n)
    });
    if let Some((_, line)) = body {
        let title = h1.next().map_or(file_name, |h| h.title);
        let id = PREAMBLE_ID.to_owned();
        sections.push(section(id, line, title, title, &text[..end]));
    }

    let ends = headings.iter().skip(1).map(|h| h.start).chain([text.len()]);
    for (heading, end) in headings.iter().zip(ends) {
        if heading.starts_section() {
            let title = heading.title;
            let (id, name) = match split_number(title) {
                Some((number, "")) => (format!("§{number}"), title),
                Some((number, name)) => (format!("§{number}"), name),
                None => (format!("§{}", slug(title)), title),
            };
            let text = &text[heading.start..end];
            sections.push(section(id, heading.line, title, name, text));
        }
    }
    sections
}

/// All headings outside code fences.
fn headings(text: &str) -> Vec<Heading<'_>> {
    let mut in_fence = false;
    let mut headings = Vec::new();
    for ((start, content), line) in textio::lines(text).zip(1..) {
        if is_fence(content) {
            in_fence = !in_fence;
        } else if !in_fence && let Some((level, title)) = parse_heading(content) {
            headings.push(Heading {
                line,
                start,
                level,
                title,
            });
        }
    }
    headings
}

/// The line after an indentation of up to three spaces, which Markdown allows.
fn unindented(line: &str) -> &str {
    let spaces = line.bytes().take(3).take_while(|b| *b == b' ').count();
    &line[spaces..]
}

fn is_fence(line: &str) -> bool {
    let line = unindented(line);
    line.starts_with("```") || line.starts_with("~~~")
}

/// Level and text of a heading line; closing `#` marks do not belong to the text.
fn parse_heading(line: &str) -> Option<(usize, &str)> {
    let line = unindented(line);
    let marked = line.trim_start_matches('#');
    let level = line.len() - marked.len();
    let title = marked.trim_start_matches([' ', '\t']);
    let is_heading = (1..=6).contains(&level)
        && title.len() < marked.len()
        && title.starts_with(|c: char| !is_blank(c));
    if !is_heading {
        return None;
    }
    let open = title.trim_end_matches([' ', '\t']).trim_end_matches('#');
    let is_closed = open.ends_with([' ', '\t']);
    let title = if is_closed { open } else { title };
    Some((level, title.trim_matches(is_blank)))
}

/// `18.1 General rules` as (`18.1`, `General rules`); the number may end with a dot.
fn split_number(title: &str) -> Option<(&str, &str)> {
    let is_digit = |c: char| c.general_category() == GeneralCategory::DecimalNumber;
    let mut rest = title.trim_start_matches(is_digit);
    if rest.len() == title.len() {
        return None;
    }
    while let Some(part) = rest.strip_prefix('.').filter(|r| r.starts_with(is_digit)) {
        rest = part.trim_start_matches(is_digit);
    }
    let number = &title[..title.len() - rest.len()];
    let name = rest.strip_prefix('.').unwrap_or(rest);
    let ends_here = name.is_empty() || name.starts_with([' ', '\t']);
    ends_here.then(|| (number, name.trim_matches(is_blank)))
}

fn slug(title: &str) -> String {
    let title = title.to_lowercase();
    let words = title.split(|c| !is_alphanumeric(c));
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    let slug = words.join("-");
    if slug.is_empty() {
        return "section".to_owned();
    }
    match slug.char_indices().nth(SLUG_MAX) {
        None => slug,
        Some((limit, _)) => {
            let cut = &slug[..limit];
            cut.rsplit_once('-')
                .map_or(cut, |(kept, _)| kept)
                .to_owned()
        }
    }
}

/// `<heading> — <first sentence>`, or only the heading when no text follows.
pub fn summary(section: &Section) -> String {
    let sentence = first_sentence(&section.text);
    if sentence.is_empty() {
        return section.name.clone();
    }
    format!("{} — {sentence}", section.name)
}

/// The first paragraph below the heading, up to the end of its first sentence.
fn first_sentence(text: &str) -> String {
    let mut paragraph: Vec<&str> = Vec::new();
    let mut in_fence = false;
    for (_, line) in textio::lines(text) {
        let content = line.trim_matches(is_blank);
        let fence = is_fence(line);
        if fence {
            in_fence = !in_fence;
        }
        if fence || !in_fence && (content.is_empty() || parse_heading(line).is_some()) {
            if !paragraph.is_empty() {
                break;
            }
        } else if !in_fence {
            let is_first = paragraph.is_empty();
            paragraph.push(if is_first {
                without_markers(content)
            } else {
                content
            });
        }
    }
    let mut text = paragraph.join(" ");
    let end = text.char_indices().find(|(at, c)| {
        let next = text[at + c.len_utf8()..].chars().next();
        matches!(c, '.' | '!' | '?') && next.is_none_or(is_blank)
    });
    if let Some((at, _)) = end {
        text.truncate(at + 1);
    }
    text
}

/// `text` without the quote, bullet and number marks at its start.
fn without_markers(mut text: &str) -> &str {
    loop {
        let after_mark = match text.strip_prefix('>') {
            Some(rest) => Some(rest),
            None => {
                let digits = |c: char| c.general_category() == GeneralCategory::DecimalNumber;
                let after_digits = text.trim_start_matches(digits);
                let rest = if after_digits.len() < text.len() {
                    after_digits.strip_prefix(['.', ')'])
                } else {
                    text.strip_prefix(['-', '*', '+'])
                };
                rest.filter(|rest| rest.starts_with(is_blank))
            }
        };
        match after_mark {
            Some(rest) => text = rest.trim_start_matches(is_blank),
            None => return text,
        }
    }
}
