//! The block of agent instructions that `init` keeps in an instruction file, and `@` imports.
//!
//! These files are free Markdown written for other programs, so code fences are found as CommonMark
//! has them: nested, indented, in lists and in quotes. The simpler rule in `textio` belongs to the
//! record format.

use std::ops::Range;

use crate::config::{Config, Layout};
use crate::textio;

const START: &str = "<!-- decision-memory:start -->";
const END: &str = "<!-- decision-memory:end -->";
const COMMENT_START: &str = "<!--";
const COMMENT_END: &str = "-->";

/// Why a file cannot take the block.
pub enum Problem {
    /// The marker lines are not one start followed by one end; holds the lines they are on.
    Damaged(Vec<usize>),
    /// A code fence is never closed, so that a block at the end would be a part of it.
    OpenFence,
}

/// The block for a project, with `\n` line ends and without a final one. `dir` is shown as it is.
pub fn block(config: &Config, dir: &str) -> String {
    let prefix = &config.id_prefix;
    let (words, language) = match config.language {
        None => ("the user's own words", String::new()),
        Some(language) => (
            "the user's words",
            format!(
                " Write the record in {}, the user's words too: translate them faithfully. Do not \
                 quote a bare consent such as \"yes\"; say what the user agreed to.",
                language.name()
            ),
        ),
    };
    let record = if config.layouts.contains(&Layout::SingleFile) {
        format!(
            "record it: `decision-memory add \"<title>\" --summary \"<the rule in one line>\" \
             --body -`, with {words}, the rule and its reason on standard input."
        )
    } else {
        // `add` is refused in such a project.
        format!(
            "record it in a Markdown file in `{dir}`: a section `## <ID>: <title>` with the lines \
             `Summary: <the rule in one line>` and `Status: in-force`, then {words}, \
             the rule and its reason. `decision-memory next-id` prints the ID to use."
        )
    };
    format!(
        "{START}
<!-- `decision-memory init` rewrites this block. Write your own text outside it. -->
## Decision memory

This project keeps its decisions as Markdown records in `{dir}` and finds them with the \
`decision-memory` command.

- Before you start a task, and when a request or a plan may contradict an earlier decision, run \
`decision-memory search <key terms>`. Read a relevant record in full with \
`decision-memory show {prefix}-NNN`. Follow records that are `in-force`; a `superseded` one names \
its successor, and a `partially superseded` one still holds where its successor does not replace it.
- When the user makes a decision that should last, {record}{language} Record only what \
the user decided, not your own assumptions.
- When a new decision replaces an old one, add the new one first, then run \
`decision-memory supersede <new ID> <old ID>` (`--partial` if a part of the old one stays valid). \
Do not edit IDs, `Status:` lines or links by hand.
- If the command is not installed, search the records with your normal tools and tell the user.
{END}"
    )
}

/// `text` with `block` in place of the old one, or else after one blank line at the end.
pub fn with_block(text: &str, block: &str) -> Result<String, Problem> {
    let (lines, open_fence) = lines_without_code(text);
    let old = find_block(&lines).map_err(Problem::Damaged)?;
    let own = old.clone().unwrap_or(text.len()..text.len());
    let line_end = line_end(text, &own);
    let block = block.replace('\n', line_end);
    if old.is_some() {
        return Ok([&text[..own.start], &block, &text[own.end..]].concat());
    }
    if open_fence {
        return Err(Problem::OpenFence);
    }
    let mut new = text.to_owned();
    if !new.is_empty() && !new.ends_with('\n') {
        new.push_str(line_end);
    }
    let last = textio::lines(&new).last();
    if last.is_some_and(|(_, line)| !line.trim().is_empty()) {
        new.push_str(line_end);
    }
    new.push_str(&block);
    new.push_str(line_end);
    Ok(new)
}

/// Whether `text` imports a file under one of `names` (`@AGENTS.md`) outside code and comments. In
/// doubt it does not: instructions given twice do no harm, missing ones do.
pub fn imports(text: &str, names: &[&str]) -> bool {
    let (lines, _) = lines_without_code(text);
    let lines: Vec<String> = lines
        .iter()
        .map(|(_, line)| match without_containers(line) {
            // The line may be code. What else is in it still counts, such as the start of a comment.
            (_, true) => line.trim_end().replace('@', "`"),
            _ => line.trim_end().to_owned(),
        })
        .collect();
    let prose = without_spans_and_comments(&lines.join("\n"));
    prose.split_whitespace().any(|word| names.contains(&word))
}

/// The byte range of the block without its last line end, or else the lines of damaged markers.
fn find_block(lines: &[(usize, &str)]) -> Result<Option<Range<usize>>, Vec<usize>> {
    let mut markers = Vec::new();
    for (n, (start, line)) in (1..).zip(lines) {
        let content = line.trim_matches([' ', '\t']);
        if !is_indented(line) && (content == START || content == END) {
            markers.push((n, content, *start..*start + line.len()));
        }
    }
    match &markers[..] {
        [] => Ok(None),
        [(_, START, start), (_, END, end)] => Ok(Some(start.start..end.end)),
        _ => Err(markers.into_iter().map(|(n, _, _)| n).collect()),
    }
}

/// The line end that most lines outside `own` have; the lines of `own` count when there are none.
fn line_end(text: &str, own: &Range<usize>) -> &'static str {
    let count = |part: &str| {
        let crlf = part.matches("\r\n").count();
        (crlf, part.matches('\n').count() - crlf)
    };
    let (before, after) = (count(&text[..own.start]), count(&text[own.end..]));
    let (crlf, lf) = match (before.0 + after.0, before.1 + after.1) {
        (0, 0) => count(&text[own.clone()]),
        outside => outside,
    };
    if crlf > lf { "\r\n" } else { "\n" }
}

