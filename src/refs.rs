//! The ID grammar (`<prefix>-` and three or more digits) shared by discovery, status and cites.

/// The numeric identity of an ID, so that `D-007` and `D-0007` are the same decision.
///
/// It is kept as decimal digits without leading zeros: an ID may be longer than any machine integer.
/// The derived order (length, then digits) is the numeric order.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Number {
    len: usize,
    digits: String,
}

impl Number {
    fn new(digits: &str) -> Self {
        let digits = digits.trim_start_matches('0').to_owned();
        Self {
            len: digits.len(),
            digits,
        }
    }

    pub fn zero() -> Self {
        Self::new("")
    }

    pub fn next(&self) -> Self {
        let kept = self.digits.trim_end_matches('9');
        let nines = self.len - kept.len();
        let mut digits = kept.to_owned();
        let last = digits.pop().unwrap_or('0');
        digits.push(char::from(last as u8 + 1));
        digits.push_str(&"0".repeat(nines));
        Self::new(&digits)
    }

    /// The ID with this number, zero-padded to three digits.
    pub fn to_id(&self, prefix: &str) -> String {
        format!("{prefix}-{:0>3}", self.digits)
    }
}

/// An ID at the very start of `text`: the ID, its number and the rest of `text`.
/// The digits are taken greedily; the caller checks what may follow them.
pub fn leading_id<'a>(text: &'a str, prefix: &str) -> Option<(&'a str, Number, &'a str)> {
    let digits = text.strip_prefix(prefix)?.strip_prefix('-')?;
    let count = digits.bytes().take_while(u8::is_ascii_digit).count();
    if count < 3 {
        return None;
    }
    let (id, rest) = text.split_at(text.len() - digits.len() + count);
    Some((id, Number::new(&digits[..count]), rest))
}

/// The number of `token` when the whole token is an ID.
pub fn id_number(token: &str, prefix: &str) -> Option<Number> {
    match leading_id(token, prefix) {
        Some((_, number, "")) => Some(number),
        _ => None,
    }
}

pub fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Every ID in `text` that stands as a word of its own, in text order.
pub fn ids_in<'a>(text: &'a str, prefix: &str) -> Vec<(&'a str, Number)> {
    text.match_indices(&format!("{prefix}-"))
        .filter(|(at, _)| !text[..*at].bytes().next_back().is_some_and(is_word_byte))
        .filter_map(|(at, _)| leading_id(&text[at..], prefix))
        .filter(|(_, _, rest)| !rest.bytes().next().is_some_and(is_word_byte))
        .map(|(id, number, _)| (id, number))
        .collect()
}
