//! `supersede` through the built executable. All fixtures are invented.

mod common;

use common::Project;
use serde_json::{Value, json};

const MULTI: &str = r#"layouts = ["multi-decision"]"#;

const OLD_FILE: &str = "D-001-old.md";
const NEW_FILE: &str = "D-002-new.md";

const OLD: &str = "# D-001: Old\n\nSummary: old\nStatus: in-force\n\nBody of the old one.\n";
const NEW: &str = "# D-002: New\n\nSummary: new\nStatus: in-force\n\nBody of the new one.\n";

/// A full link between `OLD` and `NEW` as recorded on each side.
const OLD_DONE: &str = "# D-001: Old\n\nSummary: old\nStatus: superseded\nSuperseded-by: D-002\n\n\
    Body of the old one.\n";
const NEW_DONE: &str = "# D-002: New\n\nSummary: new\nStatus: in-force\nSupersedes: D-001\n\n\
    Body of the new one.\n";

fn docs(name: &str) -> String {
    format!("docs/decisions/{name}")
}

/// How a fixture and its expected result are written to disk.
#[derive(Clone, Copy, Debug)]
struct Shape {
    crlf: bool,
    final_end: bool,
}

const SHAPES: [Shape; 4] = [
    Shape {
        crlf: false,
        final_end: true,
    },
    Shape {
        crlf: true,
        final_end: true,
    },
    Shape {
        crlf: false,
        final_end: false,
    },
    Shape {
        crlf: true,
        final_end: false,
    },
];

impl Shape {
    fn apply(self, text: &str) -> String {
        let text = match (self.final_end, text.strip_suffix('\n')) {
            (false, Some(cut)) => cut,
            _ => text,
        };
        if self.crlf {
            text.replace('\n', "\r\n")
        } else {
            text.to_owned()
        }
    }
}

struct Case {
    name: &'static str,
    old: &'static str,
    new: &'static str,
    /// Options after `supersede D-002 D-001`.
    options: &'static [&'static str],
    old_after: &'static str,
    new_after: &'static str,
    /// The change lines of the text output, without their two leading blanks.
    changes: &'static [&'static str],
}

/// Runs `supersede D-002 D-001` and compares output, every file and `show` of both records.
fn succeeds(case: &Case, shape: Shape) {
    let label = format!("{} {shape:?}", case.name);
    let (old, new) = (shape.apply(case.old), shape.apply(case.new));
    let project = Project::new("", &[(OLD_FILE, &old), (NEW_FILE, &new)]);
    let mut expected = project.snapshot();
    expected.insert(docs(OLD_FILE), shape.apply(case.old_after).into_bytes());
    expected.insert(docs(NEW_FILE), shape.apply(case.new_after).into_bytes());

    let partial = case.options.contains(&"--partial");
    let args = [&["supersede", "D-002", "D-001"], case.options].concat();
    let run = project.run(&args);
    let verb = if partial {
        "partially supersedes"
    } else {
        "supersedes"
    };
    let mut output = format!("D-002 {verb} D-001\n");
    for change in case.changes {
        output.push_str(&format!("  {change}\n"));
    }
    assert_eq!(run.ok(), output, "{label}");
    let texts = |files: std::collections::BTreeMap<String, Vec<u8>>| {
        let text = |(name, data)| (name, String::from_utf8(data).unwrap());
        files.into_iter().map(text).collect::<Vec<_>>()
    };
    assert_eq!(texts(project.snapshot()), texts(expected), "{label}");

    let old = project.run(&["show", "D-001", "--json"]).json();
    let status = if partial {
        "partially superseded"
    } else {
        "superseded"
    };
    assert_eq!(old["status"], status, "{label}");
    assert_eq!(old["successors"], json!(["D-002"]), "{label}");
    let new = project.run(&["show", "D-002", "--json"]).json();
    assert_eq!(new["status"], new["own_status"], "{label}");
    assert_eq!(new["successors"], json!([]), "{label}");
}

