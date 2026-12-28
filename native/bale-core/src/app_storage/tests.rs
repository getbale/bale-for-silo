use super::memory::{MemorySecrets, MemorySettings};
use super::names::{self, Kind, Use};
use super::*;

mod device;
mod profile;
mod sign_ins;
mod stored_names;

/// Stores of a new device, and their contents.
fn new_device() -> (Stores, MemorySettings, MemorySecrets) {
    let (settings, secrets) = (MemorySettings::default(), MemorySecrets::default());
    let stores = Stores {
        settings: Box::new(settings.clone()),
        secrets: Box::new(secrets.clone()),
        ..memory::open()
    };
    (stores, settings, secrets)
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

const REFUSED: StoreError = StoreError(0x8000_4005_u32 as i32);

/// Settings that Windows can't open.
struct Broken;

impl Settings for Broken {
    fn read(&self, _: &str) -> Result<Option<Value>, StoreError> {
        Err(REFUSED)
    }
    fn all(&self) -> Result<Vec<(String, Value)>, StoreError> {
        Err(REFUSED)
    }
    fn write(&self, _: &str, _: Value) -> Result<(), StoreError> {
        Err(REFUSED)
    }
    fn remove(&self, _: &str) -> Result<(), StoreError> {
        Err(REFUSED)
    }
}

pub(crate) fn broken_device() -> Stores {
    Stores {
        settings: Box::new(Broken),
        ..memory::open()
    }
}

/// Every name as C# spelled it before this table was made, with the type C# wrote.
#[test]
fn the_names_are_those_of_the_versions_before() {
    let hash = "0A".repeat(32);
    let short = "0a".repeat(12);
    let expected = [
        ("DeviceId".to_owned(), Kind::Text),
        ("OpenProfileAutomatically".into(), Kind::YesNo),
        ("ProfileRememberOfferAnswered".into(), Kind::YesNo),
        ("SdrWhiteNits".into(), Kind::Whole),
        ("HardwareDecodingMode".into(), Kind::Text),
        ("calendar.filter".into(), Kind::Text),
        (names::SERVER_NAME.of("https://tv.example:8443"), Kind::Text),
        ("ServerMark.https://tv.example".into(), Kind::Text),
        ("ServerAccent.https://tv.example".into(), Kind::Text),
        ("PlaybackLogin.server.account".into(), Kind::Text),
        (
            "ServerScope.server.account.profile.Movies".into(),
            Kind::Text,
        ),
        ("AccentOverride.account/profile".into(), Kind::Text),
        (format!("nav.show_audiobooks.{hash}"), Kind::YesNo),
        (format!("LibraryBrowse.{hash}"), Kind::Text),
        (format!("LibraryBrowse.{hash}.preserve"), Kind::YesNo),
        (format!("buffering_mode.{short}"), Kind::Text),
        (format!("title_art.{short}"), Kind::Text),
        (format!("episode_images.{short}"), Kind::Text),
        (format!("subtitles_match_device.{short}"), Kind::Text),
    ];
    for (name, kind) in expected {
        let row = names::of_setting(&name).unwrap_or_else(|| panic!("{name}"));
        assert_eq!((row.kind, row.used), (kind, Use::Kept), "{name}");
    }
    for (name, kind) in [
        ("ServerUrl", Kind::Text),
        ("ProfileId", Kind::Text),
        ("ProfileName", Kind::Text),
        ("ProfileAvatar", Kind::Text),
        ("AccountName", Kind::Text),
        ("AccessTokenExpiresAt", Kind::Long),
        ("Scope.profile.Movies", Kind::Text),
    ] {
        let row = names::of_setting(name).unwrap_or_else(|| panic!("{name}"));
        assert_eq!((row.kind, row.used), (kind, Use::Migration), "{name}");
    }
    // Rust's own.
    let row = names::of_setting("ServerRowLimit.https://tv.example").unwrap();
    assert_eq!((row.kind, row.used), (Kind::Whole, Use::Kept));
    // The layout comparison went with XAML's pages.
    for name in ["debug.layout.margin", "debug.layout.text"] {
        let row = names::of_setting(name).unwrap_or_else(|| panic!("{name}"));
        assert_eq!((row.kind, row.used), (Kind::Text, Use::Retired), "{name}");
    }
    assert_eq!(
        names::SECRETS,
        ["Bale.Silo", "Bale.Silo.Access", "Bale.Silo.Profile"]
    );
}

#[test]
fn a_name_that_only_begins_like_a_known_one_is_unknown() {
    for name in ["DeviceId2", "ServerName.", "ServerUrl.x", "Unheard.of", ""] {
        assert!(names::of_setting(name).is_none(), "{name}");
    }
    assert!(names::is_known_file("servers.v2.json.tmp"));
    assert!(names::is_known_file("playback.v1.json.0123.tmp"));
    assert!(!names::is_known_file("servers.v2.json.bak"));
    assert!(!names::is_known_file("servers.v3.json"));
}

#[test]
fn a_file_that_cannot_be_read_is_not_a_missing_one() {
    let folder = std::env::temp_dir().join(format!("bale-storage-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    assert_eq!(files::read(&folder.join("none.json")).unwrap(), None);
    assert!(files::read(&folder).is_err());
    let marked = folder.join("marked.json");
    std::fs::write(&marked, b"\xEF\xBB\xBF{}").unwrap();
    assert_eq!(files::read(&marked).unwrap().as_deref(), Some("{}"));
    files::write(&marked, "[1]").unwrap();
    assert_eq!(files::read(&marked).unwrap().as_deref(), Some("[1]"));
    assert!(!folder.join("marked.json.tmp").exists());
    // A file that can't be put in its place leaves what was there.
    std::fs::create_dir(folder.join("marked.json.tmp")).unwrap();
    assert!(files::write(&marked, "[2]").is_err());
    assert_eq!(files::read(&marked).unwrap().as_deref(), Some("[1]"));
    std::fs::remove_dir_all(&folder).unwrap();
}

#[cfg(feature = "debug-probes")]
#[test]
fn the_listing_shows_no_value_and_nobodys_name() {
    let settings = MemorySettings::default();
    settings.put("DeviceId", Value::Text("secretdevice".into()));
    settings.put("SdrWhiteNits", Value::Text("203".into()));
    settings.put(
        "ServerName.https://secret.example",
        Value::Text("Secret home".into()),
    );
    settings.put("ServerScope.secretid.secretprofile.Movies", Value::Other);
    settings.put("AccessTokenExpiresAt", Value::Long(1));
    settings.put("Dav1dGpuFilmGrain", Value::YesNo(true));
    settings.put("secretname", Value::Whole(7));
    let secrets = MemorySecrets::default();
    secrets.put("Bale.Silo", "https://secret.example", "secret1");
    secrets.put("Bale.Silo", "secretkey", "secret2");
    secrets.put("Bale.Silo.Access", "secretkey", "secret3");
    secrets.put("secretresource", "secretkey", "secret4");
    let folder = std::env::temp_dir().join(format!("bale-listing-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("secretfolder")).unwrap();
    std::fs::write(folder.join("servers.v2.json"), b"secret").unwrap();
    std::fs::write(folder.join("secret.txt"), b"secret").unwrap();
    let stores = Stores {
        settings: Box::new(settings),
        secrets: Box::new(secrets),
        folder: Ok(folder.clone()),
    };
    let text = listing::describe(&stores);
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(
        text,
        "settings: 7\n\
        \x20 (a name of 10 characters): unknown, whole number, 4\n\
        \x20 AccessTokenExpiresAt: known, only for taking over an older list, long number, 8\n\
        \x20 Dav1dGpuFilmGrain: known, no longer read, yes or no, 1\n\
        \x20 DeviceId: known, text, 12\n\
        \x20 SdrWhiteNits: known, of another type than expected, text, 3\n\
        \x20 ServerName.<server>: known, text, 11\n\
        \x20 ServerScope.<account>.<profile>.<tab>: known, of another type than expected, another type\n\
        vault: 4\n\
        \x20 Bale.Silo: known, 2 entries\n\
        \x20 Bale.Silo.Access: known, 1 entries\n\
        \x20 Bale.Silo.Profile: known, 0 entries\n\
        \x20 (other resources): unknown, 1 entries\n\
        files: 3\n\
        \x20 (a file, 10 characters): unknown, 6 bytes\n\
        \x20 (a folder, 12 characters): unknown\n\
        \x20 servers.v2.json: known, 6 bytes\n"
    );
    assert!(!text.to_lowercase().contains("secret"));
}

#[cfg(feature = "debug-probes")]
#[test]
fn a_store_that_cannot_be_read_says_only_its_code() {
    let text = listing::describe(&broken_device());
    assert!(text.starts_with("settings: can't be read, 0x80004005\nvault: 0\n"));
}
