# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Fills the program's package layout: the libraries, the pictures and fonts, the licences and the manifest (../README.md)."""

import argparse
import os
import re
import shutil
import zipfile
from pathlib import Path, PurePosixPath
from xml.etree import ElementTree as Xml

import pins
from identity import StoreIdentity, read_store_identity

RESCAP = "http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
NAMESPACES = {
    "": "http://schemas.microsoft.com/appx/manifest/foundation/windows10",
    "uap": "http://schemas.microsoft.com/appx/manifest/uap/windows10",
    "rescap": RESCAP,
}
MANIFEST = Path(__file__).with_name("AppxManifest.xml")
DEBUG_CAPABILITY = "inputInjectionBrokered"
# Pictures and fonts: Assets/ in the package. A licence lies there too.
ASSETS = pins.ROOT / "assets/app"
# In the packages of FFmpeg and FFmpegInteropX. Beside the libraries lie .lib and .pdb files, which stay out.
LIBRARIES = "runtimes/win-x64/native"
# Without a resource index each picture has one size. 200 is a console's at 1080p.
SCALE = ".scale-200"
SIZED = re.compile(r"\.(scale|targetsize)-")
# It goes to Licenses/ alone.
WRAPPER_LICENSE = ASSETS / "FFmpegInteropX-LICENSE.txt"


def write(path: Path, content: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(content)


def copy(source: Path, target: Path) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, target)


def unpack(archive: Path, name: str, target: Path) -> None:
    """Writes one file of an archive."""
    with zipfile.ZipFile(archive) as files:
        if name not in files.namelist():
            raise SystemExit(f"{archive.name} has no {name}")
        write(target, files.read(name))


def unpack_all(archive: Path, folder: str, suffix: str, target: Path) -> None:
    """Writes the files of one folder of an archive that end in `suffix`."""
    with zipfile.ZipFile(archive) as files:
        names = [name for name in files.namelist() if name.rpartition("/")[0] == folder and name.endswith(suffix)]
        if not names:
            raise SystemExit(f"{archive.name} has no {folder}/*{suffix}")
        for name in names:
            write(target / PurePosixPath(name).name, files.read(name))


def copy_libraries(parts: pins.Parts, options: argparse.Namespace) -> None:
    for package in (parts.ffmpeg, parts.wrapper):
        unpack_all(package.path(options.cache), LIBRARIES, ".dll", options.layout)
    copy(parts.rav1g_dll.path(options.cache), options.layout / "rav1g.dll")
    for built in (options.program, options.gpu_library):
        copy(built, options.layout / built.name)


def picture_in_layout(name: str) -> str | None:
    """The name that a picture or font has in the package. None: it is of another size and stays out."""
    if not SIZED.search(name):
        return name
    return name.replace(SCALE, "") if PurePosixPath(name).stem.endswith(SCALE) else None


def copy_assets(layout: Path) -> None:
    for path in sorted(ASSETS.rglob("*")):
        if path.is_file() and path != WRAPPER_LICENSE and (name := picture_in_layout(path.name)):
            copy(path, layout / "Assets" / path.relative_to(ASSETS).with_name(name))


def copy_licenses(parts: pins.Parts, options: argparse.Namespace) -> None:
    """Every licence of what is in the package, at the places that THIRD_PARTY_NOTICES.md names."""
    licenses = options.layout / "Licenses"
    copy(pins.ROOT / "LICENSE", licenses / "Bale-LICENSE.txt")
    copy(pins.ROOT / "THIRD_PARTY_NOTICES.md", licenses / "THIRD_PARTY_NOTICES.md")
    copy(WRAPPER_LICENSE, licenses / "FFmpegInteropX.txt")
    ffmpeg = parts.ffmpeg.path(options.cache)
    unpack_all(ffmpeg, "licenses", ".txt", licenses / "FFmpeg")
    unpack(ffmpeg, "SOURCES.txt", licenses / "FFmpeg/SOURCES.txt")
    wrapper = parts.wrapper.path(options.cache)
    unpack(wrapper, "SOURCES.txt", licenses / "FFmpegInteropX/SOURCES.txt")
    # Apache-2.0 4(d): the fork's NOTICE goes with the library.
    unpack(wrapper, "NOTICE", licenses / "FFmpegInteropX/NOTICE.txt")
    for name in pins.RAV1G_LICENSES:
        unpack(parts.rav1g_licenses.path(options.cache), name, licenses / "rav1g" / name)
    # Inside bale_gpu.dll: libass, FreeType, FriBidi and HarfBuzz.
    for path in (options.libass / "SOURCES.txt", *sorted((options.libass / "licenses").glob("*.txt"))):
        copy(path, licenses / "libass" / path.name)


def only(tree: Xml.Element, name: str) -> Xml.Element:
    found = tree.find(name, NAMESPACES)
    if found is None:
        raise SystemExit(f"No {name} in {MANIFEST.name}")
    return found


def make_manifest(
    template: str, version: str, *, is_debug: bool, as_bale: bool, reserved: StoreIdentity | None = None
) -> bytes:
    for prefix, uri in NAMESPACES.items():
        Xml.register_namespace(prefix, uri)
    package = Xml.fromstring(template)
    identity = only(package, "Identity")
    identity.set("Version", version)
    if not as_bale:
        identity.set("Name", "Bale.RustTest")
        only(package, "Properties/DisplayName").text = "Bale Rust"
        only(package, "Applications/Application/uap:VisualElements").set("DisplayName", "Bale Rust")
    if reserved:
        identity.set("Name", reserved.name)
        identity.set("Publisher", reserved.publisher)
        if reserved.publisher_display_name:
            only(package, "Properties/PublisherDisplayName").text = reserved.publisher_display_name
    if is_debug:
        Xml.SubElement(only(package, "Capabilities"), f"{{{RESCAP}}}Capability", Name=DEBUG_CAPABILITY)
    Xml.indent(package)
    return Xml.tostring(package, encoding="utf-8", xml_declaration=True)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--debug", action="store_true", help="for a build with debug-probes")
    parser.add_argument("--as-bale", action="store_true", help="with Bale's own identity and name")
    parser.add_argument("--cache", type=Path, required=True, help="where fetch_parts.py put the pinned files")
    parser.add_argument("--libass", type=Path, required=True, help="what scripts/build-libass-native.sh made")
    parser.add_argument("--program", type=Path, required=True, help="bale.exe")
    parser.add_argument("--gpu-library", type=Path, required=True, help="bale_gpu.dll")
    parser.add_argument("version")
    parser.add_argument("layout", type=Path, help="a new, empty folder")
    options = parser.parse_args()
    parts = pins.read_parts(is_debug=options.debug)
    copy_libraries(parts, options)
    copy_assets(options.layout)
    copy_licenses(parts, options)
    is_for_store = options.as_bale and not options.debug
    manifest = make_manifest(
        MANIFEST.read_text(encoding="utf-8"),
        options.version,
        is_debug=options.debug,
        as_bale=options.as_bale,
        reserved=read_store_identity(os.environ) if is_for_store else None,
    )
    write(options.layout / "AppxManifest.xml", manifest)


if __name__ == "__main__":
    main()
