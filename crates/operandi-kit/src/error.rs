// SPDX-License-Identifier: MIT
//! Why a tool can't do what was asked.
use std::fmt;

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// A sentence for the person using the tool, such as "Select at least one
/// polygon". Operandi shows it and leaves the mesh as it was. Make one from
/// text: `return Err("Select at least one polygon".into())`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Error(String);

impl Error {
    pub fn new(sentence: impl Into<String>) -> Self {
        Self(sentence.into())
    }
}

impl From<&str> for Error {
    fn from(sentence: &str) -> Self {
        Self::new(sentence)
    }
}

impl From<String> for Error {
    fn from(sentence: String) -> Self {
        Self::new(sentence)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}