fn all_succeed(cases: &[Case]) {
    for case in cases {
        for shape in SHAPES {
            succeeds(case, shape);
        }
    }
}

#[test]
fn both_records_get_the_link_and_a_full_one_ends_the_old_status() {
    all_succeed(&[
        Case {
            name: "full",
            old: OLD,
            new: NEW,
            options: &[],
            old_after: OLD_DONE,
            new_after: NEW_DONE,
            changes: &[
                "D-002-new.md:5: Supersedes: D-001",
                "D-001-old.md:4: Status: superseded (was: in-force)",
                "D-001-old.md:5: Superseded-by: D-002",
            ],
        },
        Case {
            name: "partial keeps the status",
            old: OLD,
            new: NEW,
            options: &["--partial"],
            old_after: "# D-001: Old\n\nSummary: old\nStatus: in-force\n\
                Partially-superseded-by: D-002\n\nBody of the old one.\n",
            new_after: "# D-002: New\n\nSummary: new\nStatus: in-force\n\
                Partially-supersedes: D-001\n\nBody of the new one.\n",
            changes: &[
                "D-002-new.md:5: Partially-supersedes: D-001",
                "D-001-old.md:5: Partially-superseded-by: D-002",
            ],
        },
        Case {
            name: "the reason goes below the link, trimmed",
            old: OLD,
            new: NEW,
            options: &["--reason", "  Cheaper: see the bill  "],
            old_after: OLD_DONE,
            new_after: "# D-002: New\n\nSummary: new\nStatus: in-force\nSupersedes: D-001\n\
                Supersession reason: Cheaper: see the bill\n\nBody of the new one.\n",
            changes: &[
                "D-002-new.md:5: Supersedes: D-001",
                "D-002-new.md:6: Supersession reason: Cheaper: see the bill",
                "D-001-old.md:4: Status: superseded (was: in-force)",
                "D-001-old.md:5: Superseded-by: D-002",
            ],
        },
        Case {
            name: "a superseded successor and a draft predecessor",
            old: "# D-001: Old\n\nStatus: draft\nOwner: a\n",
            new: "# D-002: New\n\nStatus: superseded\nOwner: b\n",
            options: &[],
            old_after: "# D-001: Old\n\nStatus: superseded\nSuperseded-by: D-002\nOwner: a\n",
            new_after: "# D-002: New\n\nStatus: superseded\nSupersedes: D-001\nOwner: b\n",
            changes: &[
                "D-002-new.md:4: Supersedes: D-001",
                "D-001-old.md:3: Status: superseded (was: draft)",
                "D-001-old.md:4: Superseded-by: D-002",
            ],
        },
        Case {
            name: "only the first status value changes; blanks around it stay",
            old: "# D-001: Old\n\nStatus:  on trial  \nStatus: in-force\n",
            new: NEW,
            options: &[],
            old_after: "# D-001: Old\n\nStatus:  superseded  \nSuperseded-by: D-002\n\
                Status: in-force\n",
            new_after: NEW_DONE,
            changes: &[
                "D-002-new.md:5: Supersedes: D-001",
                "D-001-old.md:3: Status:  superseded   (was: on trial)",
                "D-001-old.md:4: Superseded-by: D-002",
            ],
        },
    ]);
}

#[test]
fn a_date_line_stays_as_it_is_and_may_be_absent() {
    let old = "# D-001: Old\n\nSummary: old\nStatus: in-force\nDate: 2020-02-29\n\nText.\n";
    let old_done = "# D-001: Old\n\nSummary: old\nStatus: superseded\nSuperseded-by: D-002\n\
        Date: 2020-02-29\n\nText.\n";
    all_succeed(&[
        Case {
            name: "both records have a date",
            old,
            new: "# D-002: New\n\nSummary: new\nStatus: in-force\nDate: 2021-03-01\n\nText.\n",
            options: &[],
            old_after: old_done,
            new_after: "# D-002: New\n\nSummary: new\nStatus: in-force\nSupersedes: D-001\n\
                Date: 2021-03-01\n\nText.\n",
            changes: &[
                "D-002-new.md:5: Supersedes: D-001",
                "D-001-old.md:4: Status: superseded (was: in-force)",
                "D-001-old.md:5: Superseded-by: D-002",
            ],
        },
        Case {
            name: "only the old record has a date",
            old,
            new: NEW,
            options: &[],
            old_after: old_done,
            new_after: NEW_DONE,
            changes: &[
                "D-002-new.md:5: Supersedes: D-001",
                "D-001-old.md:4: Status: superseded (was: in-force)",
                "D-001-old.md:5: Superseded-by: D-002",
            ],
        },
    ]);
}

