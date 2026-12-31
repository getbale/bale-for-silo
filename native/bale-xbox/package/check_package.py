# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Checks a finished package of the program: the Microsoft Store's rules, and that what it needs is in it, unchanged.

docs/store-readiness.md has the reasons for the Store's rules. A debug package must hold every debug marker: that proves with
each build that the search would see them in a release package, where none may be.
"""

import argparse
import hashlib
import re
import struct
import zipfile
from dataclasses import dataclass
from pathlib import Path
from xml.etree import ElementTree as Xml

import pins
from gpu_exports import GPU_DEBUG_EXPORTS, GPU_EXPORTS, GPU_REMOVED_EXPORTS
from identity import DEVELOPMENT_NAME, DEVELOPMENT_PUBLISHER
from pe_image import PeImage
from picture_index import NoIndex, merges_itself

# AppxManifest.xml; docs/store-readiness.md has the reasons for Partner Center.
STORE_CAPABILITIES = ("internetClient", "privateNetworkClientServer", "hevcPlayback")
DEBUG_CAPABILITY = "inputInjectionBrokered"
RUNTIME = "Microsoft.VCLibs.140.00"
WRAPPER = "FFmpegInteropX.dll"
FFMPEG = (
    "avcodec-63.dll",
    "avdevice-63.dll",
    "avfilter-12.dll",
    "avformat-63.dll",
    "avutil-61.dll",
    "swresample-7.dll",
    "swscale-10.dll",
)
LICENSES = (
    "Bale-LICENSE.txt",
    "THIRD_PARTY_NOTICES.md",
    "FFmpegInteropX.txt",
    "FFmpegInteropX/SOURCES.txt",
    "FFmpegInteropX/NOTICE.txt",
    "FFmpeg/ffmpeg.txt",
    "FFmpeg/dav1d.txt",
    "FFmpeg/SOURCES.txt",
    "libass/libass.txt",
    "libass/freetype.txt",
    "libass/fribidi.txt",
    "libass/harfbuzz.txt",
    "libass/SOURCES.txt",
)
# The manifest's pictures and the size that Windows wants of each at scale 100. The package has them at 200, a console's scale at
# 1080p; resources.pri says so, or the certification kit takes them for pictures of the wrong size.
PICTURES = {
    "StoreLogo": (50, 50),
    "Square44x44Logo": (44, 44),
    "Square71x71Logo": (71, 71),
    "Square150x150Logo": (150, 150),
    "Square310x310Logo": (310, 310),
    "Wide310x150Logo": (310, 150),
    "SplashScreen": (620, 300),
}
# Text that only debug code holds (Cargo feature debug-probes): in bale.exe refusals and answers of the debug server
# (native/bale-app/src/debug_server), the class with which it presses keys, lines of the player's hangs, options of a film that only
# its switches set and a sample page's words; in bale_gpu.dll reports of the probes, names of exports and the variable with the
# tone map's switches. native/bale-app/tests/debug_code.rs finds a whole module that lost its gate. A text with a value in it lies
# here in pieces. Of 17 characters or more: the compiler can take a shorter text apart into numbers.
DEBUG_MARKERS = {
    "bale.exe": (
        "query keys must appear at most once",
        "artwork-loads: no page loads",
        "artwork-loads: cache cleared",
        "Windows.UI.Input.Preview.Injection.InputInjector",
        "debug seek-watchdog hang",
        "debug start-budget hang",
        "stall injected for ",
        "bale_d3d12va_probe",
        "bale_debug_start_stack",
        "bale_rav1g_display_bilinear_chroma",
        "bale_rav1g_display_fixed_peak",
        "Sample page: nothing was opened",
        "Sample page: nothing was sent",
    ),
    "bale_gpu.dll": (
        "Audio passthrough probe: default render endpoint",
        "bale_gpu_debug_heap_bytes",
        "bale_frame_observer_create",
        "bale_memprobe_create",
        "BALE_TONEMAP_DEBUG",
        "ass-rs fell back to libass: ",
    ),
}
# The bindings that windows-bindgen wrote from the .winmd: a class whose factory the program can ask Windows for has a cache of
# that factory.
BINDINGS = pins.ROOT / "native/bale-core/src/ffmpeginteropx_bindings.rs"
FACTORY = re.compile(r"static SHARED: windows_core::imp::FactoryCache<\s*(\w+)\s*,")
# The console's app container has the runtime's *_app.dll (VCLibs) alone.
DESKTOP_RUNTIME = re.compile(r"(vcruntime140(_1)?|msvcp140(_\d+)?|ucrtbase)d?\.dll", re.IGNORECASE)
# A path of the machine that built the package, in a panic message or an assertion: it holds a user's name and differs from build
# to build. Not the server's /api/v2/home/<...>, the only text of the program that looks like one.
BUILD_PATH = re.compile(rb"(?<!/v\d)/(?:home|var|root|Users)/[\w.@+-]+/[\w.@+-][\x20-\x7e]{0,80}")


class Refused(Exception):
    """The package breaks a rule."""


@dataclass(frozen=True)
class Kind:
    """What the package was built as."""

    is_debug: bool
    # With Bale's own identity and without debug code: what goes to users.
    is_for_store: bool = False

    @property
    def name(self) -> str:
        return "debug-server" if self.is_debug else "production"


class Package:
    def __init__(self, path: Path):
        with zipfile.ZipFile(path) as archive:
            self.files = {name: archive.read(name) for name in archive.namelist()}
        self.manifest = Xml.fromstring(self.read("AppxManifest.xml"))

    def read(self, name: str) -> bytes:
        if name not in self.files:
            raise Refused(f"{name} missing from the MSIX")
        return self.files[name]

    def named(self, element: str, attribute: str = "Name") -> list[str]:
        """An attribute of every element of a name, wherever it is."""
        return [each.get(attribute, "") for each in self.manifest.iterfind(f".//{{*}}{element}")]

    def identity(self, attribute: str) -> str:
        return self.named("Identity", attribute)[0]


def check_capabilities(package: Package, kind: Kind) -> None:
    declared = [each.get("Name", "") for group in package.manifest.iterfind("{*}Capabilities") for each in group]
    allowed = (*STORE_CAPABILITIES, DEBUG_CAPABILITY) if kind.is_debug else STORE_CAPABILITIES
    if not kind.is_debug and DEBUG_CAPABILITY in declared:
        raise Refused(f"The production manifest declares {DEBUG_CAPABILITY} (debug server only; the Store rejects it)")
    if unexpected := [each for each in declared if each not in allowed]:
        raise Refused(f"The {kind.name} manifest declares capabilities outside the allow-list: {', '.join(unexpected)}")
    if missing := [each for each in allowed if each not in declared]:
        raise Refused(f"The {kind.name} manifest lacks the capabilities: {', '.join(missing)}")


def check_device_family(package: Package, kind: Kind) -> None:
    families = package.named("TargetDeviceFamily")
    if families != ["Windows.Xbox"]:
        raise Refused(f"The {kind.name} manifest must target Windows.Xbox alone, not: {', '.join(families)}")


def check_version(package: Package, kind: Kind) -> None:
    version = package.identity("Version")
    if kind.is_for_store and version.split(".")[3:] != ["0"]:
        raise Refused(f"Production package version {version}: the Store needs revision 0 (the last number)")


def check_no_symbol_files(package: Package, kind: Kind) -> None:
    if symbols := [name for name in package.files if name.lower().endswith(".pdb")]:
        raise Refused(f"The {kind.name} package carries symbol files: {', '.join(symbols)}")


def png_size(content: bytes) -> tuple[int, int]:
    if content[:8] != b"\x89PNG\r\n\x1a\n" or content[12:16] != b"IHDR":
        raise Refused("not a PNG")
    return struct.unpack(">II", content[16:24])


def check_pictures(package: Package) -> None:
    index = package.read("resources.pri")
    named = set(re.findall(r"[\w\\]+\.png", Xml.tostring(package.manifest, encoding="unicode")))
    if named != (known := {f"Assets\\{name}.png" for name in PICTURES}):
        raise Refused(f"The manifest's pictures are not those of PICTURES: {', '.join(sorted(named ^ known))}")
    for name, (width, height) in PICTURES.items():
        file = f"{name}.scale-200.png"
        size = png_size(package.read(f"Assets/{file}"))
        if size != (2 * width, 2 * height):
            raise Refused(f"{file} is {size[0]} x {size[1]}, not twice {width} x {height}")
        if f"Assets\\{file}\0".encode() not in index:
            raise Refused(f"resources.pri does not have {file}")
    try:
        if merges_itself(index):
            raise Refused("resources.pri has AutoMerge on, which the certification kit refuses (picture_index.py)")
    except NoIndex as error:
        raise Refused(str(error)) from error


def has_marker(content: bytes, marker: str) -> bool:
    # The name of an export ends in NUL: a debug one must not be found in a longer one that every build has. Other texts lie
    # against the next one.
    return marker.encode() + (b"\0" if marker in GPU_DEBUG_EXPORTS else b"") in content


def check_markers(package: Package, kind: Kind) -> None:
    for file, markers in DEBUG_MARKERS.items():
        content = package.read(file)
        for marker in markers:
            if has_marker(content, marker) and not kind.is_debug:
                raise Refused(f"The production {file} holds debug-server code ('{marker}')")
            if not has_marker(content, marker) and kind.is_debug:
                raise Refused(f"The debug-server {file} lacks the debug marker '{marker}': update DEBUG_MARKERS")


def check_no_build_paths(package: Package) -> None:
    for file in DEBUG_MARKERS:
        if found := BUILD_PATH.search(package.read(file)):
            path = found[0].decode("ascii")
            raise Refused(
                f"{file} holds a path of the machine that built it (build.sh and rustc.sh take them out): {path}"
            )


def classes_asked_for(bindings: str) -> set[str]:
    """The classes of FFmpegInteropX that the program asks Windows for by name."""
    return {f"FFmpegInteropX.{name}" for name in FACTORY.findall(bindings)}


def check_classes(package: Package, asked_for: set[str]) -> None:
    servers = package.manifest.findall("{*}Extensions/{*}Extension/{*}InProcessServer")
    if [server.findtext("{*}Path") for server in servers] != [WRAPPER]:
        raise Refused(f"Expected one InProcessServer, for {WRAPPER}")
    listed = [each.get("ActivatableClassId", "") for each in servers[0].iterfind("{*}ActivatableClass")]
    if repeated := {name for name in listed if listed.count(name) > 1}:
        raise Refused(f"The manifest lists a class twice: {', '.join(sorted(repeated))}")
    if not asked_for:
        raise Refused(f"No class found in {BINDINGS.name}: windows-bindgen writes them in another way now (FACTORY)")
    if missing := asked_for - set(listed):
        raise Refused(f"The program asks for classes that the manifest does not list: {', '.join(sorted(missing))}")
    # The library compares a class that Windows asks it for with the full names it holds, as UTF-16.
    library = package.read(WRAPPER)
    if unknown := [name for name in listed if f"{name}\0".encode("utf-16-le") not in library]:
        raise Refused(f"{WRAPPER} does not have the listed classes: {', '.join(unknown)}")


def check_gpu_exports(exports: set[str], kind: Kind) -> None:
    """Whoever calls an export that is missing goes without it, and a debug one is no business of a release package."""
    required, refused = {*GPU_EXPORTS}, {*GPU_REMOVED_EXPORTS}
    (required if kind.is_debug else refused).update(GPU_DEBUG_EXPORTS)
    if missing := required - exports:
        raise Refused(f"The {kind.name} bale_gpu.dll is missing exports: {', '.join(sorted(missing))}")
    if found := refused & exports:
        raise Refused(f"The {kind.name} bale_gpu.dll must not export: {', '.join(sorted(found))}")


def check_libraries(package: Package, kind: Kind) -> None:
    if RUNTIME not in package.named("PackageDependency"):
        raise Refused(f"{WRAPPER}, FFmpeg and rav1g need the app CRT: the MSIX must declare {RUNTIME}")
    names = [name for name in package.files if name.endswith((".dll", ".exe"))]
    for name in sorted({*names, "bale.exe", "bale_gpu.dll", "rav1g.dll", WRAPPER, *FFMPEG}):
        try:
            image = PeImage(package.read(name))
        except (ValueError, struct.error) as error:
            raise Refused(f"{name}: {error}") from None
        if desktop := [each for each in image.imports() if DESKTOP_RUNTIME.fullmatch(each)]:
            raise Refused(f"{name} imports the desktop CRT, which the console's app container lacks: {desktop[0]}")
        if name == "rav1g.dll" and (missing := set(pins.RAV1G_EXPORTS) - set(image.exports())):
            raise Refused(f"rav1g.dll is missing exports: {', '.join(sorted(missing))}")
        if name == "bale_gpu.dll":
            # The console may lack both. It takes ActivateAudioInterfaceAsync and the thread priorities from the library that
            # the process has already loaded: an import would keep bale_gpu.dll from loading at all.
            if refused := [each for each in image.imports() if each.lower() in ("mmdevapi.dll", "avrt.dll")]:
                raise Refused(f"bale_gpu.dll must not import {refused[0]}")
            check_gpu_exports(set(image.exports()), kind)


def check_licenses(package: Package) -> None:
    for name in (*LICENSES, *(f"rav1g/{name}" for name in pins.RAV1G_LICENSES)):
        if not package.files.get(f"Licenses/{name}"):
            raise Refused(f"Licenses/{name} missing from the MSIX")


def check_dav1d(package: Package, version: str) -> None:
    """The version that avcodec itself holds, between two NULs and with git's suffix at most."""
    if not re.search(
        rb"\x00" + re.escape(version.encode()) + rb"(-\d+-g[0-9a-f]+)?\x00", package.read("avcodec-63.dll")
    ):
        raise Refused(f"avcodec-63.dll does not embed dav1d {version}")


