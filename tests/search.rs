//! `search` and the config key `spec_sources` through the built executable. All fixtures are invented.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use common::{Project, run_in};
use serde_json::{Value, json};

const SPECS: &str = r#"spec_sources = ["specs"]"#;
const NONE: &str = "no matching decisions\n";

/// A project with `specs/<name>` files next to the records.
fn with_specs(records: &[(&str, &str)], specs: &[(&str, &str)]) -> Project {
    let project = Project::new(SPECS, records);
    fs::create_dir_all(project.path("specs")).unwrap();
    for (name, text) in specs {
        project.write(&format!("specs/{name}"), text);
    }
    project
}

fn candidates(project: &Project, query: &str) -> Vec<Value> {
    let found = project.run(&["search", "--json", query]).json();
    found["candidates"].as_array().unwrap().clone()
}

fn ids(project: &Project, query: &str) -> Vec<String> {
    let found = candidates(project, query);
    let id = |c: &Value| c["id"].as_str().unwrap().to_owned();
    found.iter().map(id).collect()
}

/// `[id, line, title, summary]` of the sections found, in file order rather than rank.
fn sections(project: &Project, query: &str) -> Vec<Value> {
    let mut found = candidates(project, query);
    found.sort_by_key(|c| c["line"].as_u64());
    let row = |c: &Value| json!([c["id"], c["line"], c["title"], c["summary"]]);
    found.iter().map(row).collect()
}

// --- whole output ---

/// A superseded record with every optional line, a record without a summary and a section.
fn lantern(line_end: &str) -> Project {
    let crlf = |text: &str| text.replace('\n', line_end);
    let records = [
        (
            "D-001-gate.md",
            "# D-001: Old gate rule\n\nStatus: in-force\nSummary: Lantern goes by the door.\n\
             Evidence: unverified\nCommit: abc1234 first\n- Commit: def5678\nFollows D-002.\n",
        ),
        (
            "D-002-rope.md",
            "# D-002 — Rope length\n\nStatus: draft\n\
             The rope holds a lantern at the end of the long pole.\n",
        ),
        (
            "D-003-new.md",
            "# D-003 New\n\nStatus: in-force\nSupersedes: D-001\n",
        ),
        (
            "D-004-next.md",
            "# D-004 Next\n\nStatus: draft\nSupersedes: D-001\n",
        ),
    ]
    .map(|(name, text)| (name, crlf(text)));
    let records = records.each_ref().map(|(n, t)| (*n, t.as_str()));
    let spec = crlf("# Rules\n\n## 2.1 Light\n\nThe lantern stays lit. More text.\n");
    with_specs(&records, &[("rules.md", &spec)])
}

#[test]
fn text_and_json_output_are_complete_for_lf_and_crlf() {
    // D-001 has the word in its summary too, but it is superseded, so it comes last; the short
    // section beats D-002, which is longer and gets only a tenth of D-001 on top.
    let text = "§2.1 [spec specs/rules.md:3] Light — The lantern stays lit.\n\
         D-002 [draft] Rope length\n  cites: — | cited-by: D-001\n\
         D-001 [superseded] Lantern goes by the door.\n\
         \x20 commit: abc1234 first, def5678 | cites: D-002 | cited-by: D-003, D-004 | \
         superseded-by: D-003 | pending: D-004\n\
         \x20 evidence: unverified\n";
    let json = [
        r#"{"schema_version":1,"command":"search","ok":true,"query":"lantern","candidates":["#,
        r#"{"id":"§2.1","kind":"spec","title":"2.1 Light","#,
        r#""summary":"Light — The lantern stays lit.","path":"specs/rules.md","line":3},"#,
        r#"{"id":"D-002","kind":"decision","title":"Rope length","summary":null,"status":"draft","#,
        r#""successors":[],"pending_successors":[],"cites":[],"cited_by":["D-001"],"#,
        r#""commits":[],"path":"D-002-rope.md","line":1},"#,
        r#"{"id":"D-001","kind":"decision","title":"Old gate rule","#,
        r#""summary":"Lantern goes by the door.","status":"superseded","successors":["D-003"],"#,
        r#""pending_successors":["D-004"],"cites":["D-002"],"cited_by":["D-003","D-004"],"#,
        r#""commits":["abc1234 first","def5678"],"path":"D-001-gate.md","line":1,"#,
        r#""evidence":"unverified"}]}"#,
        "\n",
    ]
    .concat();
    for line_end in ["\n", "\r\n"] {
        let project = lantern(line_end);
        assert_eq!(project.run(&["search", "lantern"]).ok(), text);
        assert_eq!(project.run(&["search", "lantern", "--json"]).ok(), json);
    }
}

#[test]
fn superseded_partial_and_pending_records_say_so() {
    let records = [
        ("D-001-a.md", "# D-001 Lamp\nStatus: in-force\n"),
        (
            "D-002-b.md",
            "Status: in-force\nPartially-supersedes: D-001\n",
        ),
        ("D-003-c.md", "# D-003 Lamp\nStatus: in-force\n"),
        ("D-004-d.md", "Status: draft\nSupersedes: D-003\n"),
    ];
    let project = Project::new("", &records);
    assert_eq!(
        project.run(&["search", "lamp"]).ok(),
        "D-003 [in-force] Lamp\n  cites: — | cited-by: D-004 | pending: D-004\n\
         D-001 [partially superseded] Lamp\n  cites: — | cited-by: D-002 | superseded-by: D-002\n"
    );
}

#[test]
fn an_empty_store_or_an_unmatched_query_finds_nothing() {
    let empty = Project::new("", &[]);
    let no_sections = with_specs(&[("D-001-empty.md", "")], &[("blank.md", "\n\n")]);
    let unmatched = Project::new("", &[("D-001-a.md", "lamp ?! -- ...\n")]);
    for (project, query) in [
        (&empty, "lamp"),
        (&no_sections, "lamp"),
        (&unmatched, "oil"),
        (&unmatched, "?!"),
        (&unmatched, "..."),
        (&unmatched, "__"),
    ] {
        assert_eq!(project.run(&["search", query]).ok(), NONE, "{query}");
        let expected = format!(
            "{{\"schema_version\":1,\"command\":\"search\",\"ok\":true,\"query\":\"{query}\",\
             \"candidates\":[]}}\n"
        );
        assert_eq!(project.run(&["search", "--json", query]).ok(), expected);
    }
}