#[test]
fn a_new_line_takes_over_the_bullet_of_its_neighbour() {
    all_succeed(&[
        Case {
            name: "dash and star",
            old: "# D-001: Old\n\n* Status: in-force\n",
            new: "# D-002: New\n\n- Status: in-force\n- Owner: b\n",
            options: &["--reason", "why"],
            old_after: "# D-001: Old\n\n* Status: superseded\n* Superseded-by: D-002\n",
            new_after: "# D-002: New\n\n- Status: in-force\n- Supersedes: D-001\n\
                - Supersession reason: why\n- Owner: b\n",
            changes: &[
                "D-002-new.md:4: - Supersedes: D-001",
                "D-002-new.md:5: - Supersession reason: why",
                "D-001-old.md:3: * Status: superseded (was: in-force)",
                "D-001-old.md:4: * Superseded-by: D-002",
            ],
        },
        Case {
            name: "plus, partial",
            old: "# D-001: Old\n\n+ Status: in-force\n",
            new: "# D-002: New\n\n+ Status: in-force\n",
            options: &["--partial"],
            old_after: "# D-001: Old\n\n+ Status: in-force\n+ Partially-superseded-by: D-002\n",
            new_after: "# D-002: New\n\n+ Status: in-force\n+ Partially-supersedes: D-001\n",
            changes: &[
                "D-002-new.md:4: + Partially-supersedes: D-001",
                "D-001-old.md:4: + Partially-superseded-by: D-002",
            ],
        },
    ]);
}

#[test]
fn an_existing_link_line_is_filled_extended_or_kept() {
    all_succeed(&[
        Case {
            name: "placeholders are replaced",
            old: "# D-001: Old\n\nStatus: in-force\nOwner: a\nSuperseded-by:\n",
            new: "# D-002: New\n\nStatus: in-force\nOwner: b\n- Supersedes: -\n",
            options: &[],
            old_after: "# D-001: Old\n\nStatus: superseded\nOwner: a\nSuperseded-by: D-002\n",
            new_after: "# D-002: New\n\nStatus: in-force\nOwner: b\n- Supersedes: D-001\n",
            changes: &[
                "D-002-new.md:5: - Supersedes: D-001",
                "D-001-old.md:3: Status: superseded (was: in-force)",
                "D-001-old.md:5: Superseded-by: D-002",
            ],
        },
        Case {
            name: "lists are extended; trailing blanks stay",
            old: "# D-001: Old\n\nStatus: in-force\nPartially-superseded-by: D-007, D-008  \n",
            new: "# D-002: New\n\nStatus: in-force\nOwner: b\nPartially-supersedes: D-009\t\n",
            options: &["--partial"],
            old_after: "# D-001: Old\n\nStatus: in-force\n\
                Partially-superseded-by: D-007, D-008, D-002  \n",
            new_after: "# D-002: New\n\nStatus: in-force\nOwner: b\n\
                Partially-supersedes: D-009, D-001\t\n",
            changes: &[
                "D-002-new.md:5: Partially-supersedes: D-009, D-001\t",
                "D-001-old.md:4: Partially-superseded-by: D-007, D-008, D-002  ",
            ],
        },
        Case {
            name: "any other value stays and a line is added below it",
            old: "# D-001: Old\n\nStatus: in-force\nOwner: a\nSuperseded-by: the rebuild\n",
            new: "# D-002: New\n\nStatus: in-force\nOwner: b\n* Supersedes: an early sketch\n",
            options: &["--reason", "why"],
            old_after: "# D-001: Old\n\nStatus: superseded\nOwner: a\n\
                Superseded-by: the rebuild\nSuperseded-by: D-002\n",
            new_after: "# D-002: New\n\nStatus: in-force\nOwner: b\n\
                * Supersedes: an early sketch\n* Supersedes: D-001\n\
                * Supersession reason: why\n",
            changes: &[
                "D-002-new.md:6: * Supersedes: D-001",
                "D-002-new.md:7: * Supersession reason: why",
                "D-001-old.md:3: Status: superseded (was: in-force)",
                "D-001-old.md:6: Superseded-by: D-002",
            ],
        },
    ]);
}

