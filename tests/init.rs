//! `init` through the built executable. All fixtures are invented.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use common::{Project, Run, run_in};
use serde_json::{Value, json};

const CONFIG: &str = "decision-memory.toml";
const DEFAULT_CONFIG: &str = "decision_dir = \"docs/decisions\"\nid_prefix = \"D\"\n";
const KEEP: &str = "docs/decisions/.gitkeep";
const START: &str = "<!-- decision-memory:start -->";
const END: &str = "<!-- decision-memory:end -->";
const STALE: &str = "<!-- decision-memory:start -->\nstale\n<!-- decision-memory:end -->";

/// The block of the default project, without its final line end. Its wording is asserted in one
/// test only; the others compare with what a fresh project gets.
fn block() -> String {
    let project = Project::empty();
    project.run(&["init"]).ok();
    let mut text = read(&project, "AGENTS.md");
    assert_eq!(text.pop(), Some('\n'));
    assert!(text.starts_with(START) && text.ends_with(END), "{text}");
    text
}

fn read(project: &Project, path: &str) -> String {
    String::from_utf8(fs::read(project.path(path)).unwrap()).unwrap()
}

fn project(files: &[(&str, &str)]) -> Project {
    let project = Project::empty();
    for (path, text) in files {
        project.write(path, text);
    }
    project
}

fn assert_same_place(shown: &str, dir: &Path) {
    assert_eq!(
        fs::canonicalize(shown).unwrap(),
        fs::canonicalize(dir).unwrap()
    );
}

/// `path action` of every file of a successful `--json` run, sorted.
fn actions(run: &Run) -> Vec<String> {
    let data = run.json();
    let files = data["files"].as_array().unwrap().iter();
    let mut actions: Vec<String> = files
        .map(|file| {
            let (path, action) = (&file["path"], &file["action"]);
            format!("{} {}", path.as_str().unwrap(), action.as_str().unwrap())
        })
        .collect();
    actions.sort();
    actions
}

/// Runs `init` in `dir` of the project again: every file is `unchanged` and no byte differs.
fn assert_settled(project: &Project, dir: &Path, label: &str) {
    let before = project.snapshot();
    let second = actions(&run_in(dir, &["--json", "init"]));
    assert!(
        second.iter().all(|a| a.ends_with(" unchanged")),
        "{label}: {second:?}"
    );
    assert_eq!(project.snapshot(), before, "{label}");
}

fn entries(list: &[(&str, &str)]) -> BTreeMap<String, Vec<u8>> {
    list.iter()
        .map(|(path, content)| (path.to_string(), content.as_bytes().to_vec()))
        .collect()
}

#[test]
fn sets_up_an_empty_directory() {
    const BLOCK: &str = r#"<!-- decision-memory:start -->
<!-- `decision-memory init` rewrites this block. Write your own text outside it. -->
## Decision memory

This project keeps its decisions as Markdown records in `docs/decisions` and finds them with the `decision-memory` command.

- Before you start a task, and when a request or a plan may contradict an earlier decision, run `decision-memory search <key terms>`. Read a relevant record in full with `decision-memory show D-NNN`. Follow records that are `in-force`; a `superseded` one names its successor, and a `partially superseded` one still holds where its successor does not replace it.
- When the user makes a decision that should last, record it: `decision-memory add "<title>" --summary "<the rule in one line>" --body -`, with the user's own words, the rule and its reason on standard input. Record only what the user decided, not your own assumptions.
- When a new decision replaces an old one, add the new one first, then run `decision-memory supersede <new ID> <old ID>` (`--partial` if a part of the old one stays valid). Do not edit IDs, `Status:` lines or links by hand.
- If the command is not installed, search the records with your normal tools and tell the user.
<!-- decision-memory:end -->
"#;
    let project = Project::empty();
    let run = project.run(&["init"]);
    let (first, rest) = run.ok().split_once('\n').unwrap();
    assert_same_place(
        first.strip_prefix("Decision memory is set up in ").unwrap(),
        &project.0,
    );
    assert_eq!(
        rest,
        "  created decision-memory.toml\n  created docs/decisions/.gitkeep\n  \
         created AGENTS.md\n  created CLAUDE.md\n"
    );
    let expected = entries(&[
        ("AGENTS.md", BLOCK),
        ("CLAUDE.md", "@AGENTS.md\n"),
        (CONFIG, DEFAULT_CONFIG),
        ("docs", "<dir>"),
        ("docs/decisions", "<dir>"),
        (KEEP, ""),
    ]);
    assert_eq!(project.snapshot(), expected);

    let data = project.run(&["--json", "init"]).json();
    let root = data["root"].as_str().unwrap();
    assert_same_place(root, &project.0);
    let unchanged = |path: &str| json!({"path": path, "action": "unchanged"});
    let files: Vec<Value> = [CONFIG, KEEP, "AGENTS.md", "CLAUDE.md"]
        .map(unchanged)
        .into();
    assert_eq!(
        data,
        json!({"schema_version": 1, "command": "init", "ok": true,
               "root": root, "files": files, "notes": []})
    );
    assert_eq!(project.snapshot(), expected);
}

