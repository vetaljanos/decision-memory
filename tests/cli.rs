//! `show` and `next-id` through the built executable. All fixtures are invented.

mod common;

use std::fs;

use common::{Project, run_in};
use serde_json::{Value, json};

const BOTH: &str = r#"layouts = ["single-file", "multi-decision"]"#;
const MULTI: &str = r#"layouts = ["multi-decision"]"#;

/// Every field of `show --json` that describes status and links.
fn status_of(project: &Project, id: &str) -> Value {
    let mut shown = project.run(&["show", id, "--json"]).json();
    let object = shown.as_object_mut().unwrap();
    object.retain(|key, _| {
        [
            "status",
            "own_status",
            "status_raw",
            "successor_kind",
            "successors",
            "pending_successors",
        ]
        .contains(&key.as_str())
    });
    shown
}

// --- show ---

const SHED: &str = "# D-003 Paint the shed green\n\n- Status: in-force\n\n\
    Follows D-010 and D-001, not D-003 itself; XD-004, D-004_b and D-05 are no IDs.\n\
    D-001 again.\n";

fn shed() -> Project {
    Project::new(
        "",
        &[
            ("D-001-paths.md", "Status: in-force\n\nLeads to D-003.\n"),
            ("D-003-shed.md", SHED),
            ("D-005-blue.md", "Status: in-force\nSupersedes: D-003\n"),
            ("D-006-red.md", "Status: draft\nSupersedes: D-003\n"),
        ],
    )
}

#[test]
fn show_prints_the_whole_text_output() {
    let expected = format!(
        "id: D-003\n\
         status: superseded\n\
         successors: D-005\n\
         pending-successors: D-006\n\
         source: D-003-shed.md:1\n\
         cites: D-001, D-010\n\
         cited-by: D-001, D-005, D-006\n\
         --- record ---\n{SHED}"
    );
    assert_eq!(shed().run(&["show", "D-003"]).ok(), expected);
}

#[test]
fn show_prints_the_whole_json_object_compactly_and_in_order() {
    let record = serde_json::to_string(SHED).unwrap();
    let expected = [
        r#"{"schema_version":1,"command":"show","ok":true,"id":"D-003","path":"D-003-shed.md","#,
        r#""line":1,"layout":"single-file","status":"superseded","own_status":"in-force","#,
        r#""status_raw":"in-force","successor_kind":"full","successors":["D-005"],"#,
        r#""pending_successors":["D-006"],"cites":["D-001","D-010"],"#,
        r#""cited_by":["D-001","D-005","D-006"],"record":"#,
        &record,
        "}\n",
    ]
    .concat();
    assert_eq!(shed().run(&["--json", "show", "D-003"]).ok(), expected);
}

#[test]
fn show_leaves_empty_lists_bare() {
    let project = Project::new("", &[("D-001-alone.md", "Status: draft\n")]);
    assert_eq!(
        project.run(&["show", "D-001"]).ok(),
        "id: D-001\nstatus: draft\nsource: D-001-alone.md:1\ncites:\ncited-by:\n\
         --- record ---\nStatus: draft\n"
    );
}

