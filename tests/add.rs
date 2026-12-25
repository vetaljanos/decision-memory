//! `add` through the built executable. All fixtures are invented.

mod common;

use std::collections::BTreeSet;
use std::fs;

use common::Project;
use serde_json::{Value, json};
use time::{Date, OffsetDateTime};

const BOTH: &str = r#"layouts = ["single-file", "multi-decision"]"#;
const MULTI: &str = r#"layouts = ["multi-decision"]"#;

fn docs(name: &str) -> String {
    format!("docs/decisions/{name}")
}

/// The `Date:` line of a created record. Checks its form, but not which day it names.
fn date_line(project: &Project, name: &str) -> String {
    let text = fs::read_to_string(project.path(&docs(name))).unwrap();
    let line = text.lines().find(|l| l.starts_with("Date: ")).unwrap();
    let form = line.replace(|c: char| c.is_ascii_digit(), "9");
    assert_eq!(form, "Date: 9999-99-99", "{line}");
    line.to_owned()
}

#[test]
fn a_record_is_created_with_the_next_free_id() {
    let records = [("D-004-a.md", "Status: in-force\n")];
    let project = Project::new("", &records);
    let mut expected = project.snapshot();
    let run = project.run(&[
        "add",
        "  Paint the shed  ",
        "--summary",
        "  Green: it is calm  ",
    ]);
    assert_eq!(run.ok(), "D-005 D-005-paint-the-shed.md\n");
    let name = "D-005-paint-the-shed.md";
    let date = date_line(&project, name);
    let text = "# D-005: Paint the shed\n\nSummary: Green: it is calm\nStatus: in-force\n";
    expected.insert(docs(name), format!("{text}{date}\n").into_bytes());
    assert_eq!(project.snapshot(), expected);

    let args = [
        "add",
        "Fence",
        "--summary",
        "Wood",
        "--status",
        "draft",
        "--json",
    ];
    let expected_json = json!({
        "schema_version": 1, "command": "add", "ok": true,
        "id": "D-006", "path": "D-006-fence.md",
    });
    assert_eq!(project.run(&args).json(), expected_json);
    let date = date_line(&project, "D-006-fence.md");
    expected.insert(
        docs("D-006-fence.md"),
        format!("# D-006: Fence\n\nSummary: Wood\nStatus: draft\n{date}\n").into_bytes(),
    );
    assert_eq!(project.snapshot(), expected);
    let shown = project.run(&["show", "D-006", "--json"]).json();
    assert_eq!(shown["status"], "draft");

    let args = ["add", "Gate", "--summary", "Iron", "--status", "in-force"];
    assert_eq!(project.run(&args).ok(), "D-007 D-007-gate.md\n");
    let shown = project.run(&["show", "D-007", "--json"]).json();
    assert_eq!(shown["status"], "in-force");
}