#[test]
fn options_shape_the_new_project() {
    let default = block();
    // Options, stored directory, prefix, path of `.gitkeep`.
    let cases: [(&[&str], &str, &str, Option<&str>); 5] = [
        (&["--dir", "notes"], "notes", "D", Some("notes/.gitkeep")),
        (&["--prefix", "Ab9"], "docs/decisions", "Ab9", Some(KEEP)),
        (
            &["--dir", "a/./x/../b/", "--prefix", "Abcdefghij123456"],
            "a/b",
            "Abcdefghij123456",
            Some("a/b/.gitkeep"),
        ),
        (
            &["--dir", "x/../y", "--prefix", "q"],
            "y",
            "q",
            Some("y/.gitkeep"),
        ),
        // The root holds the config, which is a visible file.
        (&["--dir", "."], ".", "D", None),
    ];
    for (options, dir, prefix, keep) in cases {
        let project = Project::empty();
        let run = project.run(&[&["--json", "init"], options].concat());
        let mut expected = vec![
            "AGENTS.md created".to_owned(),
            "CLAUDE.md created".to_owned(),
            format!("{CONFIG} created"),
        ];
        expected.extend(keep.map(|keep| format!("{keep} created")));
        expected.sort();
        assert_eq!(actions(&run), expected, "{options:?}");
        let config = format!("decision_dir = \"{dir}\"\nid_prefix = \"{prefix}\"\n");
        assert_eq!(read(&project, CONFIG), config, "{options:?}");
        let block = default
            .replace("`docs/decisions`", &format!("`{dir}`"))
            .replace("D-NNN", &format!("{prefix}-NNN"));
        assert_eq!(read(&project, "AGENTS.md"), block + "\n", "{options:?}");
        if let Some(keep) = keep {
            assert_eq!(read(&project, keep), "", "{options:?}");
        }
        assert!(
            !project.path(".gitkeep").exists(),
            "{options:?}: no .gitkeep in the root"
        );
        assert_eq!(
            project.run(&["next-id"]).ok(),
            format!("{prefix}-001\n"),
            "{options:?}"
        );
        assert_settled(&project, &project.0, dir);
    }
}

struct Refusal {
    name: &'static str,
    files: &'static [(&'static str, &'static str)],
    /// Where to run, relative to the root; empty for the root itself.
    cwd: &'static str,
    args: &'static [&'static str],
    exit: i32,
    code: &'static str,
    /// The member of the error object that names the offender, and its value; a `file` value is the
    /// end of the path.
    field: (&'static str, &'static str),
}

fn refused(case: &Refusal) {
    let name = case.name;
    let project = project(case.files);
    fs::create_dir_all(project.path("sub")).unwrap();
    let before = project.snapshot();
    let dir = if case.cwd.is_empty() {
        project.0.clone()
    } else {
        project.path(case.cwd)
    };
    let run = run_in(&dir, &[&["--json", "init"], case.args].concat());
    let error = run.error(case.exit, "init");
    assert_eq!(error["code"], case.code, "{name}: {run:?}");
    let (key, value) = case.field;
    let found = error[key]
        .as_str()
        .unwrap_or_else(|| panic!("{name}: {run:?}"));
    if key == "file" {
        assert!(found.ends_with(&format!("/{value}")), "{name}: {run:?}");
    } else {
        assert_eq!(found, value, "{name}: {run:?}");
    }
    assert_eq!(project.snapshot(), before, "{name}");
}

#[test]
fn refuses_bad_arguments() {
    let absolute = std::env::temp_dir().join("decision-memory-nowhere");
    let absolute = absolute.to_str().unwrap();
    let project = Project::empty();
    let run = project.run(&["--json", "init", "--dir", absolute]);
    assert_eq!(run.error(2, "init")["argument"], "dir");
    assert_eq!(project.snapshot(), BTreeMap::new());

    let usage = |name, args, argument| Refusal {
        name,
        files: &[],
        cwd: "",
        args,
        exit: 2,
        code: "usage",
        field: ("argument", argument),
    };
    let cases = [
        usage("rooted", &["--dir", "/decisions"], "dir"),
        usage("parent", &["--dir", ".."], "dir"),
        usage("leaves", &["--dir", "../other"], "dir"),
        usage("leaves later", &["--dir", "docs/../../other"], "dir"),
        usage("empty dir", &["--dir", ""], "dir"),
        usage("empty prefix", &["--prefix", ""], "prefix"),
        usage("digit first", &["--prefix", "1A"], "prefix"),
        usage("hyphen", &["--prefix", "A-B"], "prefix"),
        usage("not ascii", &["--prefix", "Ä"], "prefix"),
        usage("17 long", &["--prefix", "Abcdefghij1234567"], "prefix"),
        usage("config", &["--config", CONFIG], "config"),
        Refusal {
            files: &[(CONFIG, "")],
            ..usage("existing config", &["--config", CONFIG], "config")
        },
    ];
    cases.iter().for_each(refused);
}

