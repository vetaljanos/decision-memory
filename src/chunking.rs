//! Splits a text into the pieces that are ranked, at section boundaries where possible.

use crate::textio::{self, is_blank};

/// The longest chunk, in characters.
const SIZE: usize = 1000;

/// The chunks of `text` in order. Nothing is dropped: joined together they are `text` again.
pub fn chunks(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    if fits(text) {
        return vec![text];
    }
    let ends = boundaries(text).chain([text.len()]);
    let mut chunks = Vec::new();
    let mut open = 0;
    let mut section = 0;
    for end in ends {
        if !fits(&text[open..end]) {
            // The section does not fit into the open chunk and starts its own.
            if open < section {
                chunks.push(&text[open..section]);
                open = section;
            }
            while !fits(&text[open..end]) {
                let cut = open + split_point(&text[open..]);
                chunks.push(&text[open..cut]);
                open = cut;
            }
        }
        section = end;
    }
    if open < text.len() {
        chunks.push(&text[open..]);
    }
    chunks
}

fn fits(text: &str) -> bool {
    text.len() <= SIZE || text.chars().nth(SIZE).is_none()
}

/// The offsets of heading and label lines outside code fences, except at the very start.
fn boundaries(text: &str) -> impl Iterator<Item = usize> {
    textio::lines_outside_fences(text)
        .filter(|&(_, start, line)| start > 0 && opens_section(line))
        .map(|(_, start, _)| start)
}

/// `# Heading`, `**Label**` with an optional bullet, or `- Label: `.
fn opens_section(line: &str) -> bool {
    let hashes = line.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&hashes) && line[hashes..].starts_with([' ', '\t']) {
        return true;
    }
    let bulleted = line
        .strip_prefix(['-', '*', '+'])
        .and_then(|rest| rest.strip_prefix([' ', '\t']));
    is_bold_label(bulleted.unwrap_or(line)) || bulleted.is_some_and(is_plain_label)
}

fn is_bold_label(text: &str) -> bool {
    let Some(label) = text.strip_prefix("**") else {
        return false;
    };
    label.find('*').is_some_and(|end| {
        (1..=40).contains(&label[..end].chars().count()) && label[end..].starts_with("**")
    })
}

fn is_plain_label(text: &str) -> bool {
    text.split_once(':').is_some_and(|(label, rest)| {
        label.len() <= 25
            && label.starts_with(|c: char| c.is_ascii_uppercase())
            && label
                .bytes()
                .all(|b| b.is_ascii_alphabetic() || b == b' ' || b == b'-')
            && rest.starts_with([' ', '\t'])
    })
}

/// Where to cut a text that is too long: after the last blank line within the size, else after the
/// last line end, else after the last white space, else at the size.
fn split_point(text: &str) -> usize {
    let limit = text.char_indices().nth(SIZE).map_or(text.len(), |(i, _)| i);
    let window = &text[..limit];
    let after = |end: &str| window.rfind(end).map(|at| at + end.len());
    let after_space = || {
        let (last, _) = window.char_indices().next_back()?;
        let space = |c: char| is_blank(c) && c != '\r';
        let (at, c) = window[..last].char_indices().rfind(|(_, c)| space(*c))?;
        Some(at + c.len_utf8())
    };
    after("\n\n")
        .max(after("\n\r\n"))
        .or_else(|| after("\n"))
        .or_else(after_space)
        .unwrap_or(limit)
}