#[test]
fn the_id_counts_both_layouts_and_follows_the_prefix() {
    let cases = [
        ("", "log.md", "## D-020\n", "D-021"),
        (BOTH, "log.md", "## D-030\n", "D-031"),
        (r#"id_prefix = "ADR""#, "ADR-002-a.md", "", "ADR-003"),
        ("", "notes.md", "", "D-001"),
    ];
    for (config, name, text, id) in cases {
        let project = Project::new(config, &[(name, text)]);
        let mut expected = project.snapshot();
        let run = project.run(&["add", "Next", "--summary", "s"]);
        assert_eq!(run.ok(), format!("{id} {id}-next.md\n"));
        let date = date_line(&project, &format!("{id}-next.md"));
        expected.insert(
            docs(&format!("{id}-next.md")),
            format!("# {id}: Next\n\nSummary: s\nStatus: in-force\n{date}\n").into_bytes(),
        );
        assert_eq!(project.snapshot(), expected, "{config}");
    }
}

#[test]
fn the_body_follows_a_blank_line_with_lf_and_one_final_line_end() {
    let lines = "Status: draft\nSupersedes: D-001\n\n## Why\n\n## D-009 planned\nEnd";
    let crlf = lines.replace('\n', "\r\n") + "\r\n\r\n\r\n";
    let cases: [(&str, &str); 6] = [
        ("Text", "Text\n"),
        ("Text\n", "Text\n"),
        ("Text\n\n\n", "Text\n"),
        ("One\r\n\r\nTwo\r\n", "One\n\nTwo\n"),
        ("  indented\n\nlast  ", "  indented\n\nlast  \n"),
        // status, link and heading lines are allowed
        (&crlf, &format!("{lines}\n")),
    ];
    for (body, written) in cases {
        for from_stdin in [false, true] {
            let project = Project::new("", &[("D-001-a.md", "Status: in-force\n")]);
            project.write("body.txt", body);
            let mut expected = project.snapshot();
            let source = if from_stdin { "-" } else { "body.txt" };
            let args = ["add", "Shed", "--summary", "s", "--body", source];
            let run = if from_stdin {
                project.run_with_input(&args, body.as_bytes())
            } else {
                project.run(&args)
            };
            assert_eq!(run.ok(), "D-002 D-002-shed.md\n", "{body:?}");
            let date = date_line(&project, "D-002-shed.md");
            let text =
                format!("# D-002: Shed\n\nSummary: s\nStatus: in-force\n{date}\n\n{written}");
            expected.insert(docs("D-002-shed.md"), text.into_bytes());
            assert_eq!(project.snapshot(), expected, "{body:?} {from_stdin}");
            let shown = project.run(&["show", "D-002", "--json"]).json();
            assert_eq!(shown["own_status"], "in-force");
        }
    }
}

/// Runs `add` in `zone` and checks that the line after `Status:` names the day that `today`
/// gives just before or just after the run, so that midnight may pass in between.
fn dated(zone: &str, today: impl Fn() -> Date) {
    let project = Project::new("", &[]);
    let before = today();
    let run = project.run_in_zone(zone, &["add", "Shed", "--summary", "s"]);
    let after = today();
    assert_eq!(run.ok(), "D-001 D-001-shed.md\n");
    let text = fs::read_to_string(project.path(&docs("D-001-shed.md"))).unwrap();
    let mut lines = text.lines().skip_while(|l| !l.starts_with("Status: "));
    let date = lines.nth(1).unwrap_or_default();
    let days = [before, after].map(|day| format!("Date: {day}"));
    assert!(days.iter().any(|d| d == date), "{zone}: {days:?}\n{text}");
}

#[test]
fn a_new_record_names_the_current_day_after_its_status() {
    dated("UTC0", || {
        // Windows ignores `TZ`. Elsewhere the local offset is not to be had in a test thread.
        #[cfg(windows)]
        let now = OffsetDateTime::now_local().unwrap();
        #[cfg(not(windows))]
        let now = OffsetDateTime::now_utc();
        now.date()
    });
}

/// The two zones are 26 hours apart, so the UTC day is wrong for at least one of them.
#[cfg(unix)]
#[test]
fn the_date_is_the_local_day_not_the_utc_one() {
    // The sign in `TZ` is the reverse of the offset from UTC.
    for (zone, hours) in [("XXX-14", 14), ("XXX12", -12)] {
        let offset = time::UtcOffset::from_hms(hours, 0, 0).unwrap();
        dated(zone, || OffsetDateTime::now_utc().to_offset(offset).date());
    }
}

#[test]
fn the_slug_keeps_letters_and_digits_of_any_script() {
    let a = |n: usize| "a".repeat(n);
    let cases: Vec<(String, String)> = [
        ("Use TOML, not YAML (v2)!", "use-toml-not-yaml-v2"),
        ("  --a__b--  ", "a-b"),
        ("../up\\and/out", "up-and-out"),
        ("Ärger ÜBER Ölfässer", "ärger-über-ölfässer"),
        ("Пример Названия", "пример-названия"),
        ("決定 ٤٢", "決定-٤٢"),
        // decomposed input, composed name
        ("Cafe\u{301}", "caf\u{e9}"),
        ("?!…", "decision"),
    ]
    .map(|(title, slug)| (title.to_owned(), slug.to_owned()))
    .into_iter()
    .chain([
        // exactly 60
        (a(60), a(60)),
        (a(75), a(60)),
        ("ж".repeat(70), "ж".repeat(60)),
        // the word that does not fit is dropped whole
        (format!("{} bbbbbbbbbb", a(55)), a(55)),
        // a word that ends at the cap stays
        (
            format!("{} {} ccc", a(30), "b".repeat(29)),
            format!("{}-{}", a(30), "b".repeat(29)),
        ),
        // no `-` is left at the end
        (format!("{} bbb", a(59)), a(59)),
    ])
    .collect();
    for (title, slug) in cases {
        let project = Project::new("", &[]);
        let name = format!("D-001-{slug}.md");
        let run = project.run(&["add", "--summary", "s", "--", &title]);
        assert_eq!(run.ok(), format!("D-001 {name}\n"), "{title:?}");
        assert!(project.path(&docs(&name)).is_file(), "{title:?}");
    }
}

/// Runs a refused `add` and checks that no entry of the project changed.
fn refused(project: &Project, args: &[&str], input: &[u8], exit: i32) -> Value {
    let before = project.snapshot();
    let args = [&["add", "--json"], args].concat();
    let error = project.run_with_input(&args, input).error(exit, "add");
    assert_eq!(project.snapshot(), before, "{args:?}");
    error
}

#[test]
fn a_wrong_title_summary_status_or_blank_body_is_a_usage_error() {
    let project = Project::new("", &[]);
    project.write("blank.txt", " \r\n\t\n");
    project.write("empty.txt", "");
    // (arguments, standard input, `argument`)
    let cases: [(&[&str], &str, &str); 9] = [
        (&[" \t ", "--summary", "s"], "", "title"),
        (&["", "--summary", "s"], "", "title"),
        (&["one\ntwo", "--summary", "s"], "", "title"),
        (&["t", "--summary", "  "], "", "summary"),
        (&["t", "--summary", "one\r\ntwo"], "", "summary"),
        (&["t", "--summary", "s", "--body", "blank.txt"], "", "body"),
        (&["t", "--summary", "s", "--body", "empty.txt"], "", "body"),
        (&["t", "--summary", "s", "--body", "-"], "\n \n", "body"),
        (&["t", "--summary", "s", "--body", "-"], "", "body"),
    ];
    for (args, input, argument) in cases {
        let error = refused(&project, args, input.as_bytes(), 2);
        assert_eq!(error["code"], "usage", "{args:?}");
        assert_eq!(error["argument"], argument, "{args:?}");
    }
    let cases: [(&[&str], &str); 3] = [
        (&["t"], "--summary"),
        (
            &["t", "--summary", "s", "--status", "superseded"],
            "--status",
        ),
        (&["t", "--summary", "s", "--status", "Draft"], "--status"),
    ];
    for (args, named) in cases {
        let error = refused(&project, args, b"", 2);
        assert_eq!(error["code"], "usage", "{args:?}");
        let message = error["message"].as_str().unwrap();
        assert!(message.contains(named), "{message}");
    }
}

#[test]
fn a_body_that_cannot_be_read_as_utf8_is_refused() {
    let project = Project::new("", &[]);
    project.write("latin1.txt", b"caf\xe9\n");
    fs::create_dir(project.path("folder")).unwrap();
    for body in ["latin1.txt", "missing.txt", "folder", "-"] {
        let args = ["t", "--summary", "s", "--body", body];
        let error = refused(&project, &args, b"\xff\n", 1);
        assert_eq!(error["code"], "encoding", "{body}");
    }
}

#[test]
fn an_id_that_would_be_used_twice_is_refused() {
    type Case<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a str);
    let cases: [Case; 5] = [
        ("", &[("D-001-a.md", "")], "## D-001 again\n"),
        ("", &[("D-001-a.md", "x\n## D-007\n")], "## D-007\r\n"),
        (BOTH, &[("log.md", "## D-002\n")], "Text\n\n## D-002\n"),
        ("", &[("D-001-a.md", ""), ("D-0001-b.md", "")], "Text\n"),
        (BOTH, &[("D-001-a.md", ""), ("log.md", "## D-001\n")], "x\n"),
    ];
    for (config, records, body) in cases {
        let project = Project::new(config, records);
        project.write("body.txt", body);
        let args = ["t", "--summary", "s", "--body", "body.txt"];
        let error = refused(&project, &args, b"", 1);
        assert_eq!(error["code"], "duplicate-id", "{records:?} {body:?}");
    }
}