#[test]
fn without_a_status_line_one_is_added_below_the_header_or_the_heading() {
    let new_partial = "# D-002: New\n\nSummary: new\nStatus: in-force\n\
        Partially-supersedes: D-001\n\nBody of the new one.\n";
    all_succeed(&[
        Case {
            name: "below the header lines",
            old: "# D-001: Old\n\nOwner: a\nArea: shed\n\nBody.\n",
            new: NEW,
            options: &[],
            old_after: "# D-001: Old\n\nOwner: a\nArea: shed\nStatus: superseded\n\
                Superseded-by: D-002\n\nBody.\n",
            new_after: NEW_DONE,
            changes: &[
                "D-002-new.md:5: Supersedes: D-001",
                "D-001-old.md:5: Status: superseded",
                "D-001-old.md:6: Superseded-by: D-002",
            ],
        },
        Case {
            name: "below the heading",
            old: "# D-001: Old\n\nBody.\n",
            new: NEW,
            options: &[],
            old_after: "# D-001: Old\nStatus: superseded\nSuperseded-by: D-002\n\nBody.\n",
            new_after: NEW_DONE,
            changes: &[
                "D-002-new.md:5: Supersedes: D-001",
                "D-001-old.md:2: Status: superseded",
                "D-001-old.md:3: Superseded-by: D-002",
            ],
        },
        Case {
            name: "partial adds no status",
            old: "# D-001: Old\n\nBody.\n",
            new: NEW,
            options: &["--partial"],
            old_after: "# D-001: Old\nPartially-superseded-by: D-002\n\nBody.\n",
            new_after: new_partial,
            changes: &[
                "D-002-new.md:5: Partially-supersedes: D-001",
                "D-001-old.md:2: Partially-superseded-by: D-002",
            ],
        },
    ]);
}

#[test]
fn an_empty_link_line_is_filled_when_the_status_line_is_missing_too() {
    all_succeed(&[Case {
        name: "empty Superseded-by as the last line, no status",
        old: "# D-001: Old\n\nSuperseded-by:\n",
        new: NEW,
        options: &[],
        old_after: "# D-001: Old\n\nSuperseded-by: D-002\nStatus: superseded\n",
        new_after: NEW_DONE,
        changes: &[
            "D-002-new.md:5: Supersedes: D-001",
            "D-001-old.md:4: Status: superseded",
            "D-001-old.md:3: Superseded-by: D-002",
        ],
    }]);
}

