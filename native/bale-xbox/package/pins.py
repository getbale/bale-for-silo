"""The pinned releases that the program's package is made of (scripts/*.json), and where their files lie in the cache.

A pin whose parts don't fit each other stops the build, because its repository, tag and names become a download's address. A test
build of rav1g can take the place of its pin, in a debug package alone (read_rav1g_test).
"""

import json
import os
import re
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]

FFMPEG_REPOSITORY = "getbale/bale-for-silo"
# The interface that the pinned FFmpegInteropX is written against (static_assert in its BaleRav1g.h).
RAV1G_ABI = 4
# What rav1g-licenses.zip holds; the package has them under Licenses/rav1g/.
RAV1G_LICENSES = (
    "LICENSE.txt",
    "libav1/LICENSE",
    "libav1/PATENTS",
    "third_party/rav1d/COPYING",
    "third_party/rav1d/doc/PATENTS",
    "third_party/rust-crates/NOTICES.txt",
)
# What FFmpegInteropX asks of rav1g.dll. Without one of these it falls back to dav1d.
RAV1G_EXPORTS = (
    "rav1g_abi_version",
    "rav1g_version",
    "rav1g_peek_stream_info",
    "rav1g_device_create",
    "rav1g_device_create_with_settings",
    "rav1g_device_d3d12_device",
    "rav1g_settings_default",
    "rav1g_decoder_create",
    "rav1g_decoder_decode",
    "rav1g_decoder_drain",
    "rav1g_decoder_flush",
    "rav1g_decoder_configuration",
    "rav1g_decoder_output_fence",
    "rav1g_decoder_destroy",
)

# Where a test build comes from: the releases that the pin names.
RAV1G_TEST_REPOSITORY = "getbale/rav1g"

REPOSITORY = r"[A-Za-z0-9][A-Za-z0-9-]*/[A-Za-z0-9][A-Za-z0-9._-]*"
SHA256 = r"[0-9a-f]{64}"
COMMIT = r"[0-9a-f]{40}"
RAV1G_TEST_TAG = r"[0-9A-Za-z][0-9A-Za-z._+-]{0,99}"


@dataclass(frozen=True)
class Asset:
    """One file of a release on GitHub."""

    repository: str
    tag: str
    name: str
    sha256: str

    @property
    def url(self) -> str:
        return f"https://github.com/{self.repository}/releases/download/{self.tag}/{self.name}"

    def path(self, cache: Path) -> Path:
        # By tag: rav1g's files have the same names in every release.
        return cache / "xbox-parts" / self.tag / self.name


@dataclass(frozen=True)
class Parts:
    """The files that the package is made of, and what the pins say of them."""

    ffmpeg: Asset
    dav1d_version: str
    wrapper: Asset
    rav1g_dll: Asset
    rav1g_header: Asset
    rav1g_licenses: Asset
    # The release of a test build that stands in for the pinned rav1g.
    rav1g_test_tag: str | None = None

    @property
    def assets(self) -> tuple[Asset, ...]:
        return (self.ffmpeg, self.wrapper, self.rav1g_dll, self.rav1g_header, self.rav1g_licenses)


def require(pin: dict, rules: dict[str, str], message: str) -> None:
    """Each named value of the pin must match its pattern as a whole."""
    wrong = [name for name, pattern in rules.items() if not re.fullmatch(pattern, str(pin.get(name) or ""))]
    if wrong:
        raise SystemExit(f"{message}: {', '.join(wrong)}")


def read_ffmpeg(pin: dict) -> tuple[Asset, str]:
    message = "Invalid native FFmpeg package pin (scripts/ffmpeg-native.json)"
    patches = pin.get("patch_revision") or ""
    if not re.fullmatch(r"(p[1-9][0-9]*)?", patches):
        raise SystemExit(f"{message}: patch_revision")
    require(pin, {"sha256": SHA256, "dav1d_version": r"\d+\.\d+\.\d+", "ffmpeg_version": r"\d+\.\d+(\.\d+)?"}, message)
    ffmpeg, dav1d = pin["ffmpeg_version"], pin["dav1d_version"]
    # NuGet makes 9.1.0 of 9.1 in a package's version; the tag keeps it as it was built.
    packaged = f"{ffmpeg}.0" if ffmpeg.count(".") == 1 else ffmpeg
    version = f"{packaged}-bale.dav1d.{dav1d}" + (f".{patches}" if patches else "")
    tag = f"native-ffmpeg-{ffmpeg}-dav1d-{dav1d}" + (f"-{patches}" if patches else "")
    require(pin, {"version": re.escape(version), "release_tag": re.escape(tag)}, message)
    return Asset(FFMPEG_REPOSITORY, tag, f"FFmpegInteropX.UWP.FFmpeg.{version}.nupkg", pin["sha256"]), dav1d