#[test]
fn refuses_options_that_differ_from_the_config() {
    const FILES: &[(&str, &str)] = &[(CONFIG, "decision_dir = \"notes\"\nid_prefix = \"R\"\n")];
    let differs = |name, cwd, args| Refusal {
        name,
        files: FILES,
        cwd,
        args,
        exit: 1,
        code: "already-configured",
        field: ("file", CONFIG),
    };
    let cases = [
        differs("dir", "", &["--dir", "other"]),
        differs("prefix", "", &["--prefix", "D"]),
        differs("case of prefix", "", &["--prefix", "r"]),
        differs("one of two", "", &["--dir", "notes", "--prefix", "D"]),
        // DIR is relative to the current directory, so this names `sub/notes`.
        differs("relative to sub", "sub", &["--dir", "notes"]),
    ];
    cases.iter().for_each(refused);
}

#[test]
fn refuses_damaged_blocks_open_fences_and_other_encodings() {
    let bad = |name, files, code, file| Refusal {
        name,
        files,
        cwd: "",
        args: &[],
        exit: 1,
        code,
        field: ("file", file),
    };
    let damaged = |name, files| bad(name, files, "damaged-block", "AGENTS.md");
    let cases = [
        damaged(
            "start only",
            &[("AGENTS.md", "a\n<!-- decision-memory:start -->\nb\n")],
        ),
        damaged(
            "end only",
            &[("AGENTS.md", "<!-- decision-memory:end -->\n")],
        ),
        damaged(
            "wrong order",
            &[(
                "AGENTS.md",
                "<!-- decision-memory:end -->\n<!-- decision-memory:start -->\n",
            )],
        ),
        damaged(
            "two blocks",
            &[(
                "AGENTS.md",
                "<!-- decision-memory:start -->\n<!-- decision-memory:end -->\n\
                 <!-- decision-memory:start -->\n<!-- decision-memory:end -->\n",
            )],
        ),
        damaged(
            "two starts",
            &[(
                "AGENTS.md",
                "<!-- decision-memory:start -->\n<!-- decision-memory:start -->\n\
                 <!-- decision-memory:end -->\n",
            )],
        ),
        bad(
            "open fence",
            &[("AGENTS.md", "text\n\n```sh\nmake\n")],
            "open-fence",
            "AGENTS.md",
        ),
        bad(
            "open tilde fence",
            &[("AGENTS.md", "~~~~\n~~~\n")],
            "open-fence",
            "AGENTS.md",
        ),
        // The later file is refused: AGENTS.md, the config and the directory are not written.
        bad(
            "damaged CLAUDE.md",
            &[("CLAUDE.md", "<!-- decision-memory:start -->\n")],
            "damaged-block",
            "CLAUDE.md",
        ),
        bad(
            "open fence in .claude",
            &[("AGENTS.md", "keep\n"), (".claude/CLAUDE.md", "```\n")],
            "open-fence",
            ".claude/CLAUDE.md",
        ),
        bad(
            "damaged with a config and no directory",
            &[
                (CONFIG, ""),
                ("CLAUDE.md", "<!-- decision-memory:end -->\n"),
            ],
            "damaged-block",
            "CLAUDE.md",
        ),
    ];
    cases.iter().for_each(refused);

    for path in ["AGENTS.md", "CLAUDE.md", ".claude/CLAUDE.md"] {
        let project = Project::empty();
        project.write(path, b"caf\xe9\n");
        let before = project.snapshot();
        let error = project.run(&["--json", "init"]).error(1, "init");
        assert_eq!(error["code"], "encoding", "{path}");
        let file = error["file"].as_str().unwrap();
        assert!(file.ends_with(&format!("/{path}")), "{path}: {file}");
        assert_eq!(project.snapshot(), before, "{path}");
    }
}

#[test]
fn uses_an_existing_config_without_changing_it() {
    // Comments, order and line ends of the config are the user's.
    let config = "# mine\r\nid_prefix = 'R'\r\ndecision_dir = \"./notes/all\"\r\n";
    let cases: [(&str, &[&str]); 5] = [
        ("", &[]),
        ("", &["--dir", "notes/all", "--prefix", "R"]),
        ("sub", &[]),
        ("sub", &["--dir", "../notes/all"]),
        (
            "sub/deeper",
            &["--dir", "../../notes/./all/", "--prefix", "R"],
        ),
    ];
    for (cwd, options) in cases {
        let label = format!("{cwd:?} {options:?}");
        let project = project(&[(CONFIG, config)]);
        fs::create_dir_all(project.path("sub/deeper")).unwrap();
        let dir = if cwd.is_empty() {
            project.0.clone()
        } else {
            project.path(cwd)
        };
        let before = project.snapshot();
        let run = run_in(&dir, &[&["--json", "init"], options].concat());
        assert_eq!(
            actions(&run),
            [
                "AGENTS.md created",
                "CLAUDE.md created",
                "decision-memory.toml unchanged",
                "notes/all/.gitkeep created",
            ],
            "{label}"
        );
        assert_same_place(run.json()["root"].as_str().unwrap(), &project.0);
        let mut after = project.snapshot();
        let agents = read(&project, "AGENTS.md");
        assert!(agents.contains("`notes/all`"), "{label}: {agents}");
        assert!(agents.contains("R-NNN"), "{label}: {agents}");
        assert!(!agents.contains("D-NNN"), "{label}: {agents}");
        for new in [
            "AGENTS.md",
            "CLAUDE.md",
            "notes",
            "notes/all",
            "notes/all/.gitkeep",
        ] {
            assert!(after.remove(new).is_some(), "{label}: {new}");
        }
        assert_eq!(after, before, "{label}");
        assert_settled(&project, &dir, &label);
    }
}