def check_unchanged(package: Package, parts: pins.Parts, cache: Path) -> None:
    """The libraries and the wrapper's provenance are those of the pinned files, which are checked once more."""
    rav1g = hashlib.sha256(package.read("rav1g.dll")).hexdigest()
    if rav1g != parts.rav1g_dll.sha256:
        tag = parts.rav1g_test_tag
        source = f"TEST build from tag {tag}" if tag else "pin"
        raise Refused(f"rav1g.dll SHA256 {rav1g} does not match the {source} {parts.rav1g_dll.sha256}")
    folder = "runtimes/win-x64/native"
    for asset, files in (
        (parts.ffmpeg, {name: f"{folder}/{name}" for name in FFMPEG}),
        (parts.wrapper, {WRAPPER: f"{folder}/{WRAPPER}", "Licenses/FFmpegInteropX/SOURCES.txt": "SOURCES.txt"}),
    ):
        path = asset.path(cache)
        if hashlib.sha256(path.read_bytes()).hexdigest() != asset.sha256:
            raise Refused(f"{asset.name} in the cache is not the pinned file: build again")
        with zipfile.ZipFile(path) as pinned:
            for name, source in files.items():
                if package.read(name) != pinned.read(source):
                    raise Refused(f"MSIX {name} does not match the pinned {asset.name}")


