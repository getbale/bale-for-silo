# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Puts the pinned files of the program's package in the cache: FFmpeg, FFmpegInteropX, rav1g and its licences (../README.md).

A file that is there already is only checked, so a full cache needs no network.
"""

import argparse
import fcntl
import hashlib
import re
import shutil
import sys
import urllib.request
import zipfile
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path

import pins

TIMEOUT_SECONDS = 60
# native/bale-xbox/build.rs tells the program this version, which the library's answers are read by.
PROJECT = "src/Bale.Xbox/Bale.Xbox.csproj"


def sha256(path: Path) -> str:
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


@contextmanager
def only_one(cache: Path) -> Iterator[None]:
    """Two builds with one cache take turns: they would write the same .part file."""
    cache.mkdir(parents=True, exist_ok=True)
    with (cache / ".xbox-parts.lock").open("w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        yield


def download(asset: pins.Asset, part: Path) -> None:
    try:
        with urllib.request.urlopen(asset.url, timeout=TIMEOUT_SECONDS) as answer, part.open("wb") as file:
            shutil.copyfileobj(answer, file)
    except OSError as error:
        part.unlink(missing_ok=True)
        reason = getattr(error, "reason", error)
        raise SystemExit(
            f"Can't download {asset.name} ({reason}). It is needed once: build with a network connection, or put the file from\n"
            f"  {asset.url}\nat\n  {part.with_suffix('')}"
        ) from None


def fetch(asset: pins.Asset, cache: Path) -> Path:
    """The file in the cache, with the pinned content."""
    path = asset.path(cache)
    if path.is_file():
        if sha256(path) == asset.sha256:
            return path
        print(f"{asset.name} in the cache is not the pinned file: downloading it again", file=sys.stderr)
    path.parent.mkdir(parents=True, exist_ok=True)
    part = path.with_name(f"{path.name}.part")
    download(asset, part)
    actual = sha256(part)
    if actual != asset.sha256:
        part.unlink()
        raise SystemExit(f"{asset.name} SHA256 mismatch: expected {asset.sha256}, got {actual}")
    part.replace(path)
    print(f"Verified {asset.name}: SHA256 {actual}", file=sys.stderr)
    return path


def check_rav1g(header: Path, licenses: Path) -> None:
    """The interface that FFmpegInteropX is written against, and every licence of the release with nothing beside them."""
    declared = re.search(r"^#define RAV1G_ABI_VERSION (\d+)\s*$", header.read_text(encoding="utf-8"), re.MULTILINE)
    if not declared or int(declared[1]) != pins.RAV1G_ABI:
        raise SystemExit(f"rav1g.h does not declare RAV1G_ABI_VERSION {pins.RAV1G_ABI}")
    with zipfile.ZipFile(licenses) as archive:
        names = sorted(name for name in archive.namelist() if not name.endswith("/"))
    if names != sorted(pins.RAV1G_LICENSES):
        raise SystemExit(f"rav1g-licenses.zip must hold exactly: {', '.join(pins.RAV1G_LICENSES)}")


def check_program_version(project: str, pinned: str) -> None:
    """The program is told the version of FFmpegInteropX from the C# project, and the package gets the pinned one."""
    named = re.search(r'Include="FFmpegInteropX\.UWP\.Lib" Version="\[?([^"\]]+)', project)
    if not named or named[1] != pinned:
        raise SystemExit(
            f"{PROJECT} names FFmpegInteropX {named[1] if named else '(none)'} and scripts/ffmpeginteropx-wrapper.json "
            f"{pinned}: give both the same version"
        )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cache", type=Path, help="the folder that keeps the downloads")
    options = parser.parse_args()
    parts = pins.read_parts()
    check_program_version((pins.ROOT / PROJECT).read_text(encoding="utf-8"), parts.wrapper_version)
    with only_one(options.cache):
        for asset in parts.assets:
            fetch(asset, options.cache)
    check_rav1g(parts.rav1g_header.path(options.cache), parts.rav1g_licenses.path(options.cache))


if __name__ == "__main__":
    main()