#[test]
fn a_half_recorded_link_gets_only_the_missing_part() {
    let new_reason = "# D-002: New\n\nSummary: new\nStatus: in-force\nSupersedes: D-001\n\
        Supersession reason: why\n\nBody of the new one.\n";
    all_succeed(&[
        Case {
            name: "only the new side is there",
            old: OLD,
            new: NEW_DONE,
            options: &[],
            old_after: OLD_DONE,
            new_after: NEW_DONE,
            changes: &[
                "D-001-old.md:4: Status: superseded (was: in-force)",
                "D-001-old.md:5: Superseded-by: D-002",
            ],
        },
        Case {
            name: "only the old side is there",
            old: OLD_DONE,
            new: NEW,
            options: &[],
            old_after: OLD_DONE,
            new_after: NEW_DONE,
            changes: &["D-002-new.md:5: Supersedes: D-001"],
        },
        Case {
            name: "only the old status is missing",
            old: "# D-001: Old\n\nStatus: in-force\nSuperseded-by: D-002\n",
            new: NEW_DONE,
            options: &[],
            old_after: "# D-001: Old\n\nStatus: superseded\nSuperseded-by: D-002\n",
            new_after: NEW_DONE,
            changes: &["D-001-old.md:3: Status: superseded (was: in-force)"],
        },
        Case {
            name: "only the old link line is missing",
            old: "# D-001: Old\n\nStatus: superseded\n",
            new: NEW_DONE,
            options: &[],
            old_after: "# D-001: Old\n\nStatus: superseded\nSuperseded-by: D-002\n",
            new_after: NEW_DONE,
            changes: &["D-001-old.md:4: Superseded-by: D-002"],
        },
        Case {
            name: "partial, only the new side",
            old: "# D-001: Old\n\nStatus: in-force\n",
            new: "# D-002: New\n\nStatus: in-force\nPartially-supersedes: D-001\n",
            options: &["--partial"],
            old_after: "# D-001: Old\n\nStatus: in-force\nPartially-superseded-by: D-002\n",
            new_after: "# D-002: New\n\nStatus: in-force\nPartially-supersedes: D-001\n",
            changes: &["D-001-old.md:4: Partially-superseded-by: D-002"],
        },
        Case {
            name: "partial, only the old side",
            old: "# D-001: Old\n\nStatus: in-force\nPartially-superseded-by: D-002\n",
            new: "# D-002: New\n\nStatus: in-force\n",
            options: &["--partial"],
            old_after: "# D-001: Old\n\nStatus: in-force\nPartially-superseded-by: D-002\n",
            new_after: "# D-002: New\n\nStatus: in-force\nPartially-supersedes: D-001\n",
            changes: &["D-002-new.md:4: Partially-supersedes: D-001"],
        },
        Case {
            name: "the reason is added to a link that is there",
            old: OLD,
            new: NEW_DONE,
            options: &["--reason", "why"],
            old_after: OLD_DONE,
            new_after: new_reason,
            changes: &[
                "D-002-new.md:6: Supersession reason: why",
                "D-001-old.md:4: Status: superseded (was: in-force)",
                "D-001-old.md:5: Superseded-by: D-002",
            ],
        },
        Case {
            name: "a reason that is there is not written again",
            old: OLD,
            new: "# D-002: New\n\nSummary: new\nStatus: in-force\nSupersedes: D-001\n\
                Supersession reason: why\n\nBody of the new one.\n",
            options: &["--reason", "why"],
            old_after: OLD_DONE,
            new_after: new_reason,
            changes: &[
                "D-001-old.md:4: Status: superseded (was: in-force)",
                "D-001-old.md:5: Superseded-by: D-002",
            ],
        },
    ]);
}

#[test]
fn lines_in_code_fences_are_not_edited() {
    all_succeed(&[Case {
        name: "fenced placeholders and status",
        old: "# D-001: Old\n\n```\nSuperseded-by: -\n```\n\nStatus: in-force\n\n\
            ~~~\nStatus: draft\nSuperseded-by: D-009\n~~~\n",
        new: "# D-002: New\n\n~~~\nSupersedes: -\n~~~\n\nStatus: in-force\n\n\
            ```\nSupersedes: D-009\n```\n",
        options: &[],
        old_after: "# D-001: Old\n\n```\nSuperseded-by: -\n```\n\nStatus: superseded\n\
            Superseded-by: D-002\n\n~~~\nStatus: draft\nSuperseded-by: D-009\n~~~\n",
        new_after: "# D-002: New\n\n~~~\nSupersedes: -\n~~~\n\nStatus: in-force\n\
            Supersedes: D-001\n\n```\nSupersedes: D-009\n```\n",
        changes: &[
            "D-002-new.md:8: Supersedes: D-001",
            "D-001-old.md:7: Status: superseded (was: in-force)",
            "D-001-old.md:8: Superseded-by: D-002",
        ],
    }]);
}