#[test]
fn keeps_a_directory_without_visible_files() {
    let cases: [(&str, &[&str], bool); 6] = [
        ("empty", &[], true),
        ("hidden file", &[".DS_Store"], true),
        (
            "only hidden ones deeper",
            &["a/.hidden", ".cache/visible.md"],
            true,
        ),
        ("record", &["D-001-x.md"], false),
        ("any visible file", &["image.png"], false),
        ("visible file deeper", &["a/b/note.txt"], false),
    ];
    // Whether the config exists already does not matter.
    for configured in [false, true] {
        for (name, files, keep) in cases {
            let label = format!("{name}, configured {configured}");
            let project = Project::empty();
            if configured {
                project.write(CONFIG, DEFAULT_CONFIG);
            }
            fs::create_dir_all(project.path("docs/decisions")).unwrap();
            for file in files {
                project.write(&format!("docs/decisions/{file}"), "content\n");
            }
            let mut expected = project.snapshot();
            let actions = actions(&project.run(&["--json", "init"]));
            let listed = actions.contains(&format!("{KEEP} created"));
            assert_eq!(listed, keep, "{label}: {actions:?}");
            let mut after = project.snapshot();
            for path in ["AGENTS.md", "CLAUDE.md", CONFIG] {
                let content = after.remove(path).unwrap();
                expected.remove(path);
                assert!(!content.is_empty(), "{label}");
            }
            if keep {
                expected.insert(KEEP.to_owned(), Vec::new());
            }
            assert_eq!(after, expected, "{label}");
            assert_settled(&project, &project.0, &label);
        }
    }

    // An existing `.gitkeep` stays as it is.
    let project = project(&[(KEEP, "mine\n")]);
    let actions = actions(&project.run(&["--json", "init"]));
    assert!(
        actions.contains(&format!("{KEEP} unchanged")),
        "{actions:?}"
    );
    assert_eq!(read(&project, KEEP), "mine\n");
}

#[test]
fn appends_the_block_after_one_blank_line() {
    let block = block();
    let crlf = block.replace('\n', "\r\n");
    // The present text, and what comes between it and the block.
    let cases: [(&str, &str); 14] = [
        ("", ""),
        ("# Rules\n", "\n"),
        ("# Rules", "\n\n"),
        ("# Rules\n\n", ""),
        ("# Rules\n\n\n", ""),
        ("# Rules\r\n\r\nMore.\r\n", "\r\n"),
        ("# Rules\r\nMore.", "\r\n\r\n"),
        ("\u{feff}# Rules\n", "\n"),
        // Markers that are shown as code are none.
        ("```\n<!-- decision-memory:start -->\n```\n", "\n"),
        ("~~~md\n<!-- decision-memory:end -->\n~~~\n", "\n"),
        (
            "````\n```\n<!-- decision-memory:start -->\n```\n````\n",
            "\n",
        ),
        (
            "- item:\n\n  ```\n  <!-- decision-memory:start -->\n  <!-- decision-memory:end -->\n  ```\n",
            "\n",
        ),
        ("> ```\n> <!-- decision-memory:end -->\n> ```\n", "\n"),
        ("Text.\n\n    <!-- decision-memory:start -->\n", "\n"),
    ];
    for (old, between) in cases {
        let project = project(&[("AGENTS.md", old)]);
        let run = project.run(&["--json", "init"]);
        assert!(
            actions(&run).contains(&"AGENTS.md updated".to_owned()),
            "{old:?}: {run:?}"
        );
        let (block, end) = if old.contains("\r\n") {
            (&crlf, "\r\n")
        } else {
            (&block, "\n")
        };
        let expected = format!("{old}{between}{block}{end}");
        assert_eq!(read(&project, "AGENTS.md"), expected, "{old:?}");
        assert_settled(&project, &project.0, old);
    }
}

#[test]
fn replaces_the_block_in_place() {
    let block = block();
    let crlf = block.replace('\n', "\r\n");
    // What stands before and after the block.
    let cases: [(&str, &str); 7] = [
        ("", ""),
        ("", "\n"),
        ("# Before\n", "\nAfter, no blank line.\n\n\n"),
        ("\u{feff}# Before \t\n\n\n", "\n## After  \nno final end"),
        ("# Before\r\n\r\n", "\r\n\r\nAfter\r\n"),
        ("```\n<!-- decision-memory:start -->\n```\n\n", "\n"),
        // An open fence below does not matter when nothing is appended.
        ("", "\n\n```\nopen\n"),
    ];
    for (before, after) in cases {
        let label = format!("{before:?} {after:?}");
        let windows = before.contains('\r');
        let stale = if windows {
            STALE.replace('\n', "\r\n")
        } else {
            STALE.to_owned()
        };
        let project = project(&[("AGENTS.md", &format!("{before}{stale}{after}"))]);
        let run = project.run(&["--json", "init"]);
        assert!(
            actions(&run).contains(&"AGENTS.md updated".to_owned()),
            "{label}: {run:?}"
        );
        let block = if windows { &crlf } else { &block };
        let expected = format!("{before}{block}{after}");
        assert_eq!(read(&project, "AGENTS.md"), expected, "{label}");
        assert_settled(&project, &project.0, &label);
    }
}