#[test]
fn status_is_derived_from_the_links_of_successors() {
    let records = [
        // partial successor
        ("D-001-a.md", "Status: in-force\n"),
        (
            "D-002-b.md",
            "Status: in-force\nPartially-supersedes: D-001\n",
        ),
        // chain through a superseded successor
        ("D-003-c.md", "Status: in-force\n"),
        ("D-004-d.md", "Status: superseded\nSupersedes: D-003\n"),
        ("D-005-e.md", "Status: in-force\nSupersedes: D-004\n"),
        // draft and unknown successors are pending
        ("D-006-f.md", "Status: in-force\n"),
        ("D-007-g.md", "Status: draft\nSupersedes: D-006\n"),
        (
            "D-008-h.md",
            "Status: in-force since spring  \nSupersedes: D-006\n",
        ),
        // no status; prose and `Superseded-by` make no link
        ("D-009-i.md", "Superseded-by: D-001\n"),
        (
            "D-010-j.md",
            "Status: draft\nStatus: in-force\nSupersedes: D-009 in part\n",
        ),
        // full beats partial; a list of targets, bulleted
        ("D-011-k.md", "Status: in-force\n"),
        (
            "D-012-l.md",
            "Status: in-force\n* Supersedes: D-011, D-015\n",
        ),
        (
            "D-013-m.md",
            "Status: in-force\nPartially-supersedes: D-011\n",
        ),
        ("D-015-n.md", "Status: draft\n"),
        // link lines count inside fences; successors in numeric order
        ("D-016-o.md", "Status: in-force\n"),
        (
            "D-1000-p.md",
            "Status: in-force\n```\nSupersedes: D-016\n```\n",
        ),
        ("D-999-q.md", "Status: in-force\nSupersedes: D-016\n"),
    ];
    let project = Project::new("", &records);
    type Case<'a> = (
        &'a str,
        &'a str,
        &'a str,
        Option<&'a str>,
        Option<&'a str>,
        &'a [&'a str],
        &'a [&'a str],
    );
    let cases: [Case; 9] = [
        (
            "D-001",
            "partially superseded",
            "in-force",
            Some("in-force"),
            Some("partial"),
            &["D-002"],
            &[],
        ),
        (
            "D-003",
            "superseded",
            "in-force",
            Some("in-force"),
            Some("full"),
            &["D-004"],
            &[],
        ),
        (
            "D-006",
            "in-force",
            "in-force",
            Some("in-force"),
            None,
            &[],
            &["D-007", "D-008"],
        ),
        (
            "D-008",
            "unknown",
            "unknown",
            Some("in-force since spring"),
            None,
            &[],
            &[],
        ),
        ("D-009", "unknown", "unknown", None, None, &[], &[]),
        ("D-010", "draft", "draft", Some("draft"), None, &[], &[]),
        (
            "D-011",
            "superseded",
            "in-force",
            Some("in-force"),
            Some("full"),
            &["D-012"],
            &[],
        ),
        (
            "D-015",
            "superseded",
            "draft",
            Some("draft"),
            Some("full"),
            &["D-012"],
            &[],
        ),
        (
            "D-016",
            "superseded",
            "in-force",
            Some("in-force"),
            Some("full"),
            &["D-999", "D-1000"],
            &[],
        ),
    ];
    for (id, status, own, raw, kind, successors, pending) in cases {
        let expected = json!({
            "status": status, "own_status": own, "status_raw": raw, "successor_kind": kind,
            "successors": successors, "pending_successors": pending,
        });
        assert_eq!(status_of(&project, id), expected, "{id}");
    }
}

#[test]
fn evidence_is_marked_only_for_one_unfenced_unverified_line() {
    let cases = [
        ("Evidence: unverified\n", true),
        ("- Evidence:  unverified \n", true),
        ("Evidence: unverified\n```\nEvidence: checked\n```\n", true),
        ("```\nEvidence: unverified\n```\n", false),
        ("Evidence: Unverified\n", false),
        ("Evidence: unverified, mostly\n", false),
        ("Evidence: unverified\nEvidence: unverified\n", false),
    ];
    for (text, marked) in cases {
        let project = Project::new("", &[("D-001-a.md", text)]);
        let label = if marked { "evidence: unverified\n" } else { "" };
        let expected = format!(
            "id: D-001\nstatus: unknown\n{label}source: D-001-a.md:1\ncites:\ncited-by:\n\
             --- record ---\n{text}"
        );
        assert_eq!(project.run(&["show", "D-001"]).ok(), expected);
        let shown = project.run(&["show", "D-001", "--json"]).json();
        let evidence = marked.then(|| json!("unverified"));
        assert_eq!(shown.get("evidence"), evidence.as_ref(), "{text:?}");
    }
}

#[test]
fn crlf_records_are_read_and_returned_unchanged() {
    // No final line end: nothing may be added.
    let old = "# Old\r\n\r\nStatus: in-force\r\nEvidence: unverified\r\n\r\nSee D-002";
    let new = "Status: in-force\r\nSupersedes: D-001\r\n";
    let project = Project::new("", &[("D-001-a.md", old), ("D-002-b.md", new)]);
    let expected = format!(
        "id: D-001\nstatus: superseded\nsuccessors: D-002\nevidence: unverified\n\
         source: D-001-a.md:1\ncites: D-002\ncited-by: D-002\n--- record ---\n{old}"
    );
    assert_eq!(project.run(&["show", "D-001"]).ok(), expected);
    let shown = project.run(&["show", "D-001", "--json"]).json();
    assert_eq!(shown["record"], old);
    assert_eq!(shown["status_raw"], "in-force");
}