#[test]
fn json_lists_every_change_with_the_replaced_line() {
    let cases: [(&[&str], &str, Value); 2] = [
        (
            &[],
            "full",
            json!([
                {"path": NEW_FILE, "line": 4, "text": "- Supersedes: D-001",
                 "old": "- Supersedes: -"},
                {"path": OLD_FILE, "line": 4, "text": "Status: superseded",
                 "old": "Status: in-force"},
                {"path": OLD_FILE, "line": 5, "text": "Superseded-by: D-002"},
            ]),
        ),
        (
            &["--partial"],
            "partial",
            json!([
                {"path": NEW_FILE, "line": 5, "text": "- Partially-supersedes: D-001"},
                {"path": OLD_FILE, "line": 5, "text": "Partially-superseded-by: D-002"},
            ]),
        ),
    ];
    for (options, kind, changes) in cases {
        let new = "# D-002: New\r\nStatus: in-force\r\n\r\n- Supersedes: -\r\n";
        let new = if options.is_empty() {
            new.to_owned()
        } else {
            "# D-002: New\r\n\r\n- Owner: b\r\n- Status: in-force\r\n".to_owned()
        };
        let project = Project::new("", &[(OLD_FILE, OLD), (NEW_FILE, &new)]);
        let args = [&["supersede", "D-002", "D-001", "--json"], options].concat();
        let expected = json!({
            "schema_version": 1, "command": "supersede", "ok": true,
            "new": "D-002", "old": "D-001", "kind": kind, "changes": changes,
        });
        assert_eq!(project.run(&args).json(), expected);
        let shown = project.run(&["show", "D-001", "--json"]).json();
        assert_eq!(shown["successor_kind"], kind);
        assert_eq!(shown["successors"], json!(["D-002"]));
        let shown = project.run(&["show", "D-002", "--json"]).json();
        assert_eq!(shown["status"], "in-force");
    }
}

#[test]
fn both_records_may_be_sections_of_one_file() {
    let old = "## D-001 Old\nStatus: in-force\n\nText.\n\n";
    let new = "## D-002 New\nStatus: in-force\n\nText.\n\n";
    let old_done = "## D-001 Old\nStatus: superseded\nSuperseded-by: D-002\n\nText.\n\n";
    let new_done = "## D-002 New\nStatus: in-force\nSupersedes: D-001\n\nText.\n\n";
    // (before, after, line of NEW's change, line of OLD's status)
    let cases = [
        ([old, new], [old_done, new_done], 11, 4),
        ([new, old], [new_done, old_done], 5, 10),
    ];
    for (before, after, new_line, old_line) in cases {
        for shape in SHAPES {
            let whole = |sections: [&str; 2]| {
                let text = format!("# Log\n\n{}", sections.concat());
                shape.apply(text.trim_end_matches('\n'))
            };
            let project = Project::new(MULTI, &[("log.md", &whole(before))]);
            let mut expected = project.snapshot();
            expected.insert(docs("log.md"), whole(after).into_bytes());
            let output = format!(
                "D-002 supersedes D-001\n  log.md:{new_line}: Supersedes: D-001\n  \
                 log.md:{old_line}: Status: superseded (was: in-force)\n  \
                 log.md:{}: Superseded-by: D-002\n",
                old_line + 1
            );
            let run = project.run(&["supersede", "D-002", "D-001"]);
            assert_eq!(run.ok(), output, "{shape:?}");
            assert_eq!(project.snapshot(), expected, "{shape:?}");
            let shown = project.run(&["show", "D-001", "--json"]).json();
            assert_eq!(shown["status"], "superseded");
            assert_eq!(shown["successors"], json!(["D-002"]));
            let shown = project.run(&["show", "D-002", "--json"]).json();
            assert_eq!(shown["status"], "in-force");
        }
    }
}