struct Fence {
    mark: char,
    len: usize,
    /// How far from the start of the line it stands.
    column: usize,
    quoted: bool,
}

/// All lines with their offsets, those of code fences and indented code as empty ones, and whether the
/// last fence is still open at the end.
fn lines_without_code(text: &str) -> (Vec<(usize, &str)>, bool) {
    let mut open: Option<Fence> = None;
    let mut in_comment = false;
    // Whether an indented line would be code here, and not the next line of a paragraph.
    let mut code_can_start = true;
    let mut lines = Vec::new();
    for (start, line) in textio::lines(text) {
        // A byte order mark is no part of the first line.
        let content = line.strip_prefix('\u{feff}').filter(|_| start == 0);
        let bom = content.map_or(0, |content| line.len() - content.len());
        let (start, line) = (start + bom, &line[bom..]);

        let (content, wide_gap) = without_containers(line);
        let indented = is_indented(line) && code_can_start;
        // Marks of a fence mean nothing in a comment that starts its line.
        let opens_comment = open.is_none() && !indented && content.starts_with(COMMENT_START);
        if in_comment || opens_comment {
            let from = if in_comment { line } else { content };
            in_comment = comment_end(from, !in_comment).is_none();
            code_can_start = true;
            lines.push((start, line));
            continue;
        }

        let quoted = line.trim_start().starts_with('>');
        // The end of a quote ends its fence.
        if open.as_ref().is_some_and(|fence| fence.quoted && !quoted) {
            open = None;
        }
        let in_fence = match &open {
            Some(fence) => {
                let blanks_and_quotes = |c: char| c.is_whitespace() || fence.quoted && c == '>';
                let content = line.trim_start_matches(blanks_and_quotes);
                let (mark, len, rest) = run(content);
                // Marks that stand four columns further in belong to the code.
                let closes = line.len() - content.len() < fence.column + 4;
                if closes && mark == fence.mark && len >= fence.len && rest.trim().is_empty() {
                    open = None;
                }
                true
            }
            None => {
                let (mark, len, rest) = run(content);
                let column = line.len() - content.len();
                let opens = len >= 3 && (mark == '~' || mark == '`' && !rest.contains('`'));
                open = opens.then_some(Fence {
                    mark,
                    len,
                    column,
                    quoted,
                });
                opens
            }
        };
        let is_code = in_fence || indented;
        let is_text = content.contains(char::is_alphanumeric) && !content.starts_with('#');
        code_can_start = is_code || wide_gap || !is_text;
        lines.push((start, if is_code { "" } else { line }));
    }
    (lines, open.is_some())
}

/// Whether `line` has the indentation of code: four blanks or a tab.
fn is_indented(line: &str) -> bool {
    line.starts_with("    ") || line.trim_start_matches(' ').starts_with('\t')
}

/// The first character of `text`, how often it is repeated, and the rest.
pub fn run(text: &str) -> (char, usize, &str) {
    let mark = text.chars().next().unwrap_or(' ');
    let rest = text.trim_start_matches(mark);
    (mark, (text.len() - rest.len()) / mark.len_utf8(), rest)
}

/// `line` without indentation, quote marks and list bullets, and whether one of these is followed by
/// a tab or by four or more blanks, so that the rest may be indented code.
pub fn without_containers(line: &str) -> (&str, bool) {
    let mut line = line.trim_start();
    let mut wide_gap = false;
    loop {
        let digits = line.trim_start_matches(|c: char| c.is_ascii_digit());
        let bullet = if digits.len() < line.len() {
            digits.strip_prefix(['.', ')'])
        } else {
            line.strip_prefix(['-', '*', '+'])
        };
        let bullet = bullet.filter(|rest| rest.starts_with([' ', '\t']));
        match line.strip_prefix('>').or(bullet) {
            Some(rest) => {
                line = rest.trim_start();
                wide_gap |= is_indented(rest);
            }
            None => return (line, wide_gap),
        }
    }
}

/// `text` with every code span and every comment replaced by one backtick. What comes first counts:
/// comment marks in a span are no comment, and backticks in a comment open no span.
fn without_spans_and_comments(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest
        .find('`')
        .into_iter()
        .chain(rest.find(COMMENT_START))
        .min()
    {
        out.push_str(&rest[..at]);
        out.push('`');
        let found = &rest[at..];
        rest = if found.starts_with('`') {
            let (_, len, after) = run(found);
            span_end(after, len).map_or(after, |end| &after[end..])
        } else {
            // A comment that is never closed goes on to the end.
            comment_end(found, true).map_or("", |end| &found[end..])
        };
    }
    out + rest
}

/// The end of the comment that `text` starts with, or else is inside of.
fn comment_end(text: &str, at_start: bool) -> Option<usize> {
    // `<!-->` is a whole comment.
    let from = if at_start { "<!".len() } else { 0 };
    let end = text[from..].find(COMMENT_END)?;
    Some(from + end + COMMENT_END.len())
}

/// The end of the code span that `len` backticks have opened before `text`. It may lie in a later
/// line, but not beyond a blank one or the start of a comment there.
fn span_end(text: &str, len: usize) -> Option<usize> {
    let limits = [text.find("\n\n"), text.find("\n<!--")];
    let text = &text[..limits.into_iter().flatten().min().unwrap_or(text.len())];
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