// --- command line ---

#[test]
fn words_are_joined_and_a_leading_dash_needs_the_separator() {
    let project = Project::new("", &[("D-001-a.md", "copper kettle\n")]);
    let cases: [(&[&str], &str); 3] = [
        (&["copper", "kettle"], "copper kettle"),
        (&["--", "-kettle"], "-kettle"),
        (&["--", "--json", "kettle"], "--json kettle"),
    ];
    for (words, query) in cases {
        let args = [&["search", "--json"][..], words].concat();
        let found = project.run(&args).json();
        assert_eq!(found["query"], query);
        assert_eq!(found["candidates"][0]["id"], "D-001", "{query}");
    }
    let error = project.run(&["search", "--json", "-kettle"]);
    assert_eq!(error.error(2, "search")["code"], "usage");
}

#[test]
fn blank_or_missing_text_is_a_usage_error() {
    let project = Project::new("", &[]);
    let cases: [&[&str]; 3] = [&[""], &[" \t\n "], &["", ""]];
    for words in cases {
        let args = [&["search", "--json"][..], words].concat();
        let error = project.run(&args).error(2, "search");
        assert_eq!(error["code"], "usage", "{words:?}");
        assert_eq!(error["argument"], "text", "{words:?}");
        let text = project.run(&[&["search"][..], words].concat());
        assert_eq!((text.code, text.stdout.as_str()), (Some(2), ""));
        assert!(text.stderr.starts_with("error: "), "{text:?}");
    }
    let error = project.run(&["search", "--json"]).error(2, "search");
    assert_eq!(error["code"], "usage");
    let text = project.run(&["search"]);
    assert_eq!((text.code, text.stdout.as_str()), (Some(2), ""));
    // `search` is a known command: the complaint is about the text.
    assert!(text.stderr.to_lowercase().contains("text"), "{text:?}");
}

// --- words ---

#[test]
fn words_match_by_case_diacritics_and_phrase() {
    let cases = [
        ("Lamp", "lAMP", true),
        ("МАЯК горит", "маяк", true),
        ("маяк горит", "МАЯК", true),
        ("Café", "cafe", true),
        ("cafe", "CAFÉ", true),
        ("naïve Ångström", "angstrom", true),
        ("йод", "иод", false),
        ("иод", "йод", false),
        ("йод", "ЙОД", true),
        // not the same word, but the same stem
        ("ёлка", "елка", true),
        ("cấp", "cap", false),
        ("snake_case", "snake_case", true),
        ("a snake, case closed", "snake_case", true),
        ("snake-case", "Snake_Case", true),
        ("case snake", "snake_case", false),
        ("snake in a case", "snake_case", false),
        ("snake_case", "case", true),
        ("lampshade", "lamp", false),
        ("x marks", "x", false),
        ("я и ты", "я и", false),
        ("x marks", "x marks", true),
        ("room 12", "12", true),
    ];
    for (text, query, found) in cases {
        let project = Project::new("", &[("D-001-a.md", text)]);
        let expected: &[&str] = if found { &["D-001"] } else { &[] };
        assert_eq!(ids(&project, query), expected, "{text:?} {query:?}");
    }
}

// --- ranking ---

#[test]
fn a_rare_word_outranks_a_common_one() {
    let records = [
        ("D-001-a.md", "harbor one two\n"),
        ("D-002-b.md", "harbor one two\n"),
        ("D-003-c.md", "harbor one two\n"),
        ("D-004-d.md", "beacon one two\n"),
    ];
    let project = Project::new("", &records);
    let expected = ["D-004", "D-001", "D-002", "D-003"];
    assert_eq!(ids(&project, "harbor beacon"), expected);
}

#[test]
fn a_short_text_outranks_a_long_one_and_more_uses_outrank_fewer() {
    let long = format!("lamp {}\n", "other ".repeat(30));
    let cases = [
        [long.as_str(), "lamp end\n"],
        ["lamp one two three\n", "lamp lamp two three\n"],
    ];
    for [first, second] in cases {
        let project = Project::new("", &[("D-001-a.md", first), ("D-002-b.md", second)]);
        assert_eq!(ids(&project, "lamp"), ["D-002", "D-001"], "{second:?}");
    }
}

