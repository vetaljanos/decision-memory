//! The commands. Each returns its JSON fields and its text output; printing is `cli`'s job.

use serde_json::{Map, Value, json};

use crate::config::Config;
use crate::error::{Error, Result};
use crate::status::Graph;
use crate::{refs, scan, status, textio};

pub struct Output {
    pub data: Map<String, Value>,
    pub text: String,
}

/// Refuses a command-line `argument` that is not an ID.
pub fn check_id(id: &str, prefix: &str, argument: &str) -> Result<()> {
    if refs::id_number(id, prefix).is_some() {
        return Ok(());
    }
    let name = argument.to_uppercase();
    let message = format!("argument {name}: '{id}' is not an ID of the form {prefix}-NNN");
    Err(Error::usage(message)
        .with("argument", argument)
        .with("value", id))
}

/// The trimmed value of the argument `name` (`TITLE`, `--summary`), which must be one non-blank line.
pub fn one_line<'a>(value: &'a str, name: &str) -> Result<&'a str> {
    let line = value.trim_matches(textio::is_blank);
    if line.is_empty() || line.contains(['\n', '\r']) {
        let argument = name.trim_start_matches('-').to_lowercase();
        let message = format!("argument {name} must be one line that is not blank");
        return Err(Error::usage(message).with("argument", argument));
    }
    Ok(line)
}

pub fn next_id(config: &Config) -> Result<Output> {
    let id = scan::next_id(config)?;
    Ok(Output {
        text: format!("{id}\n"),
        data: Map::from_iter([("id".to_owned(), id.into())]),
    })
}

pub fn show(config: &Config, id: &str) -> Result<Output> {
    let prefix = &config.id_prefix;
    check_id(id, prefix, "id")?;
    let records = scan::discover(config)?;
    let Some(record) = records.iter().find(|r| r.id == id) else {
        let message = format!("decision {id} not found");
        return Err(Error::refusal("not-found", message).with("id", id));
    };
    let status = status::derive(&Graph::new(&records, prefix), record);
    let cites: Vec<String> = status::cites(record, prefix)
        .into_iter()
        .map(|(_, id)| id)
        .collect();
    let cited_by = status::cited_by(&records, record, prefix);
    let unverified = status::is_unverified(record);

    let mut head = vec![format!("id: {id}"), format!("status: {}", status.status)];
    if !status.successors.is_empty() {
        head.push(format!("successors: {}", status.successors.join(", ")));
    }
    if !status.pending_successors.is_empty() {
        let pending = status.pending_successors.join(", ");
        head.push(format!("pending-successors: {pending}"));
    }
    if unverified {
        head.push("evidence: unverified".to_owned());
    }
    head.push(format!("source: {}:{}", record.path, record.line));
    head.push(format!("cites: {}", cites.join(", ")).trim_end().to_owned());
    head.push(
        format!("cited-by: {}", cited_by.join(", "))
            .trim_end()
            .to_owned(),
    );
    let text = format!("{}\n--- record ---\n{}", head.join("\n"), record.text);

    let mut data = Map::new();
    let mut put = |key: &str, value: Value| data.insert(key.to_owned(), value);
    put("id", json!(id));
    put("path", json!(record.path));
    put("line", json!(record.line));
    put("layout", json!(record.layout.name()));
    put("status", json!(status.status));
    put("own_status", json!(status.own_status));
    put("status_raw", json!(status.status_raw));
    put("successor_kind", json!(status.successor_kind));
    put("successors", json!(status.successors));
    put("pending_successors", json!(status.pending_successors));
    put("cites", json!(cites));
    put("cited_by", json!(cited_by));
    put("record", json!(record.text));
    if unverified {
        put("evidence", json!("unverified"));
    }
    Ok(Output { data, text })
}