#[test]
fn leaves_claude_files_that_give_agents_md_to_claude() {
    let cases: [&[(&str, &str)]; 10] = [
        &[("CLAUDE.md", "@AGENTS.md\n")],
        &[("CLAUDE.md", "@./AGENTS.md")],
        &[("CLAUDE.md", "# Claude\r\n\r\nRead @AGENTS.md first.\r\n")],
        &[("CLAUDE.md", "\u{feff}@AGENTS.md\n")],
        &[("CLAUDE.md", "a `b` <!-- c --> @AGENTS.md\n")],
        &[("CLAUDE.md", "```\ncode\n```\n@AGENTS.md\n")],
        // An indented line that goes on a paragraph is no code.
        &[("CLAUDE.md", "See\n    @AGENTS.md\n")],
        &[(".claude/CLAUDE.md", "@../AGENTS.md\n")],
        &[
            ("CLAUDE.md", "own\n"),
            (".claude/CLAUDE.md", "@../AGENTS.md\n"),
        ],
        &[
            ("CLAUDE.md", "@AGENTS.md\n"),
            (".claude/CLAUDE.md", "own\n"),
        ],
    ];
    for files in cases {
        let label = format!("{files:?}");
        let project = project(files);
        let actions = actions(&project.run(&["--json", "init"]));
        let claude: Vec<&String> = actions.iter().filter(|a| a.contains("CLAUDE")).collect();
        assert!(
            claude.iter().all(|a| a.ends_with(" unchanged")),
            "{label}: {actions:?}"
        );
        for (path, text) in files {
            assert_eq!(read(&project, path), *text, "{label}");
        }
        let has_root_file = files.iter().any(|(path, _)| *path == "CLAUDE.md");
        assert_eq!(project.path("CLAUDE.md").exists(), has_root_file, "{label}");
        assert!(read(&project, "AGENTS.md").starts_with(START), "{label}");
        assert_settled(&project, &project.0, &label);
    }
}

#[test]
fn puts_the_block_into_the_first_claude_file_without_an_import() {
    let block = block();
    let texts = [
        "# Claude\n",
        "<!-- @AGENTS.md -->\n",
        "<!--\n@AGENTS.md\n-->\n",
        "Text <!-- @AGENTS.md --> text\n",
        "```\n@AGENTS.md\n```\n",
        "~~~\n@AGENTS.md\n~~~\n",
        "- item\n\n  ```\n  @AGENTS.md\n  ```\n",
        "Write `@AGENTS.md` to import.\n",
        "Write `` a ` @AGENTS.md `` to import.\n",
        "A span `over\n@AGENTS.md\nlines`.\n",
        "Text.\n\n    @AGENTS.md\n",
        "# Title\n\t@AGENTS.md\n",
        "mail@AGENTS.md @AGENTS.mdx @AGENTS.md, @docs/AGENTS.md\n",
        // The form of the other directory.
        "@../AGENTS.md\n",
    ];
    let root = texts.map(|text| ("CLAUDE.md", text));
    let inner = ["own\n", "@AGENTS.md\n", "@./AGENTS.md\n"].map(|t| (".claude/CLAUDE.md", t));
    for (path, old) in root.into_iter().chain(inner) {
        let label = format!("{path} {old:?}");
        let project = project(&[(path, old)]);
        let actions = actions(&project.run(&["--json", "init"]));
        assert!(
            actions.contains(&format!("{path} updated")),
            "{label}: {actions:?}"
        );
        assert_eq!(read(&project, path), format!("{old}\n{block}\n"), "{label}");
        let has_root_file = path == "CLAUDE.md";
        assert_eq!(project.path("CLAUDE.md").exists(), has_root_file, "{label}");
        assert_settled(&project, &project.0, &label);
    }

    // With both files only the first one takes it.
    let project = project(&[("CLAUDE.md", "one\n"), (".claude/CLAUDE.md", "two\n")]);
    project.run(&["init"]).ok();
    assert_eq!(read(&project, "CLAUDE.md"), format!("one\n\n{block}\n"));
    assert_eq!(read(&project, ".claude/CLAUDE.md"), "two\n");
}

#[test]
fn does_not_count_an_import_in_indented_code_of_a_quote_or_list() {
    let block = block();
    for old in [">     @AGENTS.md\n", "- item\n\n-     @AGENTS.md\n"] {
        let project = project(&[("CLAUDE.md", old)]);
        project.run(&["init"]).ok();
        let expected = format!("{old}\n{block}\n");
        assert_eq!(read(&project, "CLAUDE.md"), expected, "{old:?}");
    }
}

#[test]
fn names_an_override_file_without_editing_it() {
    let project = project(&[("AGENTS.override.md", "override\n")]);
    let run = project.run(&["init"]);
    let notes: Vec<&str> = run
        .ok()
        .lines()
        .filter(|l| l.starts_with("Note: "))
        .collect();
    assert_eq!(notes.len(), 1, "{run:?}");
    assert!(notes[0].contains("AGENTS.override.md"), "{run:?}");
    let data = project.run(&["--json", "init"]).json();
    assert_eq!(data["notes"], json!([&notes[0]["Note: ".len()..]]));
    assert_eq!(read(&project, "AGENTS.override.md"), "override\n");
    assert!(read(&project, "AGENTS.md").starts_with(START));
}