// --- layouts ---

#[test]
fn multi_decision_sections_have_their_own_text_and_line() {
    let preamble = "# Log\n\n```\n## D-090 fenced\n```\n\n";
    let second =
        "## D-002 Second\nStatus: in-force\n~~~\n## D-091\n~~~\n### D-092\n## D-093x\n## Notes\n\n";
    let first = "## D-001: First\nStatus: draft\n";
    let log = [preamble, second, first].concat();
    for line_end in ["\n", "\r\n"] {
        let text = log.replace('\n', line_end);
        let project = Project::new(MULTI, &[("log.md", &text)]);
        for (id, line, section) in [("D-002", 7, second), ("D-001", 16, first)] {
            let shown = project.run(&["show", id, "--json"]).json();
            assert_eq!(shown["record"], section.replace('\n', line_end));
            assert_eq!(shown["line"], line, "{id}");
            assert_eq!(shown["path"], "log.md");
            assert_eq!(shown["layout"], "multi-decision");
        }
        for fenced_or_not_a_heading in ["D-090", "D-091", "D-092", "D-093"] {
            let run = project.run(&["show", fenced_or_not_a_heading, "--json"]);
            assert_eq!(run.error(1, "show")["code"], "not-found");
        }
    }
}

#[test]
fn both_layouts_together_are_ordered_by_number_not_path() {
    let records = [
        (
            "D-003-single.md",
            "## D-003\nStatus: in-force\nSee D-001.\n",
        ),
        ("a.md", "## D-005\nSee D-001.\n"),
        ("b.md", "## D-001\nStatus: in-force\nSee D-005, D-004.\n"),
        ("z.md", "intro\n## D-004\nSee D-001.\n"),
    ];
    let project = Project::new(BOTH, &records);
    let shown = project.run(&["show", "D-001", "--json"]).json();
    assert_eq!(shown["cites"], json!(["D-004", "D-005"]));
    assert_eq!(shown["cited_by"], json!(["D-003", "D-004", "D-005"]));
    assert_eq!(
        project.run(&["show", "D-004"]).ok(),
        "id: D-004\nstatus: unknown\nsource: z.md:2\ncites: D-001\ncited-by: D-001\n\
         --- record ---\n## D-004\nSee D-001.\n"
    );
    let single = project.run(&["show", "D-003", "--json"]).json();
    assert_eq!(single["layout"], "single-file");
}

#[test]
fn only_the_configured_layouts_are_shown() {
    let records = [
        ("D-001-single.md", "text\n"),
        ("log.md", "## D-002\ntext\n"),
    ];
    for (config, found, missing) in [("", "D-001", "D-002"), (MULTI, "D-002", "D-001")] {
        let project = Project::new(config, &records);
        project.run(&["show", found]).ok();
        let run = project.run(&["show", missing, "--json"]);
        assert_eq!(run.error(1, "show")["code"], "not-found");
    }
}

// --- next-id ---

#[test]
fn next_id_is_one_past_the_highest_number_in_use() {
    type Case<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a str);
    let cases: [Case; 9] = [
        ("", &[], "D-001"),
        (MULTI, &[("D-007-a.md", "")], "D-008"),
        ("", &[("log.md", "## D-020\n## D-004\n")], "D-021"),
        // a heading for another ID inside a single-file record reserves it
        (MULTI, &[("D-002-a.md", "## D-040 planned\n")], "D-041"),
        ("", &[("log.md", "## D-002\n```\n## D-050\n```\n")], "D-003"),
        ("", &[("D-999-a.md", ""), ("D-1000-b.md", "")], "D-1001"),
        ("", &[("D-005-a.md", ""), ("D-0005-b.md", "")], "D-006"),
        (
            "",
            &[("D-99999999999999999999999-a.md", "")],
            "D-100000000000000000000000",
        ),
        (
            r#"id_prefix = "ADR""#,
            &[
                ("ADR-002-a.md", ""),
                ("D-009-b.md", ""),
                (".ADR-030-c.md", ""),
                ("ADR-040-d.txt", ""),
            ],
            "ADR-003",
        ),
    ];
    for (config, records, expected) in cases {
        let project = Project::new(config, records);
        let text = project.run(&["next-id"]);
        assert_eq!(text.ok(), format!("{expected}\n"), "{records:?}");
        let json = format!(
            "{{\"schema_version\":1,\"command\":\"next-id\",\"ok\":true,\"id\":\"{expected}\"}}\n"
        );
        assert_eq!(project.run(&["next-id", "--json"]).ok(), json);
    }
}