/// `next-id` counts such an ID as used whatever `layouts` says.
#[test]
fn a_body_heading_of_an_id_used_in_an_unlisted_layout_is_refused() {
    let project = Project::new("", &[("log.md", "## D-002 Kept in the log\n")]);
    assert_eq!(project.run(&["next-id"]).ok(), "D-003\n");
    let args = ["t", "--summary", "s", "--body", "-"];
    let error = refused(&project, &args, b"## D-002\n", 1);
    assert_eq!(error["code"], "duplicate-id");
}

#[test]
fn without_the_single_file_layout_nothing_is_created() {
    let project = Project::new(MULTI, &[("log.md", "## D-001\n")]);
    let error = refused(&project, &["t", "--summary", "s"], b"", 2);
    assert_eq!(error["code"], "layout-disabled");
}

/// A directory is not a record, so it does not take the ID, but it does take the name.
#[test]
fn an_occupied_file_name_is_not_replaced_and_nothing_is_left() {
    let project = Project::new("", &[]);
    fs::create_dir(project.path(&docs("D-001-t.md"))).unwrap();
    let error = refused(&project, &["t", "--summary", "s"], b"", 1);
    assert!(error["code"].is_string());
}

/// A link to a missing file is not a record either.
#[cfg(unix)]
#[test]
fn a_dangling_link_at_the_file_name_is_not_written_through() {
    let project = Project::new("", &[]);
    let link = project.path(&docs("D-001-t.md"));
    std::os::unix::fs::symlink("gone", link).unwrap();
    let error = refused(&project, &["t", "--summary", "s"], b"", 1);
    assert_eq!(error["code"], "exists");
}

