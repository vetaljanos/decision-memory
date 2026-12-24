//! The one error type: exit code, stable error code, message and extra JSON fields.

use serde_json::{Map, Value};

pub const REFUSAL: u8 = 1;
pub const USAGE: u8 = 2;

#[derive(Debug)]
pub struct Error {
    pub exit_code: u8,
    code: &'static str,
    pub message: String,
    extra: Map<String, Value>,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// The request was understood and refused (exit 1).
    pub fn refusal(code: &'static str, message: String) -> Self {
        Self::new(REFUSAL, code, message)
    }

    /// The command line is wrong (exit 2).
    pub fn usage(message: String) -> Self {
        Self::new(USAGE, "usage", message)
    }

    /// The configuration is wrong (exit 2); `key` names the offending key.
    pub fn config(key: &str, message: String) -> Self {
        Self::new(USAGE, "config", message).with("key", key)
    }

    /// The configuration is valid but rules the request out (exit 2).
    pub fn disabled(code: &'static str, message: String) -> Self {
        Self::new(USAGE, code, message)
    }

    fn new(exit_code: u8, code: &'static str, message: String) -> Self {
        Self {
            exit_code,
            code,
            message,
            extra: Map::new(),
        }
    }

    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.extra.insert(key.to_owned(), value.into());
        self
    }

    pub fn to_json(&self) -> Value {
        let mut object = Map::new();
        object.insert("code".to_owned(), self.code.into());
        object.insert("message".to_owned(), self.message.as_str().into());
        object.extend(self.extra.clone());
        object.into()
    }
}
