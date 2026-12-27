//! What the pages of the account's profiles show of one, and the calls they share.

use bale_core::api::ApiError;
use bale_core::household::Member;

use crate::host::Viewer;

/// Stands in for a picture: the name's first letter.
pub fn initial(name: &str) -> String {
    let Some(first) = name.chars().next() else {
        return "?".to_owned();
    };
    bale_core::dotnet::char_to_upper_invariant(first).to_string()
}

/// The key of a member's picture, which is its address.
pub fn picture_key(member: &Member) -> Option<String> {
    Some(member.picture.as_ref()?.url().to_owned())
}

pub fn viewer(member: &Member) -> Viewer {
    Viewer {
        id: member.id().unwrap_or_default().to_owned(),
        name: member.name().to_owned(),
        picture: picture_key(member),
    }
}

/// A read that the page doesn't wait for any more says nothing.
pub fn is_stopped(error: &ApiError) -> bool {
    matches!(error, ApiError::Stopped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_letter_stands_in_for_the_picture() {
        for (name, letter) in [("sam", "S"), ("Åsa", "Å"), ("", "?"), ("4u", "4")] {
            assert_eq!(initial(name), letter);
        }
    }
}