#[test]
fn at_most_five_entries_and_ties_keep_record_then_source_order() {
    let same = "## Lamp note\n";
    // Numeric order, not the order of the names; records before sections.
    let records = [
        ("D-1000-a.md", same),
        ("D-999-b.md", same),
        ("D-002-c.md", same),
    ];
    let two = "## Lamp note\n## Lamp note\n";
    let project = with_specs(&records, &[("b.md", two), ("a.md", two)]);
    let expected = [
        "D-002",
        "D-999",
        "D-1000",
        "§lamp-note@a.md",
        "§lamp-note@a.md~2",
    ];
    assert_eq!(ids(&project, "lamp"), expected);

    let log: String = (1..=7)
        .rev()
        .map(|n| format!("## D-00{n} lamp\n\n"))
        .collect();
    let project = Project::new(r#"layouts = ["multi-decision"]"#, &[("log.md", &log)]);
    let expected = ["D-001", "D-002", "D-003", "D-004", "D-005"];
    assert_eq!(ids(&project, "lamp"), expected);
    let text = project.run(&["search", "lamp"]).ok().to_owned();
    assert_eq!(text.lines().count(), 10, "{text}");
}

/// A record of `length` characters whose last section alone holds `lamp`.
fn late(length: usize, filler: char, line_end: &str) -> String {
    let head = format!("# D-001 Long{line_end}");
    let tail = format!("{line_end}{line_end}## Late{line_end}lamp{line_end}");
    let room = length - head.len() - tail.len();
    let words: String = (0..room)
        .map(|i| if i % 5 == 4 { ' ' } else { filler })
        .collect();
    let text = format!("{head}{words}{tail}");
    assert_eq!(text.chars().count(), length);
    text
}

#[test]
fn a_long_record_is_ranked_by_its_best_chunk_of_at_most_1000_characters() {
    // 153 tokens in one chunk: beaten by a short chunk, but not by one chunk of 200 tokens. The
    // heading keeps `lamp` out of the title, here and in every long record.
    let other = format!("# D-002\nlamp {}\n", "other ".repeat(150));
    let (chunk, whole) = (["D-001", "D-002"], ["D-002", "D-001"]);
    let cases = [
        (late(1000, 'w', "\n"), whole),
        (late(1001, 'w', "\n"), chunk),
        (late(6020, 'w', "\n"), chunk),
        (late(6020, 'w', "\r\n"), chunk),
        // characters count, not bytes
        (late(1000, 'ж', "\n"), whole),
        (late(1001, 'ж', "\n"), chunk),
        // no line end: cut at white space, which leaves `lamp` in a short last chunk
        (format!("# D-001\n{}lamp\n", "word ".repeat(1200)), chunk),
    ];
    for (long, expected) in cases {
        let project = Project::new("", &[("D-001-a.md", &long), ("D-002-b.md", &other)]);
        let length = long.chars().count();
        assert_eq!(ids(&project, "lamp"), expected, "{length}");
    }
}

// --- best chunk and whole entry ---

#[test]
fn an_entry_that_keeps_using_the_word_outranks_one_better_chunk() {
    // The one chunk of D-001 is shorter, so better than any of the three of D-002 by more than a
    // tenth for each further chunk would make up. D-003 has no match; it sets the average lengths.
    let shorter = format!("## One\nlamp\n{}\n", "word ".repeat(80));
    let thrice = format!("## Part\nlamp\n{}\n", "word ".repeat(150)).repeat(3);
    let other = format!("## Part\n{}\n", "ab ".repeat(180)).repeat(20);
    let records = [
        ("D-001-a.md", shorter.as_str()),
        ("D-002-b.md", &thrice),
        ("D-003-c.md", &other),
    ];
    let project = Project::new("", &records);
    // Listed once each, although D-002 matches in three chunks.
    assert_eq!(ids(&project, "lamp"), ["D-002", "D-001"]);
}

#[test]
fn a_head_word_is_counted_once_in_the_whole_entry() {
    // Only the title matches. It goes into every chunk, but the whole entry has it once, so more
    // chunks do not lift a record; they make it longer.
    let section = format!("## Part\n{}\n", "word ".repeat(300));
    let long = format!("# D-001 Lamp\n{}", section.repeat(6));
    let short = format!("# D-002 Lamp\n{section}");
    let project = Project::new("", &[("D-001-a.md", &long), ("D-002-b.md", &short)]);
    assert_eq!(ids(&project, "lamp"), ["D-002", "D-001"]);
}

#[test]
fn a_good_chunk_still_counts_in_a_long_entry() {
    // As a whole D-002 uses the word more densely than D-001, whose uses sit in one short part.
    let long = format!(
        "## One\nlamp lamp lamp lamp\n## Two\n{}\n",
        "word ".repeat(900)
    );
    let even = format!("lamp {}\n", "word ".repeat(150));
    let project = Project::new("", &[("D-001-a.md", &long), ("D-002-b.md", &even)]);
    assert_eq!(ids(&project, "lamp"), ["D-001", "D-002"]);
}

#[test]
fn a_word_is_as_common_as_the_chunks_that_have_it() {
    // `harbor` is in two entries and nine chunks, `beacon` in three entries and three chunks.
    let many = format!("## Part\nharbor {}\n", "word ".repeat(150)).repeat(8);
    let records = [
        ("D-001-a.md", "# D-001\nharbor one two\n"),
        ("D-002-b.md", "# D-002\nbeacon one two\n"),
        ("D-003-c.md", many.as_str()),
        ("D-004-d.md", "# D-004\nbeacon one two\n"),
        ("D-005-e.md", "# D-005\nbeacon one two\n"),
    ];
    let project = Project::new("", &records);
    let found = ids(&project, "harbor beacon");
    let at = |id: &str| found.iter().position(|found| found == id);
    assert!(at("D-002") < at("D-001"), "{found:?}");
}

#[test]
fn the_length_of_a_whole_entry_is_measured_against_the_average_entry() {
    // The long D-003 raises the average entry far above the average chunk. Against that D-001 is
    // not long, and its second use of the word puts it first.
    let twice = format!("# D-001\nlamp lamp {}\n", "w ".repeat(150));
    let once = format!("# D-002\nlamp {}\n", "w ".repeat(22));
    let other = format!("## Part\n{}\n", "ab ".repeat(180)).repeat(10);
    let records = [
        ("D-001-a.md", twice.as_str()),
        ("D-002-b.md", &once),
        ("D-003-c.md", &other),
    ];
    let project = Project::new("", &records);
    assert_eq!(ids(&project, "lamp"), ["D-001", "D-002"]);
}

#[test]
fn several_uses_of_one_word_outweigh_one_mention_each_of_two() {
    // All texts are equally long and both words are equally common.
    let records = [
        ("D-001-a.md", "# D-001\nlamp wick aa bb\n"),
        ("D-002-b.md", "# D-002\nlamp lamp lamp lamp\n"),
        ("D-003-c.md", "# D-003\nwick aa bb cc\n"),
    ];
    let project = Project::new("", &records);
    assert_eq!(ids(&project, "lamp wick"), ["D-002", "D-001", "D-003"]);
}

// --- stems ---

#[test]
fn another_form_of_a_word_finds_a_record() {
    let cases = [
        ("lanterns", "lantern"),
        ("lantern", "lanterns"),
        ("knot", "knotted"),
        ("knotted", "knots"),
        ("фонарь", "фонари"),
        ("фонари", "фонарь"),
        ("веревка", "верёвки"),
        ("верёвки", "веревка"),
    ];
    for (text, query) in cases {
        let project = Project::new("", &[("D-001-a.md", text)]);
        assert_eq!(ids(&project, query), ["D-001"], "{text:?} {query:?}");
    }
}

#[test]
fn the_same_word_outranks_another_form_of_it() {
    let cases = [
        ["lanterns", "lantern", "lantern"],
        ["lantern", "lanterns", "lanterns"],
        ["фонари", "фонарь", "фонарь"],
        ["фонарь", "фонари", "фонари"],
    ];
    for [other, same, query] in cases {
        let records = [("D-001-a.md", other), ("D-002-b.md", same)];
        let project = Project::new("", &records);
        assert_eq!(ids(&project, query), ["D-002", "D-001"], "{query:?}");
    }
}

#[test]
fn another_form_is_a_fifth_of_a_match() {
    // Equally long texts. Four forms are less than one use of the word, six are more.
    let exact = "# D-001\nlantern a b c d e\n";
    let four = "# D-002\nlanterns lanterns lanterns lanterns a b\n";
    let six = "# D-002\nlanterns lanterns lanterns lanterns lanterns lanterns\n";
    for (forms, expected) in [(four, ["D-001", "D-002"]), (six, ["D-002", "D-001"])] {
        let project = Project::new("", &[("D-001-a.md", exact), ("D-002-b.md", forms)]);
        assert_eq!(ids(&project, "lantern"), expected, "{forms:?}");
    }
}

// --- sound across scripts ---

#[test]
fn a_loan_word_is_found_in_the_other_script() {
    let cases = [
        // a Cyrillic query on Latin text
        ("lamp", "лампа"),
        ("lamp", "лампы"),
        ("cable", "кабель"),
        ("filter", "фильтр"),
        // a Latin query on Cyrillic text
        ("лампа", "lamp"),
        ("кабель", "cable"),
        ("фильтры", "filter"),
    ];
    for (text, query) in cases {
        let project = Project::new("", &[("D-001-a.md", text)]);
        assert_eq!(ids(&project, query), ["D-001"], "{text:?} {query:?}");
    }
}

#[test]
fn the_same_word_outranks_one_that_sounds_alike() {
    let cases = [
        ["lamp", "лампа", "лампа"],
        ["лампа", "lamp", "lamp"],
        ["фильтр", "filter", "filter"],
        ["filter", "фильтр", "фильтр"],
    ];
    for [other, same, query] in cases {
        let records = [("D-001-a.md", other), ("D-002-b.md", same)];
        let project = Project::new("", &records);
        assert_eq!(ids(&project, query), ["D-002", "D-001"], "{query:?}");
    }
}

#[test]
fn a_word_that_sounds_alike_is_half_a_match() {
    // Equally long texts. Three such words are more than one use of the word; one is more than two
    // other forms of it.
    let cases = [
        ["# D-001\nfilter a b\n", "# D-002\nфильтр фильтр фильтр\n"],
        ["# D-001\nfilters filters a\n", "# D-002\nфильтр b c\n"],
    ];
    for [first, second] in cases {
        let project = Project::new("", &[("D-001-a.md", first), ("D-002-b.md", second)]);
        assert_eq!(ids(&project, "filter"), ["D-002", "D-001"], "{second:?}");
    }
}

#[test]
fn a_loan_word_that_ends_in_al_is_found_in_the_other_script() {
    let words = [
        ("сигнал", "signal"),
        ("портал", "portal"),
        ("финал", "final"),
        ("журнал", "journal"),
    ];
    let mut missed = Vec::new();
    for (cyrillic, latin) in words {
        for (text, query) in [(cyrillic, latin), (latin, cyrillic)] {
            let project = Project::new("", &[("D-001-a.md", text)]);
            if ids(&project, query) != ["D-001"] {
                missed.push((text, query));
            }
        }
    }
    assert_eq!(missed, [], "(text, query) not found");
}

// --- what is not alike ---

#[test]
fn unrelated_short_and_numbered_words_match_nothing() {
    let cases = [
        // unrelated words with the same two first letters
        ("lard", "lamp"),
        ("knife", "knot"),
        ("карта", "канат"),
        ("лак", "лампа"),
        ("lake", "лампа"),
        // a two-letter query word, although the stems are equal
        ("its", "it"),
        ("ада", "ад"),
        // a word with a digit
        ("lanterns2", "lantern2"),
        ("lantern2", "lanterns"),
        ("lanterns", "lantern2"),
        ("lamp2", "лампа2"),
        ("lamp2", "лампа"),
        ("lamp", "лампа2"),
        // words of one script are not compared by sound
        ("fone", "phone"),
        ("сонт", "зонт"),
    ];
    for (text, query) in cases {
        let project = Project::new("", &[("D-001-a.md", text)]);
        let found = project.run(&["search", query]);
        assert_eq!(found.ok(), NONE, "{text:?} {query:?}");
    }
}

#[test]
fn a_query_word_of_three_letters_finds_a_two_letter_form_but_not_the_reverse() {
    let cases = [("id", "ids"), ("it", "its"), ("ад", "ада")];
    for (short, long) in cases {
        let records = [("D-001-a.md", short), ("D-002-b.md", long)];
        let project = Project::new("", &records);
        // Three letters: its own record first, then the shorter form.
        assert_eq!(ids(&project, long), ["D-002", "D-001"], "{long:?}");
        // Two letters: only the same word.
        assert_eq!(ids(&project, short), ["D-001"], "{short:?}");
    }
}

// --- joined words ---

#[test]
fn words_joined_by_one_sign_rank_a_record_that_holds_them_together() {
    // The same words in both; only D-002 has them next to each other in this order.
    let records = [
        ("D-001-a.md", "# D-001\nwick harbor one\n"),
        ("D-002-b.md", "# D-002\nharbor wick one\n"),
    ];
    let project = Project::new("", &records);
    for query in [
        "harbor-wick",
        "harbor.wick",
        "harbor/wick",
        "Harbor:Wick",
        "see harbor/wick here",
    ] {
        assert_eq!(ids(&project, query), ["D-002", "D-001"], "{query:?}");
    }
    // A space, or more than one sign, joins nothing.
    for query in [
        "harbor wick",
        "harbor, wick",
        "harbor--wick",
        "harbor - wick",
    ] {
        assert_eq!(ids(&project, query), ["D-001", "D-002"], "{query:?}");
    }
}

// --- status ---

#[test]
fn of_equal_matches_the_record_in_force_comes_first() {
    // The successors do not match and so link nothing.
    let records = [
        ("D-001-a.md", "# D-001\nlamp a b\n"),
        ("D-002-b.md", "# D-002\nlamp a b\n"),
        ("D-003-c.md", "# D-003\nlamp a b\n"),
        ("D-004-d.md", "Status: in-force\nSupersedes: D-001\n"),
        (
            "D-005-e.md",
            "Status: in-force\nPartially-supersedes: D-002\n",
        ),
    ];
    let project = Project::new("", &records);
    assert_eq!(ids(&project, "lamp"), ["D-003", "D-002", "D-001"]);
}

#[test]
fn a_clearly_better_superseded_record_still_leads() {
    // Equally long texts. What is left of the score decides between one use and two, two and
    // three, five and six.
    let uses = |id: &str, lamps: usize| {
        let words = [vec!["lamp"; lamps], vec!["a"; 6 - lamps]].concat();
        format!("# {id}\n{}\n", words.join(" "))
    };
    let cases = [
        // superseded: 0.6 of the score
        ("Supersedes", 2, 1, true),
        ("Supersedes", 3, 2, false),
        // partly superseded: 0.9 of the score
        ("Partially-supersedes", 3, 2, true),
        ("Partially-supersedes", 6, 5, false),
    ];
    for (link, old, new, leads) in cases {
        let (first, second) = (uses("D-001", old), uses("D-002", new));
        let successor = format!("Status: in-force\n{link}: D-001\n");
        let records = [
            ("D-001-a.md", first.as_str()),
            ("D-002-b.md", &second),
            ("D-003-c.md", &successor),
        ];
        let project = Project::new("", &records);
        let expected = if leads {
            ["D-001", "D-002"]
        } else {
            ["D-002", "D-001"]
        };
        assert_eq!(ids(&project, "lamp"), expected, "{link} {old} {new}");
    }
}

#[test]
fn a_superseded_record_that_alone_matches_is_returned() {
    let records = [
        ("D-001-a.md", "# D-001\nlamp\n"),
        ("D-002-b.md", "Status: in-force\nSupersedes: D-001\n"),
    ];
    let project = Project::new("", &records);
    assert_eq!(ids(&project, "lamp"), ["D-001"]);
}

#[test]
fn a_superseded_record_loses_its_share_of_the_link_too() {
    // D-001 and D-002 match `lamp` alike; D-001 also cites the strong D-003. With the share of
    // that link added before the cut, D-002 is ahead of it; added after the cut, it would not be.
    let records = [
        ("D-001-a.md", "# D-001\nlamp D-003 a b\n"),
        ("D-002-b.md", "# D-002\nlamp a b c d\n"),
        (
            "D-003-c.md",
            "# D-003\nbeacon beacon beacon beacon beacon\n",
        ),
        ("D-004-d.md", "Status: in-force\nSupersedes: D-001\n"),
    ];
    let project = Project::new("", &records);
    assert_eq!(ids(&project, "lamp beacon"), ["D-003", "D-002", "D-001"]);
}

#[test]
fn sections_and_other_statuses_keep_their_score() {
    // Equal matches stay in the order of the records, then the section. D-004 only has a successor
    // that is not yet in force.
    let records = [
        // Equally long texts: `in-force` is two words.
        ("D-001-a.md", "# D-001 Lamp\nStatus: draft a\n"),
        ("D-002-b.md", "# D-002 Lamp\nStatus: odd a\n"),
        ("D-003-c.md", "# D-003 Lamp\nStatus: in-force\n"),
        ("D-004-d.md", "# D-004 Lamp\nStatus: draft a\n"),
        ("D-005-e.md", "Status: draft\nSupersedes: D-004\n"),
    ];
    let project = Project::new("", &records);
    assert_eq!(ids(&project, "lamp"), ["D-001", "D-002", "D-003", "D-004"]);

    // The section is shorter than the superseded record, and nothing is taken from it.
    let records = [
        ("D-001-a.md", "# D-001\nlamp lamp\n"),
        ("D-002-b.md", "Status: in-force\nSupersedes: D-001\n"),
    ];
    let project = with_specs(&records, &[("a.md", "## Oil\nlamp lamp\n")]);
    assert_eq!(ids(&project, "lamp"), ["§oil", "D-001"]);
}

#[test]
fn a_word_in_every_text_still_has_weight() {
    // All have `harbor`. D-002 uses it six times and is one word longer than D-001: that outweighs
    // the length, which decides alone when the common word weighs nothing.
    let records = [
        ("D-001-a.md", "# D-001\nharbor beacon a b c d e f\n"),
        (
            "D-002-b.md",
            "# D-002\nharbor harbor harbor harbor harbor harbor beacon a b\n",
        ),
        ("D-003-c.md", "# D-003\nharbor a b c d e f g\n"),
        ("D-004-d.md", "# D-004\nharbor a b c d e f g\n"),
        ("D-005-e.md", "# D-005\nharbor a b c d e f g\n"),
    ];
    let project = Project::new("", &records);
    let expected = ["D-002", "D-001", "D-003", "D-004", "D-005"];
    assert_eq!(ids(&project, "harbor beacon"), expected);
}

#[test]
fn title_and_summary_of_a_record_and_the_title_of_a_section_count_once_more() {
    // Both texts have the word once and are equally long; only the head tells them apart.
    let cases = [
        ["# D-001 Oil\nlamp\n", "# D-002 Lamp\noil\n"],
        [
            "# D-001 Oil\nSummary: wick\nlamp\n",
            "# D-002 Oil\nSummary: lamp\nwick\n",
        ],
    ];
    for [first, second] in cases {
        let project = Project::new("", &[("D-001-a.md", first), ("D-002-b.md", second)]);
        assert_eq!(ids(&project, "lamp"), ["D-002", "D-001"], "{second:?}");
    }
    let project = with_specs(&[], &[("a.md", "## Oil\nlamp\n## Lamp\noil\n")]);
    assert_eq!(ids(&project, "lamp"), ["§lamp", "§oil"]);
}

#[test]
fn a_later_chunk_and_an_id_match_through_the_head_alone() {
    // Both records have the same words. Only the title of D-002 brings `lamp` to the later chunk
    // with `wick`.
    let words = "word ".repeat(150);
    let in_text = format!("# D-001 Oil\nlamp lamp {words}\n## More\nwick {words}\n");
    let in_title = format!("# D-002 Lamp\noil oil {words}\n## More\nwick {words}\n");
    let records = [("D-001-a.md", &*in_text), ("D-002-b.md", &*in_title)];
    let project = Project::new("", &records);
    assert_eq!(ids(&project, "lamp wick"), ["D-002", "D-001"]);

    // The text does not name its own ID.
    let project = Project::new("", &[("D-007-a.md", "lamp\n")]);
    assert_eq!(ids(&project, "007"), ["D-007"]);
}

#[test]
fn a_head_word_is_worth_one_more_use() {
    // Two uses in the text of D-001, one in the title of D-002 that counts once more: a tie.
    let records = [
        ("D-001-a.md", "# D-001 Oil\nlamp lamp\n"),
        ("D-002-b.md", "# D-002 Lamp\noil oil\n"),
    ];
    let project = Project::new("", &records);
    assert_eq!(ids(&project, "lamp"), ["D-001", "D-002"]);
}

#[test]
fn head_words_do_not_make_a_text_longer() {
    // The same words in the text; D-001 has more of them in its title.
    let records = [
        ("D-001-a.md", "# D-001 Lamp one two three four\n"),
        ("D-002-b.md", "# D-002 Lamp\none two three four\n"),
    ];
    let project = Project::new("", &records);
    assert_eq!(ids(&project, "lamp"), ["D-001", "D-002"]);
}

// --- links ---
//
// In these fixtures every text with `lamp` once is equally long; `D-900` and above name no record.

#[test]
fn a_link_lifts_both_the_citing_and_the_cited_record() {
    let records = [
        ("D-001-a.md", "# D-001\nlamp D-900\n"),
        ("D-002-b.md", "# D-002\nlamp D-003\n"),
        ("D-003-c.md", "# D-003\nlamp aa bb\n"),
    ];
    let project = Project::new("", &records);
    assert_eq!(ids(&project, "lamp"), ["D-002", "D-003", "D-001"]);
}

#[test]
fn a_link_adds_only_a_tenth_to_a_record() {
    // D-004 uses the word twice: more than one use and a tenth of the linked record.
    let records = [
        ("D-001-a.md", "# D-001\nlamp D-900\n"),
        ("D-002-b.md", "# D-002\nlamp D-003\n"),
        ("D-003-c.md", "# D-003\nlamp aa bb\n"),
        ("D-004-d.md", "# D-004\nlamp lamp aa\n"),
    ];
    let project = Project::new("", &records);
    let expected = ["D-004", "D-002", "D-003", "D-001"];
    assert_eq!(ids(&project, "lamp"), expected);
}

#[test]
fn only_the_best_linked_record_counts_and_a_lifted_record_enters_the_five() {
    // D-002 has one link, D-003 two as good: they tie. The unlinked D-001 drops out of the five.
    let records = [
        ("D-001-a.md", "# D-001\nlamp D-900 D-901\n"),
        ("D-002-b.md", "# D-002\nlamp D-004 D-900\n"),
        ("D-003-c.md", "# D-003\nlamp D-005 D-006\n"),
        ("D-004-d.md", "# D-004\nlamp aa bb cc dd\n"),
        ("D-005-e.md", "# D-005\nlamp aa bb cc dd\n"),
        ("D-006-f.md", "# D-006\nlamp aa bb cc dd\n"),
    ];
    let project = Project::new("", &records);
    let expected = ["D-002", "D-003", "D-004", "D-005", "D-006"];
    assert_eq!(ids(&project, "lamp"), expected);
}

#[test]
fn a_link_bonus_is_taken_from_scores_without_bonuses() {
    // D-001 cites D-002; D-003 cites D-004, which cites the strong D-005. D-003 gains from D-004's
    // own score only, so it ties with D-001 and stays behind it.
    let records = [
        ("D-001-a.md", "# D-001\nlamp D-002\n"),
        ("D-002-b.md", "# D-002\nlamp aa bb\n"),
        ("D-003-c.md", "# D-003\nlamp D-004\n"),
        ("D-004-d.md", "# D-004\nlamp D-005\n"),
        ("D-005-e.md", "# D-005\nbeacon beacon aa\n"),
    ];
    let project = Project::new("", &records);
    let expected = ["D-005", "D-004", "D-001", "D-002", "D-003"];
    assert_eq!(ids(&project, "lamp beacon"), expected);
}

#[test]
fn a_link_brings_in_no_unmatched_record_and_a_section_has_none() {
    // D-003 has no `lamp`: it is not listed and passes nothing from D-004 on to D-002. The section
    // that names D-002 does not lift it either.
    let records = [
        ("D-001-a.md", "# D-001\nlamp D-900\n"),
        ("D-002-b.md", "# D-002\nlamp D-003\n"),
        ("D-003-c.md", "# D-003\noil D-004\n"),
        ("D-004-d.md", "# D-004\nlamp D-901\n"),
    ];
    let spec = "## Wick\nlamp D-002\n";
    let project = with_specs(&records, &[("a.md", spec)]);
    let mut found = ids(&project, "lamp");
    found.retain(|id| !id.starts_with('§'));
    assert_eq!(found, ["D-001", "D-002", "D-004"]);
}

// --- records ---

#[test]
fn title_summary_and_commits_of_a_record() {
    let commits = "# D-001 lamp\nCommit: one\n* Commit:  two  \n+ Commit: three\n\
                   ```\nCommit: fenced\n```\nCommit:12\nCommit:\n  Commit: indented\n\
                   commit: lower\nCommit: src/a.rs:3\n";
    type Case<'a> = (&'a str, &'a str, Option<&'a str>, &'a [&'a str]);
    let cases: [Case; 8] = [
        ("## D-001: lamp ##\n", "lamp ##", None, &[]),
        ("# D-001\nlamp\n", "D-001", None, &[]),
        ("lamp first line\n# Later\n", "lamp first line", None, &[]),
        (
            "---\nk: lamp\n---\n\n# D-001 - Real title\n",
            "Real title",
            None,
            &[],
        ),
        ("---\nk: lamp\n---\ntext\n", "D-001-a", None, &[]),
        (
            "# D-001 lamp\nSummary:\n  - Summary:   Second one.  \nSummary: Third.\n",
            "lamp",
            Some("Second one."),
            &[],
        ),
        (
            "# D-001 – lamp\n```\nSummary: fenced\n```\n",
            "lamp",
            Some("fenced"),
            &[],
        ),
        (
            commits,
            "lamp",
            None,
            &["one", "two", "three", "fenced", "src/a.rs:3"],
        ),
    ];
    for (text, title, summary, commits) in cases {
        for text in [text.to_owned(), text.replace('\n', "\r\n")] {
            let project = Project::new("", &[("D-001-a.md", &text)]);
            let found = &candidates(&project, "lamp")[0];
            let got = json!([found["title"], found["summary"], found["commits"]]);
            assert_eq!(got, json!([title, summary, commits]), "{text:?}");
        }
    }
}

