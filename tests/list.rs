//! `list` through the built executable. All fixtures are invented.

mod common;

use common::Project;
use serde_json::{Value, json};

const NONE: &str = "no matching decisions\n";

/// `(id, status, shown, title, summary)` of every record of `store`, in the order of the list.
type Row = (
    &'static str,
    &'static str,
    String,
    &'static str,
    Option<String>,
);

/// More records than `search` returns, with every derived status, and a spec section.
fn store() -> (Project, Vec<Row>) {
    // Longer than the 400 characters that text output shows: the cut falls inside the last word.
    let kept = format!("Kettle {}", "y".repeat(387));
    let long = format!("{kept} tailword");
    let unknown = format!("# D-006 Kettle\nSummary: {long}\n");
    let records = [
        (
            "D-001-gate.md",
            "# D-001: Gate\nStatus: in-force\nSummary: Lantern goes by the door.\n",
        ),
        ("D-002-rope.md", "# D-002 Rope\nStatus: in-force\n"),
        (
            "D-003-new.md",
            "# D-003 Beacon\nStatus: in-force\nSupersedes: D-001\nPartially-supersedes: D-002\n",
        ),
        (
            "D-004-idea.md",
            "# D-004 Anvil\nStatus: draft\nSupersedes: D-005\n",
        ),
        ("D-005-oil.md", "# D-005 Barrel\nStatus: in-force\n"),
        ("D-006-tea.md", &unknown),
        // By name these two come before the others and in the opposite order.
        ("D-1000-a.md", "# D-1000 Compass\n"),
        ("D-999-b.md", "# D-999 Ladder\nStatus: draft\n"),
    ];
    let project = Project::new(r#"spec_sources = ["specs"]"#, &records);
    project.write(
        "specs/rules.md",
        "## 2.1 Lantern\n\nThe lantern stays lit.\n",
    );
    let row = |id, status, title: &'static str| (id, status, title.to_owned(), title, None);
    let lantern = "Lantern goes by the door.".to_owned();
    let rows = vec![
        (
            "D-001",
            "superseded",
            lantern.clone(),
            "Gate",
            Some(lantern),
        ),
        row("D-002", "partially superseded", "Rope"),
        row("D-003", "in-force", "Beacon"),
        row("D-004", "draft", "Anvil"),
        row("D-005", "in-force", "Barrel"),
        ("D-006", "unknown", format!("{kept}…"), "Kettle", Some(long)),
        row("D-999", "draft", "Ladder"),
        row("D-1000", "unknown", "Compass"),
    ];
    (project, rows)
}

fn line((id, status, shown, ..): &Row) -> String {
    format!("{id} [{status}] {shown}\n")
}

fn path(id: &str) -> &'static str {
    match id {
        "D-001" => "D-001-gate.md",
        "D-002" => "D-002-rope.md",
        "D-003" => "D-003-new.md",
        "D-004" => "D-004-idea.md",
        "D-005" => "D-005-oil.md",
        "D-006" => "D-006-tea.md",
        "D-999" => "D-999-b.md",
        _ => "D-1000-a.md",
    }
}

fn listed(decisions: Vec<Value>) -> Value {
    json!({"schema_version": 1, "command": "list", "ok": true, "decisions": decisions})
}

#[test]
fn every_record_is_listed_by_number_in_the_line_that_search_prints() {
    let (project, rows) = store();
    let expected: String = rows.iter().map(line).collect();
    assert_eq!(project.run(&["list"]).ok(), expected);

    for row in &rows {
        // A word that brings up this record: its title, which D-001 has in no other place.
        let found = project.run(&["search", row.3]).ok().to_owned();
        let prefix = format!("{} [", row.0);
        let headline = found.lines().find(|l| l.starts_with(&prefix));
        assert_eq!(headline, Some(line(row).trim_end()), "{found}");
    }

    let decisions = rows.iter().map(|(id, status, _, title, summary)| {
        json!({"id": id, "title": title, "summary": summary, "status": status,
               "path": path(id), "line": 1})
    });
    let expected = listed(decisions.collect());
    assert_eq!(project.run(&["list", "--json"]).json(), expected);
}

