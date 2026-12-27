//! The command-line tool's file: written by .NET before, and read by whoever still has an older tool.

use std::path::PathBuf;

use super::*;
use crate::api::Stop;
use crate::sign_in::in_a_file::server_of;

/// A folder that goes with the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = format!("bale-sign-in-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        let _ = std::fs::remove_dir_all(&folder);
        Folder(folder)
    }

    /// In a folder that isn't there yet.
    fn file(&self) -> PathBuf {
        self.0.join("inner").join("session.json")
    }

    fn holds(&self) -> String {
        std::fs::read_to_string(self.file()).unwrap()
    }

    fn put(&self, text: &str) {
        std::fs::create_dir_all(self.file().parent().unwrap()).unwrap();
        std::fs::write(self.file(), text).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const SERVER: &str = "http://media.example.com";

#[test]
fn the_file_is_the_one_that_dotnet_wrote_and_nobody_else_may_read_it() {
    let folder = Folder::new("written");
    let sign_in = login(|_| tokens("new"));
    assert!(sign_in.keep_in_file(folder.file(), SERVER.into()).unwrap());
    let text =
        r#"{"Server":"http://media.example.com","RefreshToken":"refresh","ProfileId":"profile"}"#;
    assert_eq!(folder.holds(), text);
    assert_eq!(server_of(&folder.file()).as_deref(), Some(SERVER));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(folder.file())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn a_renewed_login_is_in_the_file_at_once() {
    let folder = Folder::new("renewed");
    let sign_in = login(|_| tokens("new"));
    sign_in.keep_in_file(folder.file(), SERVER.into()).unwrap();
    sign_in
        .renew_if_needed(&Stop::default(), Some("old"))
        .unwrap();
    let text =
        r#"{"Server":"http://media.example.com","RefreshToken":"next","ProfileId":"profile"}"#;
    assert_eq!(folder.holds(), text);
}

#[test]
fn a_kept_login_is_renewed_and_acts_as_its_profile() {
    let folder = Folder::new("resumed");
    folder.put(r#"{"Server":"http://media.example.com","RefreshToken":"kept","ProfileId":"p2"}"#);
    let sign_in = login(|sent| {
        assert_eq!(sent, "kept");
        tokens("new")
    });
    sign_in.forget();
    assert!(matches!(sign_in.resume_from_file(&folder.file()), Ok(true)));
    let known = sign_in.known();
    assert!(known.is_signed_in);
    assert_eq!(known.profile.as_deref(), Some("p2"));
    assert!(
        folder
            .holds()
            .contains(r#""RefreshToken":"next","ProfileId":"p2""#)
    );
}

#[test]
fn a_file_without_a_profile_acts_as_nobody() {
    let folder = Folder::new("no-profile");
    folder.put(r#"{"Server":"http://media.example.com","RefreshToken":"kept","ProfileId":null}"#);
    let sign_in = login(|_| tokens("new"));
    sign_in.forget();
    assert!(matches!(sign_in.resume_from_file(&folder.file()), Ok(true)));
    assert_eq!(sign_in.known().profile, None);
}

#[test]
fn without_a_file_or_with_a_refused_login_nobody_is_signed_in() {
    let folder = Folder::new("refused");
    let sign_in = login(|_| refused(401));
    sign_in.forget();
    assert!(matches!(
        sign_in.resume_from_file(&folder.file()),
        Ok(false)
    ));
    folder.put("no json");
    assert!(matches!(
        sign_in.resume_from_file(&folder.file()),
        Ok(false)
    ));
    assert_eq!(server_of(&folder.file()), None);
    folder.put(r#"{"Server":"http://media.example.com","RefreshToken":"kept"}"#);
    assert!(matches!(
        sign_in.resume_from_file(&folder.file()),
        Ok(false)
    ));
    assert!(!sign_in.known().is_signed_in);
}
