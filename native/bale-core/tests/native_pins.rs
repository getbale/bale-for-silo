//! The pins of the native libraries (scripts/*.json) against what the repository says of them elsewhere: the notices that ship
//! with every package, and the list by which the package's build checks rav1g.dll. That each pin fits itself is checked and
//! tested in native/bale-xbox/package/pins.py.

use std::fs;
use std::path::Path;

use serde_json::Value;

fn repository_file(path: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn pin(name: &str) -> Value {
    serde_json::from_str(&repository_file(&format!("scripts/{name}.json"))).unwrap()
}

fn text<'a>(pin: &'a Value, name: &str) -> &'a str {
    let value = pin[name].as_str();
    value.unwrap_or_else(|| panic!("the pin has no {name}"))
}

/// A section of the notices, its line breaks as spaces.
struct Notice(String);

impl Notice {
    fn new(heading: &str) -> Self {
        let notices = repository_file("THIRD_PARTY_NOTICES.md");
        let section = notices
            .split("\n## ")
            .find_map(|section| section.strip_prefix(&format!("{heading}\n")));
        let section = section.unwrap_or_else(|| panic!("no notice for {heading}"));
        Self(section.split_whitespace().collect::<Vec<_>>().join(" "))
    }

    fn says(&self, expected: &str) {
        assert!(self.0.contains(expected), "the notice lacks: {expected}");
    }

    /// Every whole commit that the notice names is one of these, so that none of an earlier pin stays behind.
    fn names_only_the_commits(&self, pinned: &[&str]) {
        for word in self.0.split(|each: char| !each.is_ascii_alphanumeric()) {
            if word.len() == 40 && word.bytes().all(|each| each.is_ascii_hexdigit()) {
                assert!(pinned.contains(&word), "not a pinned commit: {word}");
            }
        }
        for commit in pinned {
            self.says(commit);
        }
    }
}

fn release_page(repository: &str, pin: &Value) -> String {
    let tag = text(pin, "release_tag");
    format!("https://github.com/{repository}/releases/tag/{tag})")
}

#[test]
fn the_notices_describe_the_pinned_ffmpeginteropx() {
    let pin = pin("ffmpeginteropx-wrapper");
    let (version, repository) = (text(&pin, "version"), text(&pin, "release_repository"));
    let notice = Notice::new("FFmpegInteropX");
    notice.says(&format!(
        "[FFmpegInteropX.UWP.Lib](https://github.com/{repository}) **{version}**"
    ));
    notice.says(&release_page(repository, &pin));
    notice.names_only_the_commits(&[text(&pin, "source_commit")]);
    Notice::new("FFmpeg").says(&format!("interop wrapper is {version} as described above"));
}

#[test]
fn the_notices_describe_the_pinned_rav1g() {
    let pin = pin("rav1g");
    let (version, repository) = (text(&pin, "version"), text(&pin, "release_repository"));
    let notice = Notice::new("rav1g");
    notice.says(&format!(
        "[rav1g](https://github.com/{repository}) **{version}**"
    ));
    notice.says(&release_page(repository, &pin));
    notice.names_only_the_commits(&[text(&pin, "source_commit")]);
}

#[test]
fn the_notices_describe_the_pinned_ffmpeg_and_dav1d() {
    let pin = pin("ffmpeg-native");
    let (ffmpeg, dav1d) = (text(&pin, "ffmpeg_version"), text(&pin, "dav1d_version"));
    let notice = Notice::new("FFmpeg");
    notice.says(&format!(
        "**FFmpegInteropX.UWP.FFmpeg {}**, built by Bale from the FFmpeg {ffmpeg} release with dav1d {dav1d}",
        text(&pin, "version")
    ));
    notice.says(&format!("(patch set {}:", text(&pin, "patch_revision")));
    notice.says(&format!("FFmpeg is release n{ffmpeg}, commit"));
    notice.says(&release_page("getbale/bale-for-silo", &pin));
    notice.says(&format!(
        "https://github.com/{}/tree/",
        text(&pin, "upstream_repository")
    ));
    notice.names_only_the_commits(&[text(&pin, "ffmpeg_commit"), text(&pin, "upstream_commit")]);
    let notice = Notice::new("dav1d");
    notice.says(&format!(
        "**{dav1d}** (commit `{}`)",
        text(&pin, "dav1d_commit")
    ));
}

#[test]
fn the_notices_table_has_the_pinned_libass_and_its_libraries() {
    let pin = pin("libass-native");
    let sources = pin["sources"].as_object().unwrap();
    let notice = Notice::new("libass, FreeType, FriBidi and HarfBuzz");
    for (name, shown) in [
        ("libass", "libass"),
        ("freetype2", "FreeType"),
        ("fribidi", "FriBidi"),
        ("harfbuzz", "HarfBuzz"),
    ] {
        let source = &sources[name];
        let (_, row) = notice.0.split_once(&format!("| [{shown}](")).unwrap();
        let cells: Vec<_> = row.split(" | ").collect();
        assert_eq!(cells[1], text(source, "version"), "{shown}");
        assert!(cells[2].contains(text(source, "license")), "{shown}");
    }
    assert_eq!(sources.len(), 4, "a library without a row in the table");
}

/// scripts/build-libass-native.sh asks for the address and names folders and licences by the version.
#[test]
fn the_addresses_of_libass_and_its_libraries_are_those_of_their_versions() {
    let pin = pin("libass-native");
    for (name, source) in pin["sources"].as_object().unwrap() {
        let version = text(source, "version");
        let file = text(source, "url").rsplit('/').next().unwrap();
        assert!(file.ends_with(&format!("-{version}.tar.xz")), "{name}");
        assert!(text(source, "url").starts_with("https://"), "{name}");
        if let Some(folder) = source["directory"].as_str() {
            assert_eq!(format!("{folder}.tar.xz"), file, "{name}");
        }
        let hash = text(source, "sha256");
        let is_hash = hash.len() == 64 && hash.bytes().all(|each| each.is_ascii_hexdigit());
        assert!(is_hash, "{name}");
    }
}

/// The program asks rav1g.dll for what the package's build has made sure of.
#[test]
fn the_packages_check_of_rav1g_is_the_programs() {
    let pins = repository_file("native/bale-xbox/package/pins.py");
    let abi = bale_core::av1_decoder::LIBRARY_ABI_VERSION;
    assert!(pins.contains(&format!("\nRAV1G_ABI = {abi}\n")));
    let (_, list) = pins.split_once("\nRAV1G_EXPORTS = (\n").unwrap();
    let (list, _) = list.split_once("\n)").unwrap();
    let exports: Vec<_> = list.split('"').skip(1).step_by(2).collect();
    assert_eq!(exports, bale_core::av1_decoder::LIBRARY_EXPORTS);
}
