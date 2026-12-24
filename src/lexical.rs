//! Search by words: BM25 over an entry's best chunk and over the whole entry, half each. A chunk is
//! counted with the entry's head, the whole entry with its head once; the IDF counts chunks and is
//! always positive. Words like a query word count too, but less (`alike`). The tokens are those of
//! SQLite FTS5 (`unicode61`).

use std::collections::{BTreeMap, HashMap, HashSet};

use unicode_normalization::char::decompose_canonical;
use unicode_properties::{GeneralCategory, GeneralCategoryGroup, UnicodeGeneralCategory};

use crate::alike::{self, Term};

const K1: f64 = 5.0;
const B: f64 = 0.75;
/// The share of the whole entry in its score; the rest is that of its best chunk.
const WHOLE: f64 = 0.5;

/// What is ranked: a text in chunks, and the words that name it.
pub struct Entry<'a> {
    pub head: String,
    pub chunks: Vec<&'a str>,
}

/// How often a phrase occurs.
#[derive(Clone, Copy, Default)]
struct Count {
    /// Whether it occurs in the very words of the query.
    is_exact: bool,
    /// The sum of how well each occurrence matches.
    sum: f64,
}

/// By phrase of the query; only those that occur.
type Counts = BTreeMap<usize, Count>;

/// A counted text: a chunk or a whole entry.
struct Text {
    entry: usize,
    tokens: usize,
    counts: Counts,
}

/// The score of each entry for `query`: above 0 when one of its chunks, read with the head, has a
/// word of the query or one like it, else 0.
pub fn scores(entries: &[Entry], query: &str) -> Vec<f64> {
    let query = Query::new(query);
    let mut reader = Reader::new(&query);
    let mut chunks = Vec::new();
    let mut wholes = Vec::new();
    for (entry, content) in entries.iter().enumerate() {
        let (_, in_head) = reader.count_in(&content.head);
        let mut whole = Text {
            entry,
            tokens: 0,
            counts: in_head.clone(),
        };
        for chunk in &content.chunks {
            let (tokens, mut counts) = reader.count_in(chunk);
            whole.tokens += tokens;
            add(&mut whole.counts, &counts);
            add(&mut counts, &in_head);
            chunks.push(Text {
                entry,
                tokens,
                counts,
            });
        }
        wholes.push(whole);
    }
    let idf = idf(&chunks, query.phrases.len());
    let mut best = vec![0.0_f64; entries.len()];
    for (chunk, score) in chunks.iter().zip(bm25(&chunks, &idf)) {
        best[chunk.entry] = best[chunk.entry].max(score);
    }
    let entry_score = |(best, whole): (f64, f64)| {
        if best > 0.0 {
            (1.0 - WHOLE) * best + WHOLE * whole
        } else {
            0.0
        }
    };
    let whole = bm25(&wholes, &idf);
    best.into_iter().zip(whole).map(entry_score).collect()
}

fn add(to: &mut Counts, from: &Counts) {
    for (&phrase, count) in from {
        let total = to.entry(phrase).or_default();
        total.is_exact |= count.is_exact;
        total.sum += count.sum;
    }
}

/// The IDF of each phrase. Words that are only like those of the query do not make a phrase more
/// common, unless the store has no others.
fn idf(chunks: &[Text], phrases: usize) -> Vec<f64> {
    let mut exact = vec![0_usize; phrases];
    let mut any = vec![0_usize; phrases];
    for (&phrase, count) in chunks.iter().flat_map(|chunk| &chunk.counts) {
        exact[phrase] += usize::from(count.is_exact);
        any[phrase] += 1;
    }
    let number = chunks.len() as f64;
    let idf = |(exact, any)| {
        let with = if exact > 0 { exact } else { any } as f64;
        (1.0 + (number - with + 0.5) / (with + 0.5)).ln()
    };
    exact.into_iter().zip(any).map(idf).collect()
}

