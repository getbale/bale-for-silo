use super::player::Folder;
use crate::api::ApiError;
use crate::player_session::error::SessionError;
use crate::player_session::journal::*;

/// As the app's last C# version wrote it (tests/Bale.Core.Tests/PlaybackJournalFileTests.cs writes it again).
const WRITTEN_BEFORE: &str =
    include_str!("../../../../../tests/Bale.Core.Tests/Fixtures/playback-journal-v1.json");

fn files(folder: &Folder) -> usize {
    std::fs::read_dir(&folder.0).unwrap().count()
}

#[test]
fn a_file_from_before_is_read_and_written_the_same() {
    let folder = Folder::new();
    let journal = Journal::new(Some(folder.journal()));
    std::fs::create_dir_all(&folder.0).unwrap();
    std::fs::write(folder.journal(), WRITTEN_BEFORE).unwrap();
    let entries = journal.read().unwrap();
    assert_eq!(entries[0].stop.as_ref().unwrap().stop_id, "stop-id");
    assert_eq!(entries[0].last_position.unwrap().position, 12.5);
    assert!(entries[1].terminal && entries[1].last_position.is_none());

    journal.write(&entries).unwrap();
    let written = std::fs::read_to_string(folder.journal()).unwrap();
    assert_eq!(written, WRITTEN_BEFORE);
    journal.write(&entries[1..]).unwrap();
    assert_eq!(journal.read().unwrap(), entries[1..]);
    assert_eq!(files(&folder), 1);
}

#[test]
fn without_a_file_or_its_folder_it_is_empty() {
    let folder = Folder::new();
    assert_eq!(Journal::new(Some(folder.journal())).read().unwrap(), []);
    std::fs::create_dir_all(&folder.0).unwrap();
    assert_eq!(Journal::new(Some(folder.journal())).read().unwrap(), []);
}

#[test]
fn a_damaged_file_is_an_error_and_stays() {
    let folder = Folder::new();
    let journal = Journal::new(Some(folder.journal()));
    std::fs::create_dir_all(&folder.0).unwrap();
    for text in ["{incomplete", "", "{}", r#"[{"session_id":"session"}]"#] {
        std::fs::write(folder.journal(), text).unwrap();
        let error = journal.read().unwrap_err();
        assert!(matches!(error, SessionError::DamagedJournal), "{text}");
        assert_eq!(std::fs::read_to_string(folder.journal()).unwrap(), text);
    }
    std::fs::write(folder.journal(), "null").unwrap();
    let error = journal.read().unwrap_err();
    let is_empty = matches!(error, SessionError::Api(ApiError::Invalid(message))
        if message == "The playback journal is empty.");
    assert!(is_empty);
}

#[test]
fn a_write_that_fails_leaves_the_file_and_nothing_else() {
    let folder = Folder::new();
    // The file can't take the place of a folder that isn't empty.
    std::fs::create_dir_all(folder.journal().join("in the way")).unwrap();
    let error = Journal::new(Some(folder.journal())).write(&[]).unwrap_err();
    assert!(matches!(error, SessionError::Journal(_)));
    assert_eq!(files(&folder), 1);
}