/// Runs a refused `supersede` and checks that no entry of the project changed.
fn refused(project: &Project, args: &[&str], exit: i32) -> Value {
    let before = project.snapshot();
    let args = [&["supersede", "--json"], args].concat();
    let error = project.run(&args).error(exit, "supersede");
    assert_eq!(project.snapshot(), before, "{args:?}");
    error
}

#[test]
fn a_new_record_that_is_not_in_force_is_refused() {
    let cases = [
        "# D-002\nStatus: draft\n",
        "# D-002\nStatus: in-force since spring\n",
        "# D-002\n\nNo status.\n",
        "# D-002\nStatus: draft\nStatus: in-force\n",
    ];
    for new in cases {
        for options in [&[][..], &["--partial"]] {
            let project = Project::new("", &[(OLD_FILE, OLD), (NEW_FILE, new)]);
            let args = [&["D-002", "D-001"], options].concat();
            let error = refused(&project, &args, 1);
            assert_eq!(error["code"], "not-in-force", "{new:?}");
        }
    }
}

#[test]
fn a_link_that_is_recorded_is_refused() {
    let status = "Status: in-force\n";
    let cases: [(&str, String, String, &[&str]); 7] = [
        ("full, complete", OLD_DONE.into(), NEW_DONE.into(), &[]),
        (
            "partial, complete",
            format!("{status}Partially-superseded-by: D-002\n"),
            format!("{status}Partially-supersedes: D-001\n"),
            &["--partial"],
        ),
        (
            "full although NEW has it as partial",
            status.into(),
            format!("{status}Partially-supersedes: D-001\n"),
            &[],
        ),
        (
            "partial although NEW has it as full",
            status.into(),
            format!("{status}Supersedes: D-001\n"),
            &["--partial"],
        ),
        (
            "full although OLD has it as partial",
            format!("{status}Partially-superseded-by: D-002\n"),
            status.into(),
            &[],
        ),
        (
            "partial although OLD has it as full",
            format!("{status}Superseded-by: D-002\n"),
            status.into(),
            &["--partial"],
        ),
        (
            "complete, a reason does not reopen it",
            OLD_DONE.into(),
            NEW_DONE.into(),
            &["--reason", "why"],
        ),
    ];
    for (name, old, new, options) in cases {
        let project = Project::new("", &[(OLD_FILE, &old), (NEW_FILE, &new)]);
        let args = [&["D-002", "D-001"], options].concat();
        let error = refused(&project, &args, 1);
        assert_eq!(error["code"], "already-recorded", "{name}");
    }
}

