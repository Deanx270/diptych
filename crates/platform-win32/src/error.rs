use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Win32Error {
    pub operation: &'static str,
    pub code: u32,
}

impl Win32Error {
    #[must_use]
    pub fn new(operation: &'static str, code: u32) -> Self {
        Self { operation, code }
    }
}

impl fmt::Display for Win32Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "win32 {} failed (error {})", self.operation, self.code)
    }
}

impl std::error::Error for Win32Error {}