#[test]
fn parallel_calls_get_different_consecutive_ids() {
    const CALLS: usize = 16;
    for _round in 0..5 {
        let project = Project::new("", &[]);
        std::thread::scope(|scope| {
            let calls: Vec<_> = (0..CALLS)
                .map(|n| {
                    let project = &project;
                    scope.spawn(move || {
                        let title = format!("call {n}");
                        project.run(&["add", &title, "--summary", "s"])
                    })
                })
                .collect();
            let ids: BTreeSet<String> = calls
                .into_iter()
                .map(|call| {
                    let run = call.join().unwrap();
                    run.ok().split(' ').next().unwrap().to_owned()
                })
                .collect();
            let expected: BTreeSet<String> = (1..=CALLS).map(|n| format!("D-{n:03}")).collect();
            assert_eq!(ids, expected);
        });
        // The config, the two directories above the records, and one file per call.
        assert_eq!(project.snapshot().len(), 3 + CALLS);
    }
}

// --- language ---

const EN: &str = r#"language = "en""#;
const RU: &str = r#"language = "ru""#;

/// Runs `add` with `body` on standard input in a new project with `config`, and checks that it
/// creates the record.
fn accepted(config: &str, title: &str, summary: &str, body: &str) {
    let project = Project::new(config, &[]);
    let args = ["add", "--summary", summary, "--body", "-", "--", title];
    let run = project.run_with_input(&args, body.as_bytes());
    let label = format!("{config} {title:?} {summary:?} {body:?}: {run:?}");
    assert_eq!(run.code, Some(0), "{label}");
    assert!(run.stdout.starts_with("D-001 "), "{label}");
}

/// Like `accepted`, for a refusal for the language: its whole error object, with nothing written.
fn wrong_language(config: &str, title: &str, summary: &str, body: &str) -> Value {
    let project = Project::new(config, &[]);
    let args = ["--summary", summary, "--body", "-", "--", title];
    let error = refused(&project, &args, body.as_bytes(), 1);
    assert_eq!(error["code"], "language", "{title:?} {summary:?} {body:?}");
    error
}

/// The place, the excerpt and the advice that every refusal for the language names.
fn assert_explains(error: &Value, place: &str, excerpt: &str) {
    let message = error["message"].as_str().unwrap();
    assert!(message.starts_with(place), "{message}");
    for part in [excerpt, "translate", "`backticks`"] {
        assert!(message.contains(part), "{part}: {message}");
    }
    assert!(message.ends_with("nothing written"), "{message}");
}