// --- errors ---

#[test]
fn not_found_is_a_refusal() {
    let project = Project::new("", &[]);
    let error = project.run(&["show", "D-009", "--json"]).error(1, "show");
    let expected =
        json!({"code": "not-found", "message": "decision D-009 not found", "id": "D-009"});
    assert_eq!(error, expected);
    let text = project.run(&["show", "D-009"]);
    assert_eq!(text.code, Some(1));
    assert_eq!(text.stdout, "");
    assert_eq!(text.stderr, "error: decision D-009 not found\n");
}

#[test]
fn a_number_used_twice_is_refused_with_its_sources() {
    type Case<'a> = (&'a [(&'a str, &'a str)], &'a str, [(&'a str, u32); 2]);
    let cases: [Case; 3] = [
        (
            &[("D-002-a.md", ""), ("D-0002-b.md", "")],
            "D-002 at D-002-a.md:1, D-0002 at D-0002-b.md:1",
            [("D-002-a.md", 1), ("D-0002-b.md", 1)],
        ),
        (
            &[("a.md", "\n## D-002\n"), ("b.md", "## D-002\n")],
            "D-002 at a.md:2, D-002 at b.md:1",
            [("a.md", 2), ("b.md", 1)],
        ),
        // a reserved ID that is also a record
        (
            &[("D-001-a.md", "x\n## D-002\n"), ("D-002-b.md", "")],
            "D-002 at D-002-b.md:1, D-002 at D-001-a.md:2",
            [("D-002-b.md", 1), ("D-001-a.md", 2)],
        ),
    ];
    for (records, listed, sources) in cases {
        let project = Project::new(BOTH, records);
        // Also when the ID asked for is another one.
        let error = project.run(&["show", "D-001", "--json"]).error(1, "show");
        let sources = sources.map(|(path, line)| json!({"path": path, "line": line}));
        let expected = json!({
            "code": "duplicate-id",
            "message": format!("duplicate decision ID D-002: {listed}"),
            "id": "D-002",
            "sources": sources,
        });
        assert_eq!(error, expected);
    }
}

#[test]
fn a_malformed_id_is_a_usage_error() {
    let project = Project::new("", &[("D-001-a.md", "")]);
    for id in ["D-12", "d-001", "D-001x", "001", ""] {
        let error = project.run(&["show", id, "--json"]).error(2, "show");
        assert_eq!(error["code"], "usage", "{id:?}");
        assert_eq!(error["argument"], "id");
        assert_eq!(error["value"], id);
    }
}

#[test]
fn a_wrong_command_line_exits_2() {
    let project = Project::new("", &[]);
    let cases: [(&[&str], &str); 5] = [
        (&[], ""),
        (&["frobnicate"], "frobnicate"),
        (&["show"], "show"),
        (&["next-id", "--frobnicate"], "next-id"),
        (&["show", "D-001", "D-002"], "show"),
    ];
    for (args, command) in cases {
        let text = project.run(args);
        assert_eq!(text.code, Some(2), "{args:?}");
        assert_eq!(text.stdout, "", "{args:?}");
        assert!(text.stderr.starts_with("error: "), "{text:?}");
        let with_json = [args, &["--json"]].concat();
        let error = project.run(&with_json).error(2, command);
        assert_eq!(error["code"], "usage", "{args:?}");
    }
}

#[test]
fn version_is_the_package_version_without_a_config() {
    let project = Project::empty();
    let version = env!("CARGO_PKG_VERSION");
    for flag in ["--version", "-V"] {
        let text = format!("decision-memory {version}\n");
        assert_eq!(project.run(&[flag]).ok(), text, "{flag}");
    }
    let json = format!(
        "{{\"schema_version\":1,\"command\":\"version\",\"ok\":true,\"version\":\"{version}\"}}\n"
    );
    for args in [["--json", "--version"], ["--version", "--json"]] {
        assert_eq!(project.run(&args).ok(), json, "{args:?}");
    }
}

