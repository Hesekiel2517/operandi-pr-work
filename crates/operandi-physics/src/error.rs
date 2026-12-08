//! Errors. Bad input returns an error, never a panic.

use std::fmt;

#[derive(Debug)]
pub enum PhysicsError {
    /// The setup can't be simulated; the message says why.
    InvalidSetup(String),
    /// Reading or writing a file failed.
    Io(std::io::Error),
    /// A cache file is damaged, from a newer version or not a cache at all.
    Format(String),
    /// The solver couldn't save or restore its state.
    Solver(String),
}

pub type Result<T> = std::result::Result<T, PhysicsError>;

impl fmt::Display for PhysicsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PhysicsError::InvalidSetup(m) => write!(f, "invalid simulation setup: {m}"),
            PhysicsError::Io(e) => write!(f, "simulation cache file: {e}"),
            PhysicsError::Format(m) => write!(f, "simulation cache format: {m}"),
            PhysicsError::Solver(m) => write!(f, "solver: {m}"),
        }
    }
}

impl std::error::Error for PhysicsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            PhysicsError::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for PhysicsError {
    fn from(e: std::io::Error) -> Self {
        PhysicsError::Io(e)
    }
}