#[test]
fn without_a_language_russian_text_is_accepted() {
    accepted("", "Сарай", "Красить зелёным", "Так спокойнее.\n");
}

#[test]
fn an_english_store_refuses_one_cyrillic_letter_and_names_the_place() {
    // Title, summary, body, `part`, start of the message, excerpt.
    let cases = [
        ("Shed ж", "s", "b", "title", "the title", "\"ж\""),
        ("Сарай", "s", "b", "title", "the title", "\"Сарай\""),
        (
            "t",
            "Paint it зелёным now",
            "b",
            "summary",
            "the summary",
            "\"зелёным now\"",
        ),
        ("t", "s", "Say ж.\n", "body", "line 1 of the body", "\"ж.\""),
    ];
    for (title, summary, body, part, place, excerpt) in cases {
        let error = wrong_language(EN, title, summary, body);
        assert_eq!(error["part"], part);
        assert_explains(&error, place, excerpt);
        let line = (part == "body").then_some(1);
        assert_eq!(error.get("line").and_then(Value::as_u64), line, "{error}");
    }
}

#[test]
fn an_english_store_counts_the_lines_of_the_body() {
    // Body and the line of its first Cyrillic letter outside code.
    let cases = [
        ("one\ntwo\n\nfour слово\nfive слово\n", 4),
        ("one\r\ntwo\r\n\r\nслово\r\n", 4),
        ("\n\nслово\n", 3),
        ("```\nслово\n```\nслово\n", 4),
        ("~~~\r\nслово\r\n~~~\r\n\r\nслово\r\n", 5),
        ("````\n```\nслово\n````\nслово\n", 5),
        ("- ```\n  code\n  ```\nслово\n", 4),
        ("> ```\n> code\n\nслово\n", 4),
        ("a `span\nover lines` then\nслово\n", 3),
        // A span that is not closed hides nothing, and one does not go past a blank line.
        ("a ` слово\n", 1),
        ("a `` слово `\n", 1),
        ("a `one\n\nслово` b\n", 3),
        ("a ` b\n- слово ` c\n", 2),
        // a decomposed `й`
        ("the \u{438}\u{306}\n", 1),
    ];
    for (body, line) in cases {
        let error = wrong_language(EN, "t", "s", body);
        assert_eq!(error["part"], "body", "{body:?}");
        assert_eq!(error["line"], line, "{body:?}");
    }

    let project = Project::new(EN, &[]);
    project.write("body.txt", "one\r\nслово\r\n");
    let args = ["t", "--summary", "s", "--body", "body.txt"];
    let error = refused(&project, &args, b"", 1);
    assert_eq!(
        (&error["code"], &error["line"]),
        (&json!("language"), &json!(2))
    );
    let run = project.run(&["add", "Сарай", "--summary", "s"]);
    assert_eq!((run.code, run.stdout.as_str()), (Some(1), ""), "{run:?}");
    assert!(run.stderr.ends_with("nothing written\n"), "{run:?}");
}

#[test]
fn an_english_store_does_not_check_code() {
    accepted(
        EN,
        "Keep `Сарай`",
        "The button says `Открыть`",
        "See `Открыть`.\n",
    );
    let bodies = [
        "``a ` слово``\n",
        "```\nслово\n```\n",
        "```text\nслово\n```\n",
        "~~~ `x`\nслово\n~~~\n",
        "````\n```\nслово\n````\n",
        "```\r\nслово\r\n```\r\n",
        "```\n> ```\nслово\n```\n",
        "- item\n\n  ```\n  слово\n  ```\n",
        "1. ```\n   слово\n   ```\n",
        "> ```\n> слово\n> ```\n",
        ">~~~\n>слово\n>~~~\n",
        "- > ```\n  > слово\n  > ```\n",
    ];
    for body in bodies {
        accepted(EN, "t", "s", body);
    }
}

