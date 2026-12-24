//! How well one word stands for another: the same word, the same stem, or the same sound in the other
//! script (Cyrillic and Latin).

use rust_stemmers::{Algorithm, Stemmer};

/// How much of a match a word with the same stem is.
const STEM: f64 = 0.2;
/// How much of a match a word of the other script that sounds alike is.
const SOUND: f64 = 0.5;
/// The largest distance of two words that sound alike, as a share of the longer spelling.
const SOUND_DISTANCE: f64 = 0.13;
/// The shortest query word, and the shortest spelling, that stands for more than itself.
const MIN_LETTERS: usize = 3;

/// A folded query word with what is needed to find the words like it.
pub struct Term {
    word: String,
    /// Only a word of letters stands for more than itself.
    is_widened: bool,
    stem: String,
    sounds: Vec<Vec<char>>,
}

impl Term {
    pub fn new(word: &str) -> Self {
        Self {
            word: word.to_owned(),
            is_widened: is_of_letters(word) && word.chars().count() >= MIN_LETTERS,
            stem: stem(word),
            sounds: sounds(word),
        }
    }

    pub fn is(&self, word: &str) -> bool {
        self.word == word
    }
}

/// The numbers of the `terms` that the folded `word` matches, and how well: 1 is the same word.
pub fn matching(terms: &[Term], word: &str) -> Vec<(usize, f64)> {
    let is_of_letters = is_of_letters(word);
    // The spellings are slow to make and do not depend on the term.
    let mut spellings = None;
    let mut weight = |term: &Term| {
        if term.is(word) {
            1.0
        } else if !is_of_letters || !term.is_widened {
            0.0
        } else if is_latin(word) == is_latin(&term.word) {
            let is_same = start(word) == start(&term.word) && stem(word) == term.stem;
            if is_same { STEM } else { 0.0 }
        } else {
            let spellings = spellings.get_or_insert_with(|| sounds(word));
            let is_near = |a: &Vec<char>| spellings.iter().any(|b| sounds_alike(a, b));
            if term.sounds.iter().any(is_near) {
                SOUND
            } else {
                0.0
            }
        }
    };
    let weights = terms.iter().map(&mut weight).enumerate();
    weights.filter(|(_, weight)| *weight > 0.0).collect()
}

fn is_of_letters(word: &str) -> bool {
    word.chars().all(char::is_alphabetic)
}

fn is_latin(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii())
}

/// The first two letters. Words that differ in them are not compared by stem, which would be slow.
fn start(word: &str) -> (Option<char>, Option<char>) {
    let mut letters = word.chars().map(|c| if c == 'ё' { 'е' } else { c });
    (letters.next(), letters.next())
}

/// The Snowball stem, Russian for a Cyrillic word and English for any other.
fn stem(word: &str) -> String {
    if word.starts_with(|c: char| ('а'..='ё').contains(&c)) {
        let word = word.replace('ё', "е");
        return Stemmer::create(Algorithm::Russian).stem(&word).into_owned();
    }
    Stemmer::create(Algorithm::English).stem(word).into_owned()
}

fn sounds_alike(a: &[char], b: &[char]) -> bool {
    let longer = a.len().max(b.len());
    a.len().min(b.len()) >= MIN_LETTERS
        && a.len().abs_diff(b.len()) <= 2
        && distance(a, b) / longer as f64 <= SOUND_DISTANCE
}

/// The edit distance of two spellings, where like sounds and vowels cost less.
fn distance(a: &[char], b: &[char]) -> f64 {
    let mut row = vec![0.0];
    for (at, &y) in b.iter().enumerate() {
        row.push(row[at] + drop_cost(y));
    }
    for &x in a {
        let mut diagonal = row[0];
        row[0] += drop_cost(x);
        for (at, &y) in b.iter().enumerate() {
            let changed = diagonal + change_cost(x, y);
            diagonal = row[at + 1];
            row[at + 1] = changed
                .min(diagonal + drop_cost(x))
                .min(row[at] + drop_cost(y));
        }
    }
    row[b.len()]
}