#[test]
fn multi_decision_records_are_found_each_by_its_own_text() {
    let log = "# Log\n\nintroword\n\n## D-002: Oil\nStatus: in-force\nCommit: bbb\nlamp oil\n\n\
               ## D-001: Wick\nStatus: draft\nlamp wick, see D-002.\n";
    let project = Project::new(r#"layouts = ["multi-decision"]"#, &[("log.md", log)]);
    assert_eq!(
        project.run(&["search", "oil"]).ok(),
        "D-002 [in-force] Oil\n  commit: bbb | cites: — | cited-by: D-001\n"
    );
    let found = candidates(&project, "wick");
    assert_eq!(found.len(), 1);
    let got = json!([
        found[0]["id"],
        found[0]["line"],
        found[0]["path"],
        found[0]["commits"]
    ]);
    assert_eq!(got, json!(["D-001", 10, "log.md", []]));
    assert_eq!(project.run(&["search", "introword"]).ok(), NONE);
}

#[test]
fn summaries_are_cut_to_400_characters_in_text_only() {
    let y = "y".repeat(389);
    let cases = [
        (
            format!("lamp {}", "y".repeat(395)),
            format!("lamp {}", "y".repeat(395)),
        ),
        // the cut falls inside a word, which goes
        (format!("lamp {y} tailword"), format!("lamp {y}…")),
        // one word only
        ("я".repeat(401), format!("{}…", "я".repeat(399))),
    ];
    for (summary, shown) in cases {
        let text = format!("# D-001 lamp\nSummary: {summary}\n");
        let project = Project::new("", &[("D-001-a.md", &text)]);
        let expected = format!("D-001 [unknown] {shown}\n  cites: — | cited-by: —\n");
        assert_eq!(project.run(&["search", "lamp"]).ok(), expected);
        assert_eq!(candidates(&project, "lamp")[0]["summary"], summary);
    }

    let z = "z".repeat(380);
    let sentence = format!("{z} {}.", "q".repeat(40));
    let spec = format!("## Lamp\n\n{sentence}\n");
    let project = with_specs(&[], &[("a.md", &spec)]);
    let expected = format!("§lamp [spec specs/a.md:1] Lamp — {z}…\n");
    assert_eq!(project.run(&["search", "lamp"]).ok(), expected);
    let summary = format!("Lamp — {sentence}");
    assert_eq!(candidates(&project, "lamp")[0]["summary"], summary);
}

// --- sections ---

#[test]
fn sections_have_the_reference_ids_lines_titles_and_summaries() {
    let numbered = "# Guide\n\nIntro lamp text. Second sentence.\n\n## 1. Scope lamp\n\
        - lamp first! Next.\n\n### 1.2 lamp\n\n#### Lamp, Oil & Wick ###\n\
        > 1) lamp quoted\ncontinued here? yes.\n##### lamp too deep\n";
    let fenced = "```\n## lamp fenced\n```\n## Real lamp\n~~~\n## not a lamp\n~~~\n\
        After v1.5 of the fence. Then.\n";
    let slugs = "## Очень длинный заголовок про лампу и масло\nlamp\n## ?!\nlamp\n\
        ## snake_case Name\nlamp:\n- one\n\nlater\n";
    let cases = [
        (
            numbered,
            json!([
                ["§0", 3, "Guide", "Guide — Intro lamp text."],
                ["§1", 5, "1. Scope lamp", "Scope lamp — lamp first!"],
                ["§1.2", 8, "1.2 lamp", "lamp"],
                [
                    "§lamp-oil-wick",
                    10,
                    "Lamp, Oil & Wick",
                    "Lamp, Oil & Wick — lamp quoted continued here?"
                ],
            ]),
        ),
        (
            fenced,
            json!([
                ["§0", 1, "a.md", "a.md"],
                [
                    "§real-lamp",
                    4,
                    "Real lamp",
                    "Real lamp — After v1.5 of the fence."
                ],
            ]),
        ),
        (
            slugs,
            json!([
                [
                    "§очень-длинный-заголовок-про",
                    1,
                    "Очень длинный заголовок про лампу и масло",
                    "Очень длинный заголовок про лампу и масло — lamp"
                ],
                ["§section", 3, "?!", "?! — lamp"],
                [
                    "§snake-case-name",
                    5,
                    "snake_case Name",
                    "snake_case Name — lamp: - one"
                ],
            ]),
        ),
    ];
    for (spec, expected) in cases {
        for text in [spec.to_owned(), spec.replace('\n', "\r\n")] {
            let project = with_specs(&[], &[("a.md", &text)]);
            assert_eq!(json!(sections(&project, "lamp")), expected, "{text:?}");
        }
    }
}

#[test]
fn repeated_section_ids_are_qualified_by_file_and_number() {
    let a = "## Notes\nlamp a\n## Notes\nlamp a\n";
    let b = "## Notes\nlamp b\n";
    let c = "## Only\nlamp c\n## Only\nlamp c\n";
    let project = with_specs(&[], &[("a.md", a), ("b.md", b), ("c.md", c)]);
    let mut found = ids(&project, "lamp");
    found.sort();
    let expected = [
        "§notes@a.md",
        "§notes@a.md~2",
        "§notes@b.md",
        "§only",
        "§only~2",
    ];
    assert_eq!(found, expected);
}

#[test]
fn sources_are_read_in_order_once_and_shown_relative_to_the_config() {
    let project = Project::empty();
    project.write(
        "cfg/decision-memory.toml",
        r#"spec_sources = ["../outside/dir", "../outside/one.md", "specs", "specs/b.md", "top.md"]"#,
    );
    fs::create_dir_all(project.path("cfg/docs/decisions")).unwrap();
    for file in [
        "outside/dir/z.md",
        "outside/one.md",
        "cfg/specs/b.md",
        "cfg/specs/a.md",
        "cfg/top.md",
        // not sources: hidden, another extension, a subdirectory
        "outside/dir/.hidden.md",
        "outside/dir/note.txt",
        "outside/dir/sub/deep.md",
    ] {
        project.write(file, "intro lamp\n");
    }
    let args = ["search", "lamp", "--config", "cfg/decision-memory.toml"];
    let expected: String = [
        ("z.md", "z.md"),
        ("one.md", "one.md"),
        ("a.md", "specs/a.md"),
        ("b.md", "specs/b.md"),
        ("top.md", "top.md"),
    ]
    .map(|(name, path)| format!("§0@{name} [spec {path}:1] {name} — intro lamp\n"))
    .concat();
    assert_eq!(project.run(&args).ok(), expected);
    // Paths do not depend on the current directory.
    let args = ["search", "lamp", "--config", "../decision-memory.toml"];
    assert_eq!(run_in(&project.path("cfg/specs"), &args).ok(), expected);
}

// --- no index ---

fn snapshot(dir: &Path, into: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            into.insert(path.clone(), None);
            snapshot(&path, into);
        } else {
            into.insert(path.clone(), Some(fs::read(&path).unwrap()));
        }
    }
}

