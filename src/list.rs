//! The `list` command: every record with its status and summary, or those of one status.

use serde_json::{Map, json};

use crate::commands::Output;
use crate::config::Config;
use crate::error::Result;
use crate::status::{self, Graph};
use crate::{fields, scan, search};

/// The values of `--status`: the derived statuses, spelled without blanks.
pub const STATUSES: [&str; 5] = [
    "draft",
    "in-force",
    PARTIALLY_SUPERSEDED,
    "superseded",
    "unknown",
];
const PARTIALLY_SUPERSEDED: &str = "partially-superseded";

/// `wanted` is one of `STATUSES`; without it every record is listed.
pub fn run(config: &Config, wanted: Option<&str>) -> Result<Output> {
    let wanted = wanted.map(|status| match status {
        PARTIALLY_SUPERSEDED => "partially superseded",
        other => other,
    });
    let records = scan::discover(config)?;
    let graph = Graph::new(&records, &config.id_prefix);
    let mut text = String::new();
    let mut decisions = Vec::new();
    for record in &records {
        let status = status::derive(&graph, record).status;
        if wanted.is_some_and(|wanted| wanted != status) {
            continue;
        }
        text.push_str(&search::headline(record, status));
        text.push('\n');
        decisions.push(json!({
            "id": record.id,
            "title": fields::title(record),
            "summary": fields::summary(record),
            "status": status,
            "path": record.path,
            "line": record.line,
        }));
    }
    if decisions.is_empty() {
        text.push_str(search::NO_MATCH);
    }
    let data = Map::from_iter([("decisions".to_owned(), decisions.into())]);
    Ok(Output { data, text })
}