/// The score of each text, its length measured against the average of `texts`.
fn bm25(texts: &[Text], idf: &[f64]) -> Vec<f64> {
    let total: usize = texts.iter().map(|text| text.tokens).sum();
    // A head can match although no text has a token; the average must not be 0 then.
    let average = total.max(1) as f64 / texts.len().max(1) as f64;
    let score = |text: &Text| {
        let length = K1 * (1.0 - B + B * text.tokens as f64 / average);
        let part = |(&phrase, count): (&usize, &Count)| {
            idf[phrase] * (count.sum * (K1 + 1.0) / (count.sum + length))
        };
        text.counts.iter().map(part).sum()
    };
    texts.iter().map(score).collect()
}

/// The words of a query. A word such as `snake_case` holds several tokens and is matched as a phrase.
struct Query {
    /// Every token that occurs in a phrase, once.
    terms: Vec<Term>,
    phrases: Vec<Vec<usize>>,
    /// By term: the phrases that start with it.
    starting_with: Vec<Vec<usize>>,
}

impl Query {
    fn new(text: &str) -> Self {
        let text = text.to_lowercase();
        let mut terms = Vec::new();
        let mut phrases: Vec<Vec<usize>> = words(&text)
            .into_iter()
            .map(|word| phrase(&[word], &mut terms))
            .filter(|phrase| !phrase.is_empty())
            .collect();
        for pair in joined_pairs(&text) {
            let phrase = phrase(&pair, &mut terms);
            if !phrases.contains(&phrase) {
                phrases.push(phrase);
            }
        }
        let mut starting_with = vec![Vec::new(); terms.len()];
        for (number, phrase) in phrases.iter().enumerate() {
            starting_with[phrase[0]].push(number);
        }
        Self {
            terms,
            phrases,
            starting_with,
        }
    }
}

/// The tokens of `words` in a row, as numbers of `terms`, which gets the new ones.
fn phrase(words: &[&str], terms: &mut Vec<Term>) -> Vec<usize> {
    let mut phrase = Vec::new();
    for word in words {
        each_token(word, |token| {
            let known = terms.iter().position(|term| term.is(token));
            phrase.push(known.unwrap_or(terms.len()));
            if known.is_none() {
                terms.push(Term::new(token));
            }
        });
    }
    phrase
}

/// Counts the phrases of a query in texts.
struct Reader<'a> {
    query: &'a Query,
    /// Number of every distinct token read so far.
    tokens: HashMap<String, usize>,
    /// By token: the terms that it matches and how well.
    matching: Vec<Vec<(usize, f64)>>,
}

impl<'a> Reader<'a> {
    fn new(query: &'a Query) -> Self {
        Self {
            query,
            tokens: HashMap::new(),
            matching: Vec::new(),
        }
    }

    /// The number of tokens in `text` and the count of each phrase that occurs in it.
    fn count_in(&mut self, text: &str) -> (usize, Counts) {
        let mut tokens = Vec::new();
        each_token(text, |token| {
            let number = self.tokens.get(token).copied().unwrap_or_else(|| {
                let number = self.matching.len();
                self.tokens.insert(token.to_owned(), number);
                self.matching
                    .push(alike::matching(&self.query.terms, token));
                number
            });
            tokens.push(number);
        });
        let mut counts = Counts::new();
        for (at, &token) in tokens.iter().enumerate() {
            for &(term, _) in &self.matching[token] {
                for &phrase in &self.query.starting_with[term] {
                    let weight = self.weight(&self.query.phrases[phrase], &tokens[at..]);
                    if weight > 0.0 {
                        let count = counts.entry(phrase).or_default();
                        count.is_exact |= weight == 1.0;
                        count.sum += weight;
                    }
                }
            }
        }
        (tokens.len(), counts)
    }

