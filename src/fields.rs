//! What `search` and `list` say about a record besides status and links: title, summary, commits.

use crate::config::Layout;
use crate::scan::Record;
use crate::textio::{self, is_blank};

/// The heading without its marks and the ID. A single-file record may start with front matter; the
/// title is then the first heading after it, or else the file name.
pub fn title(record: &Record) -> String {
    let mut lines = textio::lines(&record.text).map(|(_, line)| line);
    let mut heading = lines.next().unwrap_or("");
    if record.layout == Layout::SingleFile && heading.trim_matches(is_blank) == "---" {
        let mut body = lines.skip_while(|line| line.trim_matches(is_blank) != "---");
        match body.find(|line| line.starts_with('#')) {
            Some(found) => heading = found,
            None => {
                let stem = record.path.strip_suffix(".md");
                return stem.unwrap_or(&record.path).to_owned();
            }
        }
    }
    let title = heading.trim_start_matches('#').trim_matches(is_blank);
    let title = title.strip_prefix(record.id.as_str()).unwrap_or(title);
    let title = title
        .trim_start_matches([' ', '\t', '\r', ':', '—', '–', '-'])
        .trim_end_matches(is_blank);
    if title.is_empty() { &record.id } else { title }.to_owned()
}

/// The value of the first `Summary:` line that has one.
pub fn summary(record: &Record) -> Option<&str> {
    record.text.split('\n').find_map(|line| {
        let line = line.trim_matches(is_blank);
        let line = line.strip_prefix("- ").unwrap_or(line);
        let value = line.strip_prefix("Summary:")?.trim_start_matches(is_blank);
        (!value.is_empty()).then_some(value)
    })
}

/// The values of the `Commit:` lines, also inside code fences.
pub fn commits(record: &Record) -> Vec<&str> {
    textio::lines(&record.text)
        .filter_map(|(_, line)| {
            let unbulleted = ["- ", "* ", "+ "].iter().find_map(|b| line.strip_prefix(b));
            let value = unbulleted.unwrap_or(line).strip_prefix("Commit:")?;
            (!is_line_number(value)).then(|| value.trim_matches(is_blank))
        })
        .filter(|value| !value.is_empty())
        .collect()
}

/// `Commit:12` is a place in a file named `Commit`, written `path:line`, and not a commit.
fn is_line_number(text: &str) -> bool {
    let rest = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let ends_here = !rest.bytes().next().is_some_and(crate::refs::is_word_byte);
    rest.len() < text.len() && ends_here
}