#[test]
fn does_not_tell_to_use_add_without_single_file_records() {
    // `layouts`, and whether it has single-file records.
    let cases = [
        (r#"["multi-decision"]"#, false),
        (r#"["multi-decision", "single-file"]"#, true),
    ];
    for (layouts, single) in cases {
        let project = project(&[(CONFIG, &format!("layouts = {layouts}\n"))]);
        project.run(&["init"]).ok();
        let block = read(&project, "AGENTS.md");
        for command in ["search", "show", "supersede"] {
            let command = format!("`decision-memory {command} ");
            assert!(block.contains(&command), "{layouts}: {block}");
        }
        let add = block.contains("decision-memory add");
        assert_eq!(add, single, "{layouts}: {block}");
        let next_id = block.contains("`decision-memory next-id`");
        assert_eq!(next_id, !single, "{layouts}: {block}");
        assert!(block.contains("`docs/decisions`"), "{layouts}: {block}");
    }
}

/// The files of `from` in a new directory, without the directories that hold none, as git has them.
fn checkout(from: &Project) -> Project {
    let to = Project::empty();
    for (path, content) in from.snapshot() {
        if !from.path(&path).is_dir() {
            to.write(&path, content);
        }
    }
    to
}

#[test]
fn the_other_commands_work_after_init() {
    for copied in [false, true] {
        for cwd in ["", "src/deep"] {
            let label = format!("copied {copied}, in {cwd:?}");
            let first = project(&[("src/deep/main.txt", "x\n")]);
            first.run(&["init"]).ok();
            let project = if copied { checkout(&first) } else { first };
            let dir = if cwd.is_empty() {
                project.0.clone()
            } else {
                project.path(cwd)
            };
            let run = |args: &[&str]| run_in(&dir, args).ok().to_owned();
            assert_eq!(run(&["next-id"]), "D-001\n", "{label}");
            let added = run(&["add", "Use tabs", "--summary", "Indent with tabs"]);
            assert!(added.starts_with("D-001 "), "{label}: {added}");
            run(&["add", "Use blanks", "--summary", "Indent with blanks"]);
            let found = run(&["search", "indent"]);
            assert!(
                found.contains("D-001") && found.contains("D-002"),
                "{label}: {found}"
            );
            run(&["supersede", "D-002", "D-001"]);
            let shown = run(&["show", "D-001"]);
            assert!(shown.contains("superseded"), "{label}: {shown}");
            assert!(shown.contains("D-002"), "{label}: {shown}");
            assert_settled(&project, &dir, &label);
        }
    }
}

#[cfg(unix)]
mod symlinks {
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn stay_symlinks_and_their_targets_take_the_block() {
        let block = block();
        // Links as (name, target), files, the file that gets the block after its `own` text.
        type Links = &'static [(&'static str, &'static str)];
        let cases: [(Links, &str, &[&str]); 4] = [
            (&[("AGENTS.md", "docs/rules.md")], "docs/rules.md", &[]),
            (&[("CLAUDE.md", "AGENTS.md")], "AGENTS.md", &[]),
            (&[("AGENTS.md", "CLAUDE.md")], "CLAUDE.md", &[]),
            (
                &[(".claude/CLAUDE.md", "../AGENTS.md")],
                "AGENTS.md",
                &["CLAUDE.md"],
            ),
        ];
        for (links, target, absent) in cases {
            let label = format!("{links:?}");
            let project = project(&[(target, "own\n")]);
            for (name, to) in links {
                fs::create_dir_all(project.path(name).parent().unwrap()).unwrap();
                symlink(to, project.path(name)).unwrap();
            }
            project.run(&["init"]).ok();
            assert_eq!(
                read(&project, target),
                format!("own\n\n{block}\n"),
                "{label}"
            );
            for (name, to) in links {
                assert_eq!(
                    fs::read_link(project.path(name)).unwrap(),
                    Path::new(to),
                    "{label}"
                );
            }
            for path in absent {
                assert!(fs::symlink_metadata(project.path(path)).is_err(), "{label}");
            }
            assert_settled(&project, &project.0, &label);
        }
    }

    /// `AGENTS.md` links to a `CLAUDE.md` that is not there yet: `init` may set that up or refuse,
    /// but a refusal leaves nothing behind.
    #[test]
    fn to_a_missing_claude_file_leave_no_half_setup() {
        let project = Project::empty();
        symlink("CLAUDE.md", project.path("AGENTS.md")).unwrap();
        let before = project.snapshot();
        let run = project.run(&["init"]);
        if run.code == Some(0) {
            assert!(read(&project, "AGENTS.md").starts_with(START), "{run:?}");
        } else {
            // A refusal of `init`, not of the command line.
            assert_eq!(run.code, Some(1), "{run:?}");
            assert_eq!(project.snapshot(), before, "{run:?}");
        }
    }

    #[test]
    fn that_leave_the_project_are_refused() {
        let outside = project(&[("rules.md", "theirs\n")]);
        let untouched = outside.snapshot();
        for name in ["AGENTS.md", "CLAUDE.md", ".claude/CLAUDE.md"] {
            // To a file and to nothing.
            for to in ["rules.md", "missing.md"] {
                let project = project(&[(".claude/keep", "")]);
                symlink(outside.path(to), project.path(name)).unwrap();
                let before = project.snapshot();
                let error = project.run(&["--json", "init"]).error(1, "init");
                assert_eq!(error["code"], "escapes-project", "{name} {to}");
                let file = error["file"].as_str().unwrap();
                assert!(file.ends_with(&format!("/{name}")), "{name}: {file}");
                assert_eq!(project.snapshot(), before, "{name} {to}");
                assert_eq!(outside.snapshot(), untouched, "{name} {to}");
            }
        }

        let project = Project::empty();
        symlink(&outside.0, project.path("out")).unwrap();
        let before = project.snapshot();
        for dir in ["out", "out/new"] {
            let error = project
                .run(&["--json", "init", "--dir", dir])
                .error(2, "init");
            assert_eq!(error["argument"], "dir", "{dir}");
            assert_eq!(project.snapshot(), before, "{dir}");
            assert_eq!(outside.snapshot(), untouched, "{dir}");
        }
    }
}

// --- language ---

#[test]
fn language_option_writes_the_key_that_add_obeys() {
    // Value, a summary it accepts, one it refuses.
    for (language, right, wrong) in [("en", "Green", "Зелёный"), ("ru", "Зелёный", "Green")]
    {
        let project = Project::empty();
        let run = project.run(&["--json", "init", "--language", language]);
        assert_eq!(run.json()["notes"], json!([]));
        let config = format!("{DEFAULT_CONFIG}language = \"{language}\"\n");
        assert_eq!(read(&project, CONFIG), config);
        let refused = project.run(&["--json", "add", "Shed", "--summary", wrong]);
        assert_eq!(refused.error(1, "add")["code"], "language", "{language}");
        project.run(&["add", "Shed", "--summary", right]).ok();
        assert_settled(&project, &project.0, language);

        let before = project.snapshot();
        let again = actions(&project.run(&["--json", "init", "--language", language]));
        assert!(again.iter().all(|a| a.ends_with(" unchanged")), "{again:?}");
        assert_eq!(project.snapshot(), before, "{language}");
    }
}

#[test]
fn language_option_takes_en_or_ru_only() {
    for value in ["de", "EN", "russian", ""] {
        for files in [&[][..], &[(CONFIG, "language = \"en\"\n")][..]] {
            let project = project(files);
            let before = project.snapshot();
            let run = project.run(&["--json", "init", "--language", value]);
            let error = run.error(2, "init");
            assert_eq!(error["code"], "usage", "{value:?}");
            assert_eq!(error["argument"], "language", "{value:?}");
            assert_eq!(project.snapshot(), before, "{value:?}");
        }
    }
}

#[test]
fn language_option_that_differs_from_the_config_is_refused_with_the_line_to_set() {
    let cases = [
        ("", "en"),
        ("id_prefix = \"D\"\n", "ru"),
        ("language = \"ru\"\n", "en"),
        ("language = \"en\"\n", "ru"),
    ];
    for (config, language) in cases {
        let project = project(&[(CONFIG, config)]);
        let before = project.snapshot();
        let run = project.run(&["--json", "init", "--language", language]);
        let error = run.error(1, "init");
        assert_eq!(error["code"], "already-configured", "{config:?}");
        let message = error["message"].as_str().unwrap();
        let line = format!("`language = \"{language}\"`");
        assert!(message.contains(&line), "{message}");
        assert!(message.ends_with("nothing written"), "{message}");
        assert!(error["file"].as_str().unwrap().ends_with(CONFIG));
        assert_eq!(project.snapshot(), before, "{config:?}");
    }
}

const ENGLISH: &str = "# Paint the shed\n\nSummary: The garden shed is painted green every spring.\n\
    Status: in-force\n\nThe colour is calm and matches the hedge. Buy the paint early, because the \
    shop runs out of it. The door and the window frames get the same colour as the walls, and the \
    roof stays as it is. Brushes are washed and dried after each day of work, then stored in the \
    box under the bench. Nobody paints in the rain.\n";
const RUSSIAN: &str = "# Красим сарай\n\nSummary: Садовый сарай каждую весну красят в зелёный.\n\
    Status: in-force\n\nЭтот цвет спокойный и подходит к изгороди. Краску покупают заранее, потому \
    что в магазине она быстро заканчивается. Дверь и рамы красят тем же цветом, что и стены, а \
    крышу не трогают. Кисти моют и сушат после каждого дня работы и убирают в ящик под лавкой. \
    Под дождём никто не красит.\n";

/// The notes of `init` for these records, the same in text and `--json`; the config stays as it is.
fn notes(config: &str, records: &[(&str, &str)]) -> Vec<String> {
    let project = Project::new(config, records);
    let run = project.run(&["init"]);
    let text: Vec<String> = run
        .ok()
        .lines()
        .filter_map(|line| line.strip_prefix("Note: "))
        .map(str::to_owned)
        .collect();
    let data = project.run(&["--json", "init"]).json();
    assert_eq!(data["notes"], json!(text), "{records:?}");
    assert_eq!(read(&project, CONFIG), config, "{records:?}");
    text
}

fn assert_proposes(records: &[(&str, &str)], language: &str) {
    let notes = notes("", records);
    assert_eq!(notes.len(), 1, "{records:?}: {notes:?}");
    let line = format!("`language = \"{language}\"`");
    assert!(notes[0].contains(&line), "{notes:?}");
}

#[test]
fn proposes_the_language_of_the_records_without_setting_it() {
    let with_quotes = format!(
        "{ENGLISH}\nThe user said «да, красим в зелёный цвет» and \"только весной\", then “всегда”.\n\
         > Красить каждую весну, и никак иначе, это решено окончательно.\n\n\
         The label is `Открыть сарай и покрасить стены`.\n\n\
         ```\nСадовый сарай, зелёная краска, кисти и ведро\n```\n"
    );
    assert_proposes(&[("D-001-a.md", &with_quotes)], "en");
    // A few Russian words outside quotes do not make a store mixed.
    let with_words = format!("{ENGLISH}\nThe user said: да.\n");
    assert_proposes(&[("D-001-a.md", &with_words)], "en");
    let mostly = format!("{RUSSIAN}\nWe use TOML and Git.\n");
    assert_proposes(&[("D-001-a.md", &mostly)], "ru");
    assert_proposes(&[("D-001-a.md", RUSSIAN), ("D-002-b.md", RUSSIAN)], "ru");
}

#[test]
fn proposes_no_language_without_a_clear_one() {
    let mixed = [
        ("D-001-a.md", ENGLISH),
        ("D-002-b.md", ENGLISH),
        ("D-003-c.md", RUSSIAN),
    ];
    let cases: [(&str, &[(&str, &str)]); 5] = [
        ("", &mixed),
        (
            "",
            &[(
                "D-001-a.md",
                "# Shed\n\nSummary: Paint it green.\nStatus: in-force\n",
            )],
        ),
        ("", &[]),
        ("language = \"en\"\n", &[("D-001-a.md", ENGLISH)]),
        ("language = \"en\"\n", &[("D-001-a.md", RUSSIAN)]),
    ];
    for (config, records) in cases {
        assert_eq!(notes(config, records), [""; 0], "{config:?} {records:?}");
    }
}

#[test]
fn broken_records_do_not_stop_the_setup() {
    let project = Project::new("", &[("D-001-a.md", ENGLISH)]);
    project.write("docs/decisions/D-002-b.md", b"caf\xe9\n");
    project.run(&["init"]).ok();
    assert!(read(&project, "AGENTS.md").starts_with(START));

    let twice = [("D-001-a.md", ENGLISH), ("D-0001-b.md", ENGLISH)];
    let project = Project::new("", &twice);
    project.run(&["init"]).ok();
    assert!(read(&project, "AGENTS.md").starts_with(START));
}

#[test]
fn a_quote_over_two_lines_is_left_out_of_the_measure() {
    let text = format!(
        "{ENGLISH}\nThe user said «да, красим сарай в зелёный цвет каждую весну\n\
         и никогда не красим его под дождём».\n"
    );
    assert_proposes(&[("D-001-a.md", &text)], "en");
}

#[test]
fn the_block_of_a_set_language_asks_for_a_translation() {
    let plain = block();
    let multi = "layouts = [\"multi-decision\"]\n";
    for (key, name) in [("en", "English"), ("ru", "Russian")] {
        for layouts in ["", multi] {
            let label = format!("{key} {layouts:?}");
            let project = project(&[(CONFIG, layouts)]);
            project.run(&["init"]).ok();
            let without = read(&project, "AGENTS.md");

            // The key added by hand updates the block.
            project.write(CONFIG, format!("{layouts}language = \"{key}\"\n"));
            let actions = actions(&project.run(&["--json", "init"]));
            assert!(actions.contains(&"AGENTS.md updated".to_owned()), "{label}");
            let with = read(&project, "AGENTS.md");
            assert_ne!(with, without, "{label}");
            for part in [
                name,
                "translate",
                "consent",
                "\"yes\"",
                "the user agreed to",
            ] {
                assert!(with.contains(part), "{label} {part}: {with}");
            }
            assert!(!with.contains("own words"), "{label}: {with}");
            assert_settled(&project, &project.0, &label);

            project.write(CONFIG, layouts);
            project.run(&["init"]).ok();
            assert_eq!(read(&project, "AGENTS.md"), without, "{label}");
        }
    }
    assert!(plain.contains("the user's own words"), "{plain}");
}

/// The single-file block without the key is pinned whole by `sets_up_an_empty_directory`.
#[test]
fn the_multi_decision_block_without_a_language_is_unchanged() {
    let project = project(&[(CONFIG, "layouts = [\"multi-decision\"]\n")]);
    project.run(&["init"]).ok();
    let line = "- When the user makes a decision that should last, record it in a Markdown file in \
        `docs/decisions`: a section `## <ID>: <title>` with the lines `Summary: <the rule in one \
        line>` and `Status: in-force`, then the user's own words, the rule and its reason. \
        `decision-memory next-id` prints the ID to use. Record only what the user decided, not your \
        own assumptions.";
    let single = block();
    let lines: Vec<&str> = single
        .lines()
        .map(|l| {
            if l.starts_with("- When the user makes") {
                line
            } else {
                l
            }
        })
        .collect();
    assert_eq!(read(&project, "AGENTS.md"), lines.join("\n") + "\n");
}