#[test]
fn a_search_on_a_fresh_checkout_changes_nothing() {
    let project = lantern("\n");
    let mut before = BTreeMap::new();
    snapshot(&project.0, &mut before);
    for args in [&["search", "lantern"][..], &["search", "--json", "absent"]] {
        project.run(args).ok();
        let mut after = BTreeMap::new();
        snapshot(&project.0, &mut after);
        assert_eq!(after, before, "{args:?}");
    }
}

// --- config ---

const COMMANDS: [(&str, &[&str]); 3] = [
    ("show", &["show", "D-001", "--json"]),
    ("next-id", &["next-id", "--json"]),
    ("search", &["search", "lamp", "--json"]),
];

#[test]
fn spec_sources_is_checked_by_every_command() {
    let cases = [
        (r#"["specs"]"#, true),
        (r#"["notes.md"]"#, true),
        (r#"["specs", "notes.md"]"#, true),
        (r#""specs""#, false),
        ("5", false),
        ("[]", false),
        ("[1]", false),
        (r#"["specs", 1]"#, false),
        (r#"[""]"#, false),
        (r#"["nowhere"]"#, false),
        (r#"["nowhere.md"]"#, false),
        (r#"["specs", "nowhere"]"#, false),
        (r#"["plain.txt"]"#, false),
    ];
    for (value, valid) in cases {
        let config = format!("spec_sources = {value}");
        let project = Project::new(&config, &[("D-001-a.md", "lamp\n")]);
        project.write("specs/a.md", "");
        project.write("notes.md", "");
        project.write("plain.txt", "");
        for (command, args) in COMMANDS {
            let run = project.run(args);
            if valid {
                run.ok();
            } else {
                let error = run.error(2, command);
                assert_eq!(error["code"], "config", "{value} {command}");
                assert_eq!(error["key"], "spec_sources", "{value} {command}");
            }
        }
    }
}

#[test]
fn show_and_next_id_ignore_the_sections() {
    let project = with_specs(&[("D-001-a.md", "See D-009.\n")], &[]);
    project.write("specs/a.md", "## D-050 planned\nD-001 lamp\n");
    project.write("specs/bad.md", b"\xff");
    assert_eq!(project.run(&["next-id"]).ok(), "D-002\n");
    let shown = project.run(&["show", "D-001", "--json"]).json();
    assert_eq!(shown["cited_by"], json!([]));
    let missing = project.run(&["show", "D-050", "--json"]).error(1, "show");
    assert_eq!(missing["code"], "not-found");
}
