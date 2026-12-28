//! What the debug server says to a request.

use std::borrow::Cow;

pub const OK: &str = "200 OK";
pub const BAD_REQUEST: &str = "400 Bad Request";
pub const NOT_FOUND: &str = "404 Not Found";
pub const TIMEOUT: &str = "408 Request Timeout";
pub const CONFLICT: &str = "409 Conflict";
pub const FAILED: &str = "500 Internal Server Error";
pub const UNAVAILABLE: &str = "503 Service Unavailable";

const TEXT: &str = "text/plain; charset=utf-8";
/// `E_UNEXPECTED`: a command panicked.
const UNEXPECTED: i32 = 0x8000_FFFF_u32 as i32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub status: Cow<'static, str>,
    /// The content's type.
    pub kind: Cow<'static, str>,
    pub body: Vec<u8>,
}

impl Answer {
    pub fn text(status: &'static str, text: impl Into<String>) -> Self {
        Self {
            status: status.into(),
            kind: TEXT.into(),
            body: text.into().into_bytes(),
        }
    }

    pub fn ok(text: impl Into<String>) -> Self {
        Self::text(OK, text)
    }

    pub fn bad(text: impl Into<String>) -> Self {
        Self::text(BAD_REQUEST, text)
    }

    pub fn conflict(text: impl Into<String>) -> Self {
        Self::text(CONFLICT, text)
    }

    /// The command failed. Its code only: a failure's text may have an address in it.
    pub fn failed(hresult: i32) -> Self {
        Self::text(FAILED, format!("debug command failed hr=0x{hresult:08X}\n"))
    }

    pub fn panicked() -> Self {
        Self::failed(UNEXPECTED)
    }

    pub fn is_ok(&self) -> bool {
        self.status == OK
    }

    /// Before the status's words.
    pub fn code(&self) -> &str {
        self.status.split(' ').next().unwrap_or_default()
    }

    /// A host that doesn't know the command says no more than that.
    pub fn is_unknown(&self) -> bool {
        self.status == NOT_FOUND && self.body.is_empty()
    }

    /// The whole answer as HTTP has it.
    pub fn bytes(&self) -> Vec<u8> {
        let head = format!(
            "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            self.status,
            self.kind,
            self.body.len()
        );
        [head.as_bytes(), &self.body].concat()
    }
}

#[cfg(test)]
impl Answer {
    /// The status and the text.
    pub fn read(&self) -> (&str, &str) {
        (&self.status, std::str::from_utf8(&self.body).unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_http() {
        let answer = Answer::ok("né\n");
        assert_eq!(
            String::from_utf8(answer.bytes()).unwrap(),
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: 4\r\nConnection: close\r\n\r\nné\n"
        );
        assert_eq!(answer.code(), "200");
    }

    #[test]
    fn a_failure_is_a_code() {
        let failed = Answer::failed(0x8000_4005_u32 as i32);
        let text = "debug command failed hr=0x80004005\n";
        assert_eq!(failed.read(), (FAILED, text));
        assert!(!failed.is_unknown());
        assert!(Answer::text(NOT_FOUND, "").is_unknown());
        assert!(!Answer::text(NOT_FOUND, "x").is_unknown());
    }
}