#[test]
fn a_cycle_is_refused_with_its_path() {
    let status = "Status: in-force\n";
    let direct = format!("{status}Supersedes: D-002\n");
    let partial = format!("{status}Partially-supersedes: D-003\n");
    let third = "Status: draft\nSupersedes: D-002\n";
    type Case<'a> = (&'a str, &'a str, &'a [&'a str], &'a [&'a str]);
    let cases: [Case; 3] = [
        (&direct, "", &[], &["D-002", "D-001", "D-002"]),
        (&direct, "", &["--partial"], &["D-002", "D-001", "D-002"]),
        (&partial, third, &[], &["D-002", "D-001", "D-003", "D-002"]),
    ];
    for (old, third, options, path) in cases {
        let records = [
            (OLD_FILE, old),
            (NEW_FILE, status),
            ("D-003-third.md", third),
        ];
        let project = Project::new("", &records);
        let args = [&["D-002", "D-001"], options].concat();
        let error = refused(&project, &args, 1);
        assert_eq!(error["code"], "cycle");
        assert_eq!(error["path"], json!(path));
    }
}

#[test]
fn wrong_ids_and_reasons_are_refused() {
    let project = Project::new("", &[(OLD_FILE, OLD), (NEW_FILE, NEW)]);
    // (arguments, exit, code, `argument`)
    let cases: [(&[&str], i32, &str, Option<&str>); 9] = [
        (&["D-001", "D-001"], 1, "self-reference", None),
        (&["D-009", "D-001"], 1, "not-found", None),
        (&["D-002", "D-009"], 1, "not-found", None),
        (&["D-008", "D-009"], 1, "not-found", None),
        (&["D-2", "D-001"], 2, "usage", Some("new")),
        (&["D-002", "old"], 2, "usage", Some("old")),
        (
            &["D-002", "D-001", "--reason", " \t "],
            2,
            "usage",
            Some("reason"),
        ),
        (
            &["D-002", "D-001", "--reason", "one\ntwo"],
            2,
            "usage",
            Some("reason"),
        ),
        (
            &["D-002", "D-001", "--reason", ""],
            2,
            "usage",
            Some("reason"),
        ),
    ];
    for (args, exit, code, argument) in cases {
        let error = refused(&project, args, exit);
        assert_eq!(error["code"], code, "{args:?}");
        assert_eq!(error.get("argument"), argument.map(|a| json!(a)).as_ref());
    }
    let text = project.run(&["supersede", "D-001", "D-001"]);
    assert_eq!((text.code, text.stdout.as_str()), (Some(1), ""), "{text:?}");
    assert!(text.stderr.starts_with("error: "), "{text:?}");
}

#[test]
fn an_edit_that_a_code_fence_would_undo_is_refused() {
    let cases: [(&str, &str, &str, &[&str]); 2] = [
        (
            "OLD's first status is fenced, ahead of an editable one",
            "# D-001\n\n```\nStatus: in-force\n```\nStatus: in-force\n",
            NEW,
            &[],
        ),
        (
            "a reason for a link that only a fence has",
            OLD,
            "# D-002\nStatus: in-force\n```\nSupersedes: D-001\n```\n",
            &["--reason", "why"],
        ),
    ];
    for (name, old, new, options) in cases {
        let project = Project::new("", &[(OLD_FILE, old), (NEW_FILE, new)]);
        let args = [&["D-002", "D-001"], options].concat();
        let error = refused(&project, &args, 1);
        assert_eq!(error["code"], "internal", "{name}");
    }
}

#[cfg(unix)]
#[test]
fn a_symlinked_record_stays_a_link_and_permissions_stay() {
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    let project = Project::new("", &[(NEW_FILE, NEW), ("old.txt", OLD)]);
    symlink("old.txt", project.path(&docs(OLD_FILE))).unwrap();
    // Modes that a newly created file does not get.
    let modes = [("old.txt", 0o600), (NEW_FILE, 0o666)];
    for (name, mode) in modes {
        let permissions = fs::Permissions::from_mode(mode);
        fs::set_permissions(project.path(&docs(name)), permissions).unwrap();
    }
    let mut expected = project.snapshot();
    expected.insert(docs("old.txt"), OLD_DONE.into());
    expected.insert(docs(NEW_FILE), NEW_DONE.into());
    project.run(&["supersede", "D-002", "D-001"]).ok();
    assert_eq!(project.snapshot(), expected);
    for (name, mode) in modes {
        let metadata = fs::metadata(project.path(&docs(name))).unwrap();
        assert_eq!(metadata.permissions().mode() & 0o7777, mode, "{name}");
    }
    let shown = project.run(&["show", "D-001", "--json"]).json();
    assert_eq!(shown["status"], "superseded");
    let shown = project.run(&["show", "D-002", "--json"]).json();
    assert_eq!(shown["status"], "in-force");
}

/// NEW's file is staged first; staging OLD's then fails.
#[cfg(unix)]
#[test]
fn when_one_file_cannot_be_written_neither_is_and_nothing_is_left() {
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    let project = Project::new("", &[(NEW_FILE, NEW), ("locked/old.txt", OLD)]);
    symlink("locked/old.txt", project.path(&docs(OLD_FILE))).unwrap();
    let locked = project.path(&docs("locked"));
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();
    // The superuser writes anyway: nothing to test then.
    let writable = fs::write(locked.join("probe"), "").is_ok();
    if !writable {
        let error = refused(&project, &["D-002", "D-001"], 1);
        assert_eq!(error["code"], "internal");
    }
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
}