#[test]
fn status_selects_exactly_the_records_of_that_derived_status() {
    let (project, rows) = store();
    let cases = [
        ("draft", "draft", &["D-004", "D-999"][..]),
        ("in-force", "in-force", &["D-003", "D-005"]),
        ("partially-superseded", "partially superseded", &["D-002"]),
        ("superseded", "superseded", &["D-001"]),
        ("unknown", "unknown", &["D-006", "D-1000"]),
    ];
    for (value, status, ids) in cases {
        let wanted: Vec<&Row> = rows.iter().filter(|r| ids.contains(&r.0)).collect();
        assert!(wanted.iter().all(|r| r.1 == status), "{value}");
        let expected: String = wanted.into_iter().map(line).collect();
        let text = project.run(&["list", "--status", value]);
        assert_eq!(text.ok(), expected, "{value}");

        let found = project.run(&["list", "--status", value, "--json"]).json();
        let decisions = found["decisions"].as_array().unwrap();
        let got: Vec<_> = decisions.iter().map(|d| (&d["id"], &d["status"])).collect();
        let (names, status) = (json!(ids), json!(status));
        let names = names.as_array().unwrap();
        let expected: Vec<_> = names.iter().map(|id| (id, &status)).collect();
        assert_eq!(got, expected, "{value}");
    }

    for value in ["partially superseded", "pending", ""] {
        let run = project.run(&["list", "--status", value, "--json"]);
        let error = run.error(2, "list");
        assert_eq!(error["code"], "usage", "{value:?}");
        // The complaint is about the value, not about an unknown command or option.
        let message = error["message"].as_str().unwrap();
        assert!(message.contains("partially-superseded"), "{message}");
        let text = project.run(&["list", "--status", value]);
        assert_eq!((text.code, text.stdout.as_str()), (Some(2), ""));
    }
}

#[test]
fn an_empty_store_or_an_unmatched_status_lists_nothing() {
    let empty = Project::new("", &[]);
    let drafts = Project::new("", &[("D-001-a.md", "Status: draft\n")]);
    let cases: [(&Project, &[&str]); 2] = [
        (&empty, &["list"]),
        (&drafts, &["list", "--status", "in-force"]),
    ];
    for (project, args) in cases {
        assert_eq!(project.run(args).ok(), NONE, "{args:?}");
        let json = project.run(&[args, &["--json"]].concat()).json();
        assert_eq!(json, listed(Vec::new()), "{args:?}");
    }
}

#[test]
fn multi_decision_records_of_one_file_are_listed_with_their_lines() {
    let log = "# Log\n\n## D-002: Oil\nStatus: in-force\nlamp\n\n\
               ## D-001: Wick\nStatus: draft\n";
    let project = Project::new(r#"layouts = ["multi-decision"]"#, &[("log.md", log)]);
    assert_eq!(
        project.run(&["list"]).ok(),
        "D-001 [draft] Wick\nD-002 [in-force] Oil\n"
    );
    let expected = listed(vec![
        json!({"id": "D-001", "title": "Wick", "summary": null, "status": "draft",
               "path": "log.md", "line": 7}),
        json!({"id": "D-002", "title": "Oil", "summary": null, "status": "in-force",
               "path": "log.md", "line": 3}),
    ]);
    assert_eq!(project.run(&["list", "--json"]).json(), expected);
}

#[test]
fn a_duplicate_id_and_a_missing_config_are_errors_as_in_show() {
    let records = [("D-001-a.md", "# D-001\n"), ("D-001-b.md", "# D-001\n")];
    let duplicate = Project::new("", &records);
    let unconfigured = Project::empty();
    let cases = [
        (&duplicate, 1, "duplicate-id"),
        (&unconfigured, 2, "config"),
    ];
    for (project, exit, code) in cases {
        let shown = project.run(&["show", "D-001", "--json"]);
        let shown = shown.error(exit, "show");
        assert_eq!(shown["code"], code);
        let json = project.run(&["list", "--json"]).error(exit, "list");
        assert_eq!(json, shown);

        let text = project.run(&["list"]);
        let expected = project.run(&["show", "D-001"]);
        assert_eq!(
            (text.code, text.stdout, text.stderr),
            (expected.code, expected.stdout, expected.stderr)
        );
    }
}