#[test]
fn version_is_not_an_option_of_a_command() {
    let project = Project::empty();
    let text = project.run(&["search", "--version"]);
    assert_eq!(text.code, Some(2), "{text:?}");
    assert_eq!(text.stdout, "");
    assert!(text.stderr.starts_with("error: "), "{text:?}");
    let run = project.run(&["search", "--version", "--json"]);
    let error = run.error(2, "search");
    assert_eq!(error["code"], "usage");
}

#[test]
fn invalid_utf8_is_refused() {
    let cases: [(&[u8], &str); 3] = [
        (b"Title \xff\n", "invalid start byte at byte 6"),
        (b"ab\xc3(\n", "invalid continuation byte at byte 2"),
        (b"abc\xc3", "unexpected end of data at byte 3"),
    ];
    for (bytes, reason) in cases {
        let project = Project::new("", &[]);
        project.write("docs/decisions/D-001-a.md", bytes);
        for (args, command) in [(&["show", "D-001"][..], "show"), (&["next-id"], "next-id")] {
            let args = [args, &["--json"]].concat();
            let error = project.run(&args).error(1, command);
            assert_eq!(error["code"], "encoding");
            let file = error["file"].as_str().unwrap();
            assert!(file.ends_with("D-001-a.md"), "{file}");
            let message = error["message"].as_str().unwrap();
            let expected = format!("D-001-a.md is not valid UTF-8 ({reason})");
            assert!(message.ends_with(&expected), "{message}");
        }
    }
}

#[test]
fn a_file_without_records_is_read_only_when_its_layout_counts() {
    let project = Project::new("", &[("D-001-a.md", "")]);
    project.write("docs/decisions/notes.md", b"\xff");
    project.run(&["show", "D-001"]).ok();
    let error = project.run(&["next-id", "--json"]).error(1, "next-id");
    assert_eq!(error["code"], "encoding");
}

#[cfg(unix)]
#[test]
fn a_symlink_out_of_the_decision_directory_is_refused() {
    use std::os::unix::fs::symlink;

    // An existing target, a missing one; a record name and a name without records.
    for (name, target_exists) in [
        ("D-002-out.md", true),
        ("notes.md", true),
        ("D-002-gone.md", false),
    ] {
        let project = Project::new("", &[("D-001-a.md", "")]);
        if target_exists {
            project.write("outside.md", "Status: in-force\n");
        }
        let link = project.path(&format!("docs/decisions/{name}"));
        symlink(project.path("outside.md"), link).unwrap();
        for (args, command) in [(&["show", "D-001"][..], "show"), (&["next-id"], "next-id")] {
            let args = [args, &["--json"]].concat();
            let error = project.run(&args).error(1, command);
            assert_eq!(error["code"], "escapes-decision-dir", "{name}");
            let file = error["file"].as_str().unwrap();
            assert!(file.ends_with(name), "{file}");
        }
    }
}

#[cfg(unix)]
#[test]
fn a_symlink_inside_the_decision_directory_is_followed() {
    let project = Project::new("", &[("body.txt", "Status: draft\n")]);
    let link = project.path("docs/decisions/D-001-a.md");
    std::os::unix::fs::symlink("body.txt", link).unwrap();
    let shown = project.run(&["show", "D-001", "--json"]).json();
    assert_eq!(shown["status"], "draft");
}

// --- config ---

