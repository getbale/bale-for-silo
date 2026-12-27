//! The kinds of titles that a page's pills choose from.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Media {
    All,
    Movies,
    Series,
    Audiobooks,
    Music,
}

impl Media {
    /// In the order of the pills.
    pub const EVERY: [Self; 5] = [
        Self::All,
        Self::Movies,
        Self::Series,
        Self::Audiobooks,
        Self::Music,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Movies => "Movies",
            Self::Series => "Series",
            Self::Audiobooks => "Audiobooks",
            Self::Music => "Music",
        }
    }

    /// The server's name of it; None for all.
    pub fn kind(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Movies => Some("movie"),
            Self::Series => Some("series"),
            Self::Audiobooks => Some("audiobook"),
            Self::Music => Some("music"),
        }
    }
}
