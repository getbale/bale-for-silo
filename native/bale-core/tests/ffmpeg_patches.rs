//! Bale's own changes to FFmpeg (scripts/ffmpeg-native-patches): what they may touch, the promises they make, and that the
//! script which builds FFmpeg applies and records them. FFmpeg itself is not in this repository.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

fn scripts() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts")
}

fn read(path: &str) -> String {
    fs::read_to_string(scripts().join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn patch(name: &str) -> String {
    read(&format!("ffmpeg-native-patches/{name}"))
}

fn assert_contains(text: &str, expected: &[&str]) {
    for expected in expected {
        assert!(text.contains(expected), "missing: {expected}");
    }
}

fn pin() -> Value {
    serde_json::from_str(&read("ffmpeg-native.json")).unwrap()
}

/// The names of all patches in the folder.
fn patches() -> BTreeSet<String> {
    let folder = fs::read_dir(scripts().join("ffmpeg-native-patches")).unwrap();
    let names = folder.map(|file| file.unwrap().file_name().into_string().unwrap());
    names.filter(|name| name.ends_with(".patch")).collect()
}

/// The files that a patch changes.
fn changed_files(patch: &str) -> Vec<&str> {
    let files = patch.lines().filter_map(|line| line.strip_prefix("+++ b/"));
    files.collect()
}

/// One of the build script's patch sets: its name, its patches and the files they may change.
struct PatchSet {
    name: String,
    patches: Vec<String>,
    allowed: Vec<String>,
}

/// A line like `'p2' = @{ Patches = @('…', '…'); Allowed = @('…') }`.
fn patch_set(line: &str) -> Option<PatchSet> {
    let (name, sets) = line.trim().split_once(" = @{ Patches = @(")?;
    let (patches, allowed) = sets.split_once("); Allowed = @(")?;
    let quoted = |list: &str| {
        let names = list.split('\'').skip(1).step_by(2);
        names.map(str::to_owned).collect()
    };
    Some(PatchSet {
        name: name.trim_matches('\'').to_owned(),
        patches: quoted(patches),
        allowed: quoted(allowed),
    })
}

fn patch_sets() -> Vec<PatchSet> {
    read("build-ffmpeg-native.ps1")
        .lines()
        .filter_map(patch_set)
        .collect()
}

/// These two and no file more: FFmpeg's behaviour, its configuration and its licence stay upstream's.
#[test]
fn each_patch_changes_only_the_file_it_is_for() {
    let expected = [
        (
            "0001-libdav1d-user-picture-buffers.patch",
            vec!["libavcodec/libdav1d.c"],
        ),
        (
            "0002-libavutil-heap-byte-count.patch",
            vec!["libavutil/mem.c", "libavutil/mem.h"],
        ),
    ];
    assert_eq!(
        patches(),
        expected
            .iter()
            .map(|(name, _)| (*name).to_owned())
            .collect()
    );
    for (name, files) in expected {
        let patch = patch(name);
        assert_eq!(changed_files(&patch), files, "{name}");
        for refused in ["new file mode", "deleted file mode", "\r"] {
            assert!(!patch.contains(refused), "{name} has {refused:?}");
        }
    }
}

/// A picture that the caller's memory can't hold comes from the pool as before.
#[test]
fn the_dav1d_patch_keeps_the_pool_and_checks_the_callers_memory() {
    assert_contains(
        &patch("0001-libdav1d-user-picture-buffers.patch"),
        &[
            "+    if (c->get_buffer2 == avcodec_default_get_buffer2 ||",
            "+    if (libdav1d_user_picture(c, p, format, w, h) >= 0)",
            "+        frame->linesize[1] != frame->linesize[2])",
            "+            plane_size[i] + DAV1D_PICTURE_ALIGNMENT > (size_t)(end - frame->data[i]))",
            "+    s.allocator.cookie = c;",
        ],
    );
}

/// Allocated, reallocated (also in vain) and freed: a way that is not counted would make the total drift.
#[test]
fn the_heap_patch_counts_every_aligned_allocation() {
    assert_contains(
        &patch("0002-libavutil-heap-byte-count.patch"),
        &[
            "+uint64_t av_bale_heap_bytes(void);",
            "     ptr = _aligned_malloc(size, ALIGN);\n+    bale_heap_add(ptr);",
            "+    bale_heap_sub(ptr);\n     ret = _aligned_realloc(ptr, size + !size, ALIGN);",
            "+    bale_heap_add(ret ? ret : ptr);",
            "+    bale_heap_sub(ptr);\n     _aligned_free(ptr);",
            "_aligned_msize(ptr, ALIGN, 0)",
        ],
    );
}

#[test]
fn the_build_scripts_patch_sets_are_the_patches_and_the_pin_names_one() {
    let sets = patch_sets();
    let mut listed = BTreeSet::new();
    for set in &sets {
        let patches: Vec<_> = set.patches.iter().map(|name| patch(name)).collect();
        let changed: Vec<_> = patches
            .iter()
            .flat_map(|patch| changed_files(patch))
            .collect();
        assert_eq!(changed, set.allowed, "{}", set.name);
        listed.extend(set.patches.iter().cloned());
    }
    assert_eq!(listed, patches());
    let pin = pin();
    let revision = pin["patch_revision"].as_str().unwrap();
    // Without a revision it is FFmpeg as released.
    assert!(revision.is_empty() || sets.iter().any(|set| set.name == revision));
}

/// What was built must be what was reviewed: a moved tag or a patch that no longer applies stops the build.
#[test]
fn the_build_script_knows_the_pinned_releases_and_records_the_patches_it_applies() {
    let script = read("build-ffmpeg-native.ps1");
    let pin = pin();
    for (list, version, commit) in [
        ("$ffmpegCommits", "ffmpeg_version", "ffmpeg_commit"),
        ("$dav1dCommits", "dav1d_version", "dav1d_commit"),
    ] {
        let (_, reviewed) = script.split_once(&format!("\n{list} = @{{\n")).unwrap();
        let (reviewed, _) = reviewed.split_once("\n}").unwrap();
        let (version, commit) = (pin[version].as_str(), pin[commit].as_str());
        let is_reviewed = reviewed.lines().any(|line| {
            let mut quoted = line.split('\'').skip(1).step_by(2);
            quoted.next() == version && quoted.next() == commit
        });
        assert!(is_reviewed, "{list} lacks the pinned release");
    }
    let applied = script.find("Invoke-Git $ffmpeg @('apply', $patch.FullName)");
    let built = script.find("-File ./Build-FFmpeg.ps1");
    assert!(applied.unwrap() < built.unwrap());
    assert_contains(
        &script,
        &[
            "throw \"Unknown FFmpeg source patch set: $PatchRevision\"",
            "throw \"The FFmpeg n$FfmpegVersion tag no longer resolves to the reviewed commit\"",
            "throw \"FFmpeg source patch has CRLF line endings: $($patch.Name)\"",
            "\"FFmpeg source patch set: $(if ($PatchRevision) { $PatchRevision } else { 'none' })\"",
            "Copy-Item $patch.FullName (Join-Path $output $patch.Name)",
        ],
    );
    let workflow = read("../.github/workflows/ffmpeg-native.yml");
    assert_contains(
        &workflow,
        &[
            "-PatchRevision $env:PATCH_REVISION -FfmpegVersion $env:FFMPEG_VERSION",
            "if: ${{ inputs.publish }}",
        ],
    );
}