    /// How well `tokens` start with `phrase`: the product over its terms, 0 when one is missing.
    fn weight(&self, phrase: &[usize], tokens: &[usize]) -> f64 {
        if tokens.len() < phrase.len() {
            return 0.0;
        }
        let weight = |(term, token): (&usize, &usize)| {
            let found = self.matching[*token].iter().find(|(t, _)| t == term);
            found.map_or(0.0, |(_, weight)| *weight)
        };
        phrase.iter().zip(tokens).map(weight).product()
    }
}

fn is_in_word(c: char) -> bool {
    is_alphanumeric(c) || c == '_'
}

/// The distinct words of a lowercase query that have two characters or more, not only underscores.
fn words(text: &str) -> Vec<&str> {
    let mut seen = HashSet::new();
    text.split(|c| !is_in_word(c))
        .filter(|word| word.chars().nth(1).is_some() && word.contains(is_alphanumeric))
        .filter(|word| seen.insert(*word))
        .collect()
}

/// The neighbouring words, of one character too, with a single sign between them that is not a
/// space, as in `foo-bar` or `src/foo`.
fn joined_pairs(text: &str) -> Vec<[&str; 2]> {
    let mut pairs = Vec::new();
    let mut left = "";
    // Each piece is a word, maybe empty, and the sign after it.
    for piece in text.split_inclusive(|c| !is_in_word(c)) {
        let word = piece.trim_end_matches(|c| !is_in_word(c));
        let is_word = |word: &str| word.contains(is_alphanumeric);
        if is_word(left) && is_word(word) {
            pairs.push([left, word]);
        }
        left = if piece.ends_with(char::is_whitespace) {
            ""
        } else {
            word
        };
    }
    pairs
}

/// A letter or a number of any script. Unlike `char::is_alphanumeric` it takes no combining marks.
pub fn is_alphanumeric(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphanumeric();
    }
    matches!(
        c.general_category_group(),
        GeneralCategoryGroup::Letter | GeneralCategoryGroup::Number
    )
}

/// Calls `found` with each token of `text`: a run of letters and numbers, folded.
fn each_token(text: &str, mut found: impl FnMut(&str)) {
    let mut token = String::new();
    for c in text.chars() {
        if is_alphanumeric(c)
            || !c.is_ascii() && c.general_category() == GeneralCategory::PrivateUse
        {
            token.push(fold(c));
        } else if !token.is_empty() && !is_joining_mark(c) {
            found(&token);
            token.clear();
        }
    }
    if !token.is_empty() {
        found(&token);
    }
}

/// The combining marks that FTS5 drops without ending the token.
fn is_joining_mark(c: char) -> bool {
    matches!(c,
        '\u{300}'..='\u{304}' | '\u{306}'..='\u{30c}' | '\u{30f}' | '\u{311}' | '\u{31b}'
        | '\u{323}'..='\u{328}' | '\u{32d}' | '\u{32e}' | '\u{330}' | '\u{331}')
}

/// Lowercase, and without the diacritic when `c` is an ASCII letter with a single one: `é` becomes
/// `e`, but `й` and `ấ` stay, as in FTS5.
fn fold(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    let lower = match c {
        'ſ' | 'ẛ' => 's',
        'µ' => 'μ',
        'ϐ' => 'β',
        'ϵ' => 'ε',
        'ϑ' => 'θ',
        '\u{1fbe}' => 'ι',
        'ϰ' => 'κ',
        'ϖ' => 'π',
        'ϱ' => 'ρ',
        'ς' => 'σ',
        'ϕ' => 'φ',
        // Only `İ` has a longer lowercase form: `i` and a combining dot.
        _ => c.to_lowercase().next().unwrap_or(c),
    };
    let mut base = lower;
    let mut parts = 0;
    decompose_canonical(lower, |part| {
        if parts == 0 {
            base = part;
        }
        parts += 1;
    });
    if parts == 2 && base.is_ascii_alphabetic() {
        base
    } else {
        lower
    }
}