#[test]
fn an_excerpt_of_a_long_line_is_cut_between_characters() {
    let ef = |n: usize| "ф".repeat(n);
    let emoji = |n: usize| "\u{1f642}".repeat(n);
    let cases = [
        (format!("ab {}", ef(100)), format!("\"{}…\"", ef(60))),
        (ef(60), format!("\"{}\"", ef(60))),
        (
            format!("{}ж{}", emoji(25), emoji(80)),
            format!("\"{}ж{}…\"", emoji(20), emoji(39)),
        ),
        (
            format!(
                "{}\u{438}\u{306}{}",
                "x ".repeat(50),
                "\u{438}\u{306}".repeat(50)
            ),
            format!("\"{}…\"", "\u{438}\u{306}".repeat(30)),
        ),
    ];
    for (body, excerpt) in cases {
        let error = wrong_language(EN, "t", "s", &body);
        assert_explains(&error, "line 1 of the body", &excerpt);
    }
}

#[test]
fn a_russian_store_accepts_english_terms_and_text_in_code_only() {
    accepted(
        RU,
        "Use TOML",
        "Храним config в TOML",
        "Без YAML: `serde` проще.\n",
    );
    accepted(RU, "Сарай", "`cargo build`", "```\nmake all\n```\n");
    accepted(RU, "t", "`make`", "`make`\n");
}

#[test]
fn a_russian_store_refuses_an_all_english_summary_or_body() {
    let cases = [
        (
            "Paint it green",
            "Так надо.\n",
            "summary",
            "the summary",
            "\"Paint it green\"",
        ),
        (
            "Красить",
            "It is calm.\n",
            "body",
            "line 1 of the body",
            "\"It is calm.\"",
        ),
        (
            "Красить",
            "`код`\n\nIt is calm.\n",
            "body",
            "line 3 of the body",
            "\"It is calm.\"",
        ),
        (
            "`код` only this",
            "Так.\n",
            "summary",
            "the summary",
            "\"only this\"",
        ),
    ];
    for (summary, body, part, place, excerpt) in cases {
        let error = wrong_language(RU, "Shed", summary, body);
        assert_eq!(error["part"], part, "{summary:?} {body:?}");
        assert_explains(&error, place, excerpt);
        assert!(error["message"].as_str().unwrap().contains("Russian"));
    }
}

#[test]
fn an_english_store_lets_no_cyrillic_outside_code_through() {
    let bodies = [
        // text after a closed fence
        "- > ```\n  > code\n  > ```\n\nслово\n",
        // a fence in a list ends with its item
        "- ```\n  code\n\nслово\n",
        "- ```\n  code\n- слово\n",
        // indented code is no fence
        "Text.\n\n    ```\n\nслово\n",
        // a span does not leave its heading, quote, table row or paragraph
        "## A ` b\nслово `\n",
        "a ` b\n> слово ` c\n",
        "| a ` |\n|---|\n| слово ` |\n",
        "a ` b\n***\nслово ` c\n",
        // escaped backticks open no span
        "a \\` слово \\` b\n",
        // a fence mark in a comment opens none
        "<!--\n```\n-->\nслово\n",
    ];
    let through: Vec<&str> = bodies
        .into_iter()
        .filter(|body| {
            let project = Project::new(EN, &[]);
            let args = ["add", "t", "--summary", "s", "--body", "-"];
            project.run_with_input(&args, body.as_bytes()).code != Some(1)
        })
        .collect();
    assert!(through.is_empty(), "not refused: {through:#?}");
}

#[test]
fn an_english_store_checks_an_indented_code_block() {
    let error = wrong_language(EN, "t", "s", "Text.\n\n    слово\n");
    assert_eq!(error["line"], 3);
}

#[test]
fn an_english_store_checks_a_span_over_lines_and_a_fence_that_is_not_closed() {
    // Body and the line of its first Cyrillic letter.
    let cases = [
        ("a `span\nслово` b\n", 2),
        ("```\nслово, never closed\n", 2),
        // the fence left open in the list does not end at the later one
        ("- ```\n  code\n\nслово\n\n```\nmake\n```\n", 4),
    ];
    for (body, line) in cases {
        let error = wrong_language(EN, "t", "s", body);
        assert_eq!(error["part"], "body", "{body:?}");
        assert_eq!(error["line"], line, "{body:?}");
    }
}
