//! What a viewer's build has in the place of sample.rs: nothing is made up.

use super::SignInPage;

/// There is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {}

impl Sample {
    pub fn of_address() -> Option<Self> {
        None
    }

    pub fn of_code() -> Option<Self> {
        None
    }
}

impl SignInPage {
    pub(super) fn open_sample(&mut self, sample: Sample) {
        match sample {}
    }
}