#[test]
fn config_is_the_nearest_one_above_the_current_directory() {
    let project = Project::new("", &[("D-004-a.md", "")]);
    project.write("src/deep/file", "");
    let deep = project.path("src/deep");
    assert_eq!(run_in(&deep, &["next-id"]).ok(), "D-005\n");

    // A nearer config wins; its relative decision_dir starts at its own directory.
    project.write("src/decision-memory.toml", r#"decision_dir = "notes""#);
    project.write("src/notes/D-010-b.md", "");
    assert_eq!(run_in(&deep, &["next-id"]).ok(), "D-011\n");
}

#[test]
fn config_option_overrides_the_search() {
    let project = Project::new("", &[("D-004-a.md", "")]);
    project.write(
        "other/custom.toml",
        "decision_dir = \"../records\"\nid_prefix = \"ADR\"\n",
    );
    project.write("records/ADR-020-a.md", "");
    let relative = ["--config", "other/custom.toml", "next-id"];
    assert_eq!(project.run(&relative).ok(), "ADR-021\n");
    let absolute = project.path("other/custom.toml");
    let after = ["next-id", "--config", absolute.to_str().unwrap()];
    let elsewhere = Project::empty();
    assert_eq!(elsewhere.run(&after).ok(), "ADR-021\n");
}

#[test]
fn a_faulty_config_exits_2_and_names_the_key() {
    let cases = [
        ("colour = \"green\"", "colour"),
        ("decision_dir = 5", "decision_dir"),
        ("decision_dir = \"\"", "decision_dir"),
        ("decision_dir = \"nowhere\"", "decision_dir"),
        ("decision_dir = \"decision-memory.toml\"", "decision_dir"),
        ("id_prefix = 5", "id_prefix"),
        ("id_prefix = \"\"", "id_prefix"),
        ("id_prefix = \"1A\"", "id_prefix"),
        ("id_prefix = \"A-B\"", "id_prefix"),
        ("id_prefix = \"ABCDEFGHIJKLMNOPQ\"", "id_prefix"),
        ("layouts = \"single-file\"", "layouts"),
        ("layouts = []", "layouts"),
        ("layouts = [1]", "layouts"),
        ("layouts = [\"folder\"]", "layouts"),
        ("layouts = [\"single-file\", \"single-file\"]", "layouts"),
        ("layouts = ", "config"),
    ];
    for (config, key) in cases {
        let project = Project::new(config, &[]);
        let error = project.run(&["next-id", "--json"]).error(2, "next-id");
        assert_eq!(error["code"], "config", "{config}");
        assert_eq!(error["key"], key, "{config}");
    }
}

#[test]
fn without_a_config_the_error_names_init() {
    let project = Project::empty();
    let cases: [(&[&str], &str); 2] = [
        (&["add", "Shed", "--summary", "s"], "add"),
        (&["search", "lamp"], "search"),
    ];
    for (args, command) in cases {
        let args = [args, &["--json"]].concat();
        let error = project.run(&args).error(2, command);
        assert_eq!(error["code"], "config", "{command}");
        let message = error["message"].as_str().unwrap();
        assert!(message.contains("decision-memory init"), "{message}");
    }
}

#[test]
fn a_missing_config_or_default_directory_exits_2() {
    let project = Project::empty();
    project.write("bad.toml", b"\xff");
    project.write("bare/decision-memory.toml", "");
    fs::create_dir(project.path("dir.toml")).unwrap();
    let cases: [(&[&str], &str); 5] = [
        (&[], "config"),
        (&["--config", "absent.toml"], "config"),
        (&["--config", "dir.toml"], "config"),
        (&["--config", "bad.toml"], "config"),
        // the default `docs/decisions` does not exist
        (&["--config", "bare/decision-memory.toml"], "decision_dir"),
    ];
    for (option, key) in cases {
        let args = [option, &["show", "D-001", "--json"]].concat();
        let error = project.run(&args).error(2, "show");
        assert_eq!(error["code"], "config", "{option:?}");
        assert_eq!(error["key"], key, "{option:?}");
    }
    let text = project.run(&["next-id"]);
    assert_eq!((text.code, text.stdout.as_str()), (Some(2), ""));
    assert!(text.stderr.starts_with("error: "), "{text:?}");
}

#[test]
fn language_is_en_or_ru() {
    for config in ["language = \"en\"", "language = \"ru\""] {
        let project = Project::new(config, &[]);
        assert_eq!(project.run(&["next-id"]).ok(), "D-001\n", "{config}");
    }
    let values = [
        "\"de\"",
        "\"EN\"",
        "\"english\"",
        "\"\"",
        "1",
        "true",
        "[\"en\"]",
    ];
    for value in values {
        let project = Project::new(&format!("language = {value}"), &[]);
        let error = project.run(&["next-id", "--json"]).error(2, "next-id");
        assert_eq!(error["code"], "config", "{value}");
        assert_eq!(error["key"], "language", "{value}");
    }
}
