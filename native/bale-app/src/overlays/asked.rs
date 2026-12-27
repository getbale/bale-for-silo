//! What a page asks of the layer over it, among the rest that it asks.

use super::Toast;
use crate::host::Request;

#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    Toast(Toast),
}

impl Asked {
    /// Back comes what is for the host.
    pub fn of(request: Request) -> Result<Self, Box<Request>> {
        match request {
            Request::Toast { text, kind } => Ok(Self::Toast(Toast {
                title: text,
                detail: None,
                kind,
            })),
            request => Err(Box::new(request)),
        }
    }
}