def check_store_rules(package: Package, kind: Kind) -> None:
    check_capabilities(package, kind)
    check_device_family(package, kind)
    check_version(package, kind)
    check_no_symbol_files(package, kind)
    check_pictures(package)
    check_markers(package, kind)
    check_no_build_paths(package)
    if not package.files.get("rav1g.dll"):
        raise Refused(f"rav1g.dll missing from the {kind.name} package (the AV1 decoder)")
    check_licenses(package)


def report(package: Package, kind: Kind) -> str:
    count = sum(len(markers) for markers in DEBUG_MARKERS.values())
    markers = f"all {count} debug markers (the production scan sees them)" if kind.is_debug else "no debug markers"
    checked = f"Store rules, {markers}, pictures, classes, libraries and licences"
    lines = [f"{kind.name.capitalize()} package {package.identity('Version')}: {checked}: PASS"]
    if kind.is_for_store and package.identity("Publisher") == DEVELOPMENT_PUBLISHER:
        lines.append(
            f"Identity: the development identity ({DEVELOPMENT_NAME}, {DEVELOPMENT_PUBLISHER}). A Store upload needs the "
            "reserved one: set the BALE_STORE_* variables (docs/store-readiness.md)."
        )
    return "\n".join(lines)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    built_as = parser.add_mutually_exclusive_group(required=True)
    built_as.add_argument("--debug", action="store_true", help="built with debug-probes")
    built_as.add_argument("--release", action="store_true", help="built without them")
    built_as.add_argument("--store", action="store_true", help="built without them and with Bale's own identity")
    parser.add_argument("--cache", type=Path, required=True, help="where fetch_parts.py put the pinned files")
    parser.add_argument("package", type=Path, help="the .msix")
    options = parser.parse_args()
    kind = Kind(is_debug=options.debug, is_for_store=options.store)
    parts = pins.read_parts(is_debug=options.debug)
    try:
        package = Package(options.package)
        check_store_rules(package, kind)
        check_classes(package, classes_asked_for(BINDINGS.read_text(encoding="utf-8")))
        check_libraries(package, kind)
        check_dav1d(package, parts.dav1d_version)
        check_unchanged(package, parts, options.cache)
    except Refused as refused:
        raise SystemExit(f"{options.package.name}: {refused}") from None
    print(report(package, kind))
    if parts.rav1g_test_tag:
        print(f"TEST rav1g build from tag {parts.rav1g_test_tag} packaged: rav1g.dll SHA256 matches the test build")


if __name__ == "__main__":
    main()