def read_wrapper(pin: dict) -> Asset:
    message = "Invalid or inconsistent FFmpegInteropX pin (scripts/ffmpeginteropx-wrapper.json)"
    rules = {
        "release_repository": REPOSITORY,
        "version": r"2\.1\.0-bale\.(0|[1-9]\d*)",
        "source_commit": COMMIT,
        "sha256": SHA256,
        "nuget_content_hash": r"[A-Za-z0-9+/]{86}==",
    }
    require(pin, rules, message)
    version = pin["version"]
    require(pin, {"release_tag": re.escape(f"wrapper-ffmpeginteropx-{version}")}, message)
    name = f"FFmpegInteropX.UWP.Lib.{version}.nupkg"
    return Asset(pin["release_repository"], pin["release_tag"], name, pin["sha256"])


def read_rav1g(pin: dict) -> tuple[Asset, Asset, Asset]:
    """The library, its header and its licences."""
    message = "Invalid or inconsistent rav1g pin (scripts/rav1g.json)"
    if pin.get("release_tag") is None:
        raise SystemExit("scripts/rav1g.json pins no release: the package needs rav1g.dll, its AV1 decoder")
    rules = {
        "release_repository": REPOSITORY,
        "version": r"\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?",
        "source_commit": COMMIT,
        "abi_version": str(RAV1G_ABI),
        "dll_asset": r"rav1g\.dll",
        "header_asset": r"rav1g\.h",
        "licenses_asset": r"rav1g-licenses\.zip",
        "dll_sha256": SHA256,
        "header_sha256": SHA256,
        "licenses_sha256": SHA256,
    }
    require(pin, rules, message)
    require(pin, {"release_tag": re.escape(f"v{pin['version']}")}, message)
    repository, tag = pin["release_repository"], pin["release_tag"]
    dll, header, licenses = (
        Asset(repository, tag, pin[f"{part}_asset"], pin[f"{part}_sha256"]) for part in ("dll", "header", "licenses")
    )
    return dll, header, licenses


def read_rav1g_test(environ: Mapping[str, str], *, is_debug: bool) -> tuple[Asset, Asset, Asset] | None:
    """The release of rav1g that RAV1G_TEST_TAG names, checked as the pinned one is. None without the variables.

    For a debug package alone, and only with the three SHA-256 (RAV1G_TEST_DLL_SHA256, _HEADER_, _LICENSES_): a half-filled set
    never builds with the pin unnoticed. scripts/rav1g.json is not changed for a test.
    """

    def value(name: str) -> str:
        return environ.get(f"RAV1G_TEST_{name}", "").strip()

    names = ("DLL_SHA256", "HEADER_SHA256", "LICENSES_SHA256")
    tag, hashes = value("TAG"), [value(name).lower() for name in names]
    if not tag:
        if any(hashes):
            raise SystemExit("SHA-256 values of a rav1g test build were given without its release tag (RAV1G_TEST_TAG)")
        return None
    if not re.fullmatch(RAV1G_TEST_TAG, tag):
        raise SystemExit(
            'RAV1G_TEST_TAG must be a release tag name (letters, digits, ".", "_", "+" or "-"; at most 100)'
        )
    if not is_debug:
        raise SystemExit(
            f"TEST rav1g build from tag {tag} refused: test builds are for debug-server packages only; every other package "
            "takes scripts/rav1g.json"
        )
    if wrong := [name for name, each in zip(names, hashes, strict=True) if not re.fullmatch(SHA256, each)]:
        raise SystemExit(
            f"TEST rav1g build from tag {tag}: RAV1G_TEST_{wrong[0]} must be that file's SHA-256 (64 hex digits)"
        )
    dll, header, licenses = (
        Asset(RAV1G_TEST_REPOSITORY, tag, name, each)
        for name, each in zip(("rav1g.dll", "rav1g.h", "rav1g-licenses.zip"), hashes, strict=True)
    )
    return dll, header, licenses


def read_parts(root: Path = ROOT, *, is_debug: bool = False, environ: Mapping[str, str] = os.environ) -> Parts:
    """What a package is made of: the pins, and in a debug package the test build of rav1g that the environment names."""
    test = read_rav1g_test(environ, is_debug=is_debug)

    def pin(name: str) -> dict:
        return json.loads((root / "scripts" / name).read_text(encoding="utf-8"))

    return Parts(
        *read_ffmpeg(pin("ffmpeg-native.json")),
        read_wrapper(pin("ffmpeginteropx-wrapper.json")),
        *(test or read_rav1g(pin("rav1g.json"))),
        rav1g_test_tag=test[0].tag if test else None,
    )