fn is_vowel(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'i' | 'o' | 'u')
}

fn drop_cost(c: char) -> f64 {
    if is_vowel(c) { 0.5 } else { 1.0 }
}

fn change_cost(a: char, b: char) -> f64 {
    if a == b {
        return 0.0;
    }
    let is_near = is_vowel(a) && is_vowel(b)
        || matches!(
            (a.min(b), a.max(b)),
            ('C', 'S' | 'k' | 'j') | ('s', 'z') | ('g', 'j') | ('c', 's' | 't') | ('f', 'v')
        );
    if is_near { 0.25 } else { 1.0 }
}

/// The rough common spellings of a Russian loan word or its English original. `C` is the sound of
/// `ch`, `S` that of `sh`. A Russian word is spelled by its stem. The stemmer takes the end of
/// `сигнал` and `сигнала` for that of a verb, so such a word is also spelled with its `л`.
fn sounds(word: &str) -> Vec<Vec<char>> {
    if is_latin(word) {
        return vec![without_doubles(&latin_sound(word))];
    }
    let stem = stem(word);
    let mut spellings = vec![cyrillic_sounds(&stem)];
    if let Some("л" | "ла") = word.replace('ё', "е").strip_prefix(&stem) {
        spellings.push(cyrillic_sounds(&(stem + "л")));
    }
    spellings
}

fn cyrillic_sounds(word: &str) -> Vec<char> {
    let word = word.replace("дж", "ж");
    without_doubles(&word.chars().filter_map(cyrillic_sound).collect::<String>())
}

fn without_doubles(spelling: &str) -> Vec<char> {
    let mut letters: Vec<char> = spelling.chars().collect();
    letters.dedup();
    letters
}

fn latin_sound(word: &str) -> String {
    const ENDINGS: [(&str, &str); 11] = [
        ("ations", "at"),
        ("ation", "at"),
        ("tions", "t"),
        ("tion", "t"),
        ("ings", ""),
        ("ing", ""),
        ("ies", "i"),
        ("es", ""),
        ("s", ""),
        ("ed", ""),
        ("e", ""),
    ];
    // Applied one after the other: a later one sees what an earlier one wrote.
    const SPELLINGS: [(&str, &str); 19] = [
        ("tch", "C"),
        ("sch", "S"),
        ("ch", "C"),
        ("sh", "S"),
        ("ph", "f"),
        ("th", "t"),
        ("ck", "k"),
        ("qu", "kv"),
        ("x", "ks"),
        ("ce", "se"),
        ("ci", "si"),
        ("cy", "si"),
        ("c", "k"),
        ("w", "v"),
        ("y", "i"),
        ("ee", "i"),
        ("oo", "u"),
        ("ea", "i"),
        ("au", "av"),
    ];
    let mut spelling = ENDINGS
        .iter()
        .filter(|(ending, _)| word.len() > ending.len() + 2)
        .find_map(|(ending, by)| Some(word.strip_suffix(ending)?.to_owned() + by))
        .unwrap_or_else(|| word.to_owned());
    for (from, to) in SPELLINGS {
        if spelling.contains(from) {
            spelling = spelling.replace(from, to);
        }
    }
    spelling
}

fn cyrillic_sound(c: char) -> Option<char> {
    Some(match c {
        'а' | 'я' => 'a',
        'б' => 'b',
        'в' => 'v',
        'г' => 'g',
        'д' => 'd',
        'е' | 'ё' | 'э' => 'e',
        'ж' => 'j',
        'з' => 'z',
        'и' | 'й' | 'ы' => 'i',
        'к' => 'k',
        'л' => 'l',
        'м' => 'm',
        'н' => 'n',
        'о' => 'o',
        'п' => 'p',
        'р' => 'r',
        'с' => 's',
        'т' => 't',
        'у' | 'ю' => 'u',
        'ф' => 'f',
        'х' => 'h',
        'ц' => 'c',
        'ч' => 'C',
        'ш' | 'щ' => 'S',
        _ => return None,
    })
}
