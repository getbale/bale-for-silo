//! One part of the page, as far as it is known.

/// Whether a part is being read stands in `Reads`.
#[derive(Debug, Default)]
pub enum Part<T> {
    #[default]
    Missing,
    Here(T),
    /// Not read again by itself.
    Failed,
}

impl<T> Part<T> {
    pub fn get(&self) -> Option<&T> {
        match self {
            Self::Here(value) => Some(value),
            Self::Missing | Self::Failed => None,
        }
    }

    pub fn get_mut(&mut self) -> Option<&mut T> {
        match self {
            Self::Here(value) => Some(value),
            Self::Missing | Self::Failed => None,
        }
    }

    pub fn is_missing(&self) -> bool {
        matches!(self, Self::Missing)
    }

    /// A read of it failed: what is here stays.
    pub fn fail(&mut self) {
        if self.is_missing() {
            *self = Self::Failed;
        }
    }

    pub fn has_failed(&self) -> bool {
        matches!(self, Self::Failed)
    }

    /// After a failure it is wanted again.
    pub fn retry(&mut self) {
        if self.has_failed() {
            *self = Self::Missing;
        }
    }
}
