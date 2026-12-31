"""Tests of the package's scripts on small made-up files, without the network (../README.md):

uv run --no-project python -m unittest discover -s native/bale-xbox/package
"""

import io
import json
import struct
import tempfile
import unittest
import zipfile
from contextlib import redirect_stderr
from hashlib import sha256
from pathlib import Path
from unittest import mock
from xml.etree import ElementTree as Xml

import check_notices
import check_package
import fetch_parts
import gpu_exports
import identity
import make_layout
import picture_index
import pins
from check_package import Kind, Package, Refused

STORE = Kind(is_debug=False, is_for_store=True)
RELEASE = Kind(is_debug=False)
DEBUG = Kind(is_debug=True)
TEMPLATE = make_layout.MANIFEST.read_text(encoding="utf-8")
FIRST_DEPENDENCY = "<Dependencies>"


def manifest(version: str = "0.1.812.0", *, is_debug: bool = False, change: tuple[str, str] | None = None) -> bytes:
    """The real one, with one text of the template changed."""
    template = TEMPLATE
    if change:
        old, new = change
        if old not in template:
            raise ValueError(f"The template has no {old}")
        template = template.replace(old, new)
    return make_layout.make_manifest(template, version, is_debug=is_debug, as_bale=True)


def binary(*texts: str) -> bytes:
    return b"MZ\0\0\xff" + b"".join(text.encode() + b"\0" for text in texts)


def picture(width: int, height: int) -> bytes:
    """As much of a PNG as says its size."""
    return b"\x89PNG\r\n\x1a\n" + struct.pack(">I4sII", 13, b"IHDR", width, height)


def index(*files: str, flags: int = 0) -> bytes:
    """The least that a resources.pri is: a section before the one with the flags, and the files' names."""
    names = b"".join(f"Assets\\{file}\0".encode() for file in files)
    sections = [
        (b"[mrm_decn_info]\0", b"\1\0" * 4),
        (b"[mrm_pridescex]\0", struct.pack("<HH4x", flags, 0xFFFF)),
        (b"[mrm_dataitem] \0", names),
    ]
    entries, data = b"", b""
    for name, content in sections:
        content = name + bytes(16) + content
        entries += struct.pack("<16sHHIII", name, 0, 0, 0, len(data), len(content))
        data += content
    start = 32 + len(entries)
    head = struct.pack("<8sHHIIIHHI", b"mrm_pri2", 0, 1, start + len(data), 32, start, len(sections), 0xFFFF, 0)
    return head + entries + data


def library(imports: list[str], exports: list[str]) -> bytes:
    """The least that a 64-bit library is: headers and one section with both tables, its addresses those of the file."""
    data, start = bytearray(), 0x200

    def put(content: bytes) -> int:
        data.extend(content)
        return start + len(data) - len(content)

    names = [put(name.encode() + b"\0") for name in exports]
    pointers = put(struct.pack(f"<{len(names)}I", *names))
    export_table = put(struct.pack("<24xIIII", len(names), 0, pointers, 0))
    libraries = [put(name.encode() + b"\0") for name in imports]
    import_table = put(b"".join(struct.pack("<12xII", name, 0) for name in libraries) + bytes(20))
    optional = struct.pack("<H110xIIII", 0x20B, export_table if exports else 0, 0, import_table, 0).ljust(240, b"\0")
    section = struct.pack("<8sIIII16x", b".rdata", len(data), start, len(data), start)
    image = b"MZ".ljust(0x3C, b"\0") + struct.pack("<I", 0x40) + b"PE\0\0"
    image += struct.pack("<HH12xHH", 0x8664, 1, len(optional), 0) + optional + section
    return image.ljust(start, b"\0") + bytes(data)


class PackageTest(unittest.TestCase):
    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)

    def package(self, changes: dict[str, bytes | None] | None = None, *, is_debug: bool = False) -> Package:
        """A package that passes, with some files changed or, with None, left out."""
        markers = check_package.DEBUG_MARKERS if is_debug else {}
        files = {
            "AppxManifest.xml": manifest(is_debug=is_debug),
            "bale.exe": binary("/api/v2/playback/start", *markers.get("bale.exe", ())),
            "bale_gpu.dll": binary("bale_memprobe_create_target", *markers.get("bale_gpu.dll", ())),
            "rav1g.dll": b"the library",
            "resources.pri": index(*(f"{name}.scale-200.png" for name in check_package.PICTURES)),
        }
        files |= {
            f"Assets/{name}.scale-200.png": picture(2 * width, 2 * height)
            for name, (width, height) in check_package.PICTURES.items()
        }
        files |= {f"Licenses/{name}": b"text" for name in check_package.LICENSES}
        files |= {f"Licenses/rav1g/{name}": b"text" for name in pins.RAV1G_LICENSES}
        files |= changes or {}
        path = self.folder / "package.msix"
        with zipfile.ZipFile(path, "w") as archive:
            for name, content in files.items():
                if content is not None:
                    archive.writestr(name, content)
        return Package(path)

    def assert_refused(self, message: str, package: Package, kind: Kind = STORE) -> None:
        with self.assertRaises(Refused) as refused:
            check_package.check_store_rules(package, kind)
        self.assertIn(message, str(refused.exception))


class StoreRules(PackageTest):
    def test_good_packages_pass(self) -> None:
        for kind in (STORE, RELEASE, DEBUG):
            with self.subTest(kind=kind):
                package = self.package(is_debug=kind.is_debug)
                check_package.check_store_rules(package, kind)
                self.assertIn("PASS", check_package.report(package, kind))

    def test_only_the_development_identity_gets_a_note(self) -> None:
        note = "A Store upload needs the reserved one"
        self.assertIn(note, check_package.report(self.package(), STORE).replace("\n", " "))
        self.assertNotIn(note, check_package.report(self.package(), RELEASE))
        reserved = manifest(change=('Publisher="CN=Bale Development"', 'Publisher="CN=0"'))
        self.assertNotIn(note, check_package.report(self.package({"AppxManifest.xml": reserved}), STORE))

    def test_capabilities(self) -> None:
        last = '<rescap:Capability Name="hevcPlayback" />'
        for new, message in (
            (f'{last}<rescap:Capability Name="inputInjectionBrokered" />', "declares inputInjectionBrokered"),
            (f'{last}<rescap:Capability Name="broadFileSystemAccess" />', "allow-list: broadFileSystemAccess"),
            ("", "lacks the capabilities: hevcPlayback"),
        ):
            with self.subTest(message=message):
                self.assert_refused(message, self.package({"AppxManifest.xml": manifest(change=(last, new))}))
        without = self.package({"AppxManifest.xml": manifest()}, is_debug=True)
        self.assert_refused("lacks the capabilities: inputInjectionBrokered", without, DEBUG)

    def test_pictures(self) -> None:
        logo = "Assets/StoreLogo.scale-200.png"
        files = [f"{name}.scale-200.png" for name in check_package.PICTURES]
        merging = index(*files, flags=1)
        for changes, message in (
            ({logo: picture(50, 50)}, "StoreLogo.scale-200.png is 50 x 50, not twice 50 x 50"),
            ({logo: None, "Assets/StoreLogo.png": picture(100, 100)}, f"{logo} missing from the MSIX"),
            ({logo: b"GIF89a"}, "not a PNG"),
            ({"resources.pri": None}, "resources.pri missing from the MSIX"),
            ({"resources.pri": index(*files[1:])}, f"resources.pri does not have {files[0]}"),
            ({"resources.pri": merging}, "AutoMerge"),
            (
                {"resources.pri": binary(*(f"Assets\\{file}" for file in files))},
                "resources.pri is not an index",
            ),
            (
                {"AppxManifest.xml": manifest(change=("StoreLogo.png", "Logo.png"))},
                r"PICTURES: Assets\Logo.png, Assets\StoreLogo.png",
            ),
        ):
            with self.subTest(message=message):
                self.assert_refused(message, self.package(changes))

    def test_the_index_loses_only_its_wish_to_merge(self) -> None:
        self.assertEqual(picture_index.without_merging(index("a.png", flags=5)), index("a.png", flags=4))
        self.assertEqual(picture_index.without_merging(index("a.png")), index("a.png"))
        self.assertTrue(picture_index.merges_itself(index("a.png", flags=1)))
        for broken in (b"mrm_pri2", index("a.png")[:90]):
            with self.assertRaises(picture_index.NoIndex):
                picture_index.flags_at(broken)

    def test_xbox_alone(self) -> None:
        message = "must target Windows.Xbox alone"
        desktop = '<TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.0.0" MaxVersionTested="10.0.0.0" />'
        second = manifest(change=(FIRST_DEPENDENCY, FIRST_DEPENDENCY + desktop))
        self.assert_refused(message, self.package({"AppxManifest.xml": second}))
        for is_debug, kind in ((False, STORE), (True, DEBUG)):
            universal = manifest(is_debug=is_debug, change=('"Windows.Xbox"', '"Windows.Universal"'))
            self.assert_refused(message, self.package({"AppxManifest.xml": universal}, is_debug=is_debug), kind)

    def test_revision_0_for_the_store_alone(self) -> None:
        package = self.package({"AppxManifest.xml": manifest("0.1.812.1")})
        self.assert_refused("needs revision 0", package)
        check_package.check_store_rules(package, RELEASE)

    def test_no_symbol_files(self) -> None:
        for is_debug, kind in ((False, STORE), (True, DEBUG)):
            package = self.package({"bale.pdb": b"x"}, is_debug=is_debug)
            self.assert_refused("carries symbol files: bale.pdb", package, kind)

    def test_each_debug_marker_both_ways(self) -> None:
        for file, markers in check_package.DEBUG_MARKERS.items():
            for marker in markers:
                with self.subTest(marker=marker):
                    self.assert_refused(
                        f"holds debug-server code ('{marker}')", self.package({file: binary(marker)}), RELEASE
                    )
                    others = binary(*(each for each in markers if each != marker))
                    without = self.package({file: others}, is_debug=True)
                    self.assert_refused(f"lacks the debug marker '{marker}'", without, DEBUG)

    def test_a_longer_export_is_no_marker(self) -> None:
        # bale_memprobe_create_target is in the good package too, which passes.
        markers = [each for each in check_package.DEBUG_MARKERS["bale_gpu.dll"] if each != "bale_memprobe_create"]
        longer = self.package({"bale_gpu.dll": binary(*markers, "bale_memprobe_create_target")}, is_debug=True)
        self.assert_refused("lacks the debug marker 'bale_memprobe_create'", longer, DEBUG)

    def test_no_path_of_the_build_machine(self) -> None:
        for path in (
            "/home/someone/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/h2-0.4.21/src/lib.rs",
            "/var/home/someone/bale/native/bale-ui/src/grid.rs",
            "/root/bale/native/bale-gpu/src/lib.rs",
            "/Users/someone/ring/crypto/mem.c",
        ):
            for file in ("bale.exe", "bale_gpu.dll"):
                for is_debug, kind in ((False, STORE), (True, DEBUG)):
                    with self.subTest(path=path, file=file, kind=kind):
                        # rustc puts one text right after another.
                        content = binary("called `Option::unwrap()`" + path, *check_package.DEBUG_MARKERS[file])
                        if not is_debug:
                            content = binary("called `Option::unwrap()`" + path)
                        package = self.package({file: content}, is_debug=is_debug)
                        self.assert_refused(f"{file} holds a path of the machine that built it", package, kind)

    def test_texts_that_only_look_like_one(self) -> None:
        for text in (
            "/api/v2/home/dismissals/recommendations/discover",
            "/api/v2/users/me/settings",
            "native/bale-ui/src/grid.rs/cargo/registry/src/index.crates.io-1949cf8c6b5b557f/h2-0.4.21/src/lib.rs",
            "/rustc/0ef1bc386059596dada8fb65b50425aab2ea637a/library/core/src/str/pattern.rs",
            "/home/",
        ):
            with self.subTest(text=text):
                check_package.check_store_rules(self.package({"bale.exe": binary(text)}), STORE)

    def test_missing_files(self) -> None:
        for name in (
            "rav1g.dll",
            "bale.exe",
            "bale_gpu.dll",
            "Licenses/rav1g/LICENSE.txt",
            "Licenses/libass/libass.txt",
        ):
            with self.subTest(name=name):
                self.assert_refused(f"{name} missing", self.package({name: None}))


class Contents(PackageTest):
    def assert_fails(self, message: str, check, *arguments) -> None:
        with self.assertRaises(Refused) as refused:
            check(*arguments)
        self.assertIn(message, str(refused.exception))

    def test_classes(self) -> None:
        listed = [
            each.get("ActivatableClassId") for each in Xml.fromstring(TEMPLATE).iterfind(".//{*}ActivatableClass")
        ]
        names = "".join(f"{name}\0" for name in listed).encode("utf-16-le")
        package = self.package({"FFmpegInteropX.dll": names})
        asked_for = {"FFmpegInteropX.FFmpegMediaSource"}
        check_package.check_classes(package, asked_for)
        unlisted = asked_for | {"FFmpegInteropX.New"}
        self.assert_fails("does not list: FFmpegInteropX.New", check_package.check_classes, package, unlisted)
        self.assert_fails("No class found", check_package.check_classes, package, set())
        # A longer name is another class.
        renamed = names.replace("VideoFrame\0".encode("utf-16-le"), "VideoFrames\0".encode("utf-16-le"))
        other = self.package({"FFmpegInteropX.dll": renamed})
        self.assert_fails("listed classes: FFmpegInteropX.VideoFrame", check_package.check_classes, other, asked_for)

    def test_classes_of_the_real_bindings(self) -> None:
        asked_for = check_package.classes_asked_for(check_package.BINDINGS.read_text(encoding="utf-8"))
        self.assertIn("FFmpegInteropX.FFmpegMediaSource", asked_for)
        self.assertIn("FFmpegInteropX.MediaSourceConfig", asked_for)
        # It has no factory: the program gets it from a MediaSourceConfig.
        self.assertNotIn("FFmpegInteropX.VideoConfig", asked_for)

    def libraries(self) -> dict[str, bytes]:
        """Those of a good release package."""
        plain = library(["VCRUNTIME140_APP.dll", "api-ms-win-crt-heap-l1-1-0.dll"], [])
        files = dict.fromkeys(("bale.exe", "FFmpegInteropX.dll", *check_package.FFMPEG), plain)
        files["bale_gpu.dll"] = library([], gpu_exports.GPU_EXPORTS)
        files["rav1g.dll"] = library(["d3d12.dll"], list(pins.RAV1G_EXPORTS))
        return files

    def test_libraries(self) -> None:
        def assert_refused(message: str, changes: dict[str, bytes]) -> None:
            package = self.package(self.libraries() | changes)
            self.assert_fails(message, check_package.check_libraries, package, RELEASE)

        check_package.check_libraries(self.package(self.libraries()), RELEASE)
        desktop = library(["VCRUNTIME140.dll"], [])
        assert_refused("avutil-61.dll imports the desktop", {"avutil-61.dll": desktop})
        short = library([], list(pins.RAV1G_EXPORTS[1:]))
        assert_refused("exports: rav1g_abi_version", {"rav1g.dll": short})
        assert_refused("bale_gpu.dll:", {"bale_gpu.dll": b"MZ"})
        for name in ("MMDevAPI.dll", "AVRT.dll"):
            assert_refused(f"must not import {name}", {"bale_gpu.dll": library([name], list(gpu_exports.GPU_EXPORTS))})
        no_runtime = manifest(change=('"Microsoft.VCLibs.140.00"', '"Other"'))
        assert_refused("must declare Microsoft.VCLibs", {"AppxManifest.xml": no_runtime})

    def test_exports_of_bale_gpu(self) -> None:
        every, debug = gpu_exports.GPU_EXPORTS, gpu_exports.GPU_DEBUG_EXPORTS
        removed = gpu_exports.GPU_REMOVED_EXPORTS[0]

        def check(exports: list[str], kind: Kind) -> None:
            files = self.libraries() | {"bale_gpu.dll": library([], exports)}
            check_package.check_libraries(self.package(files), kind)

        check([*every, *debug], DEBUG)
        for exports, kind, message in (
            (every[1:], RELEASE, f"production bale_gpu.dll is missing exports: {every[0]}"),
            ([*every, debug[0]], RELEASE, f"production bale_gpu.dll must not export: {debug[0]}"),
            ([*every, removed], STORE, f"production bale_gpu.dll must not export: {removed}"),
            ([*every, *debug[1:]], DEBUG, f"debug-server bale_gpu.dll is missing exports: {debug[0]}"),
            ([*every, *debug, removed], DEBUG, f"debug-server bale_gpu.dll must not export: {removed}"),
        ):
            with self.subTest(message=message):
                self.assert_fails(message, check, exports, kind)

    def test_dav1d(self) -> None:
        for content, is_right in ((b"\x001.5.5\0", True), (b"\x001.5.5-3-gabc\0", True), (b"\x001.5.50\0", False)):
            package = self.package({"avcodec-63.dll": content})
            if is_right:
                check_package.check_dav1d(package, "1.5.5")
            else:
                self.assert_fails("does not embed dav1d", check_package.check_dav1d, package, "1.5.5")


class Manifest(unittest.TestCase):
    def test_what_changes(self) -> None:
        def values(*, is_debug: bool, as_bale: bool) -> tuple[str, str, str, bool]:
            made = Xml.fromstring(make_layout.make_manifest(TEMPLATE, "1.2.3.4", is_debug=is_debug, as_bale=as_bale))
            identity = made.find("{*}Identity")
            shown = made.find(".//{*}VisualElements").get("DisplayName")
            self.assertEqual(made.findtext("{*}Properties/{*}DisplayName"), shown)
            capabilities = [each.get("Name") for each in made.find("{*}Capabilities")]
            return identity.get("Name"), identity.get("Version"), shown, "inputInjectionBrokered" in capabilities

        self.assertEqual(values(is_debug=False, as_bale=True), ("Bale.ClientForSilo", "1.2.3.4", "Bale", False))
        self.assertEqual(values(is_debug=True, as_bale=False), ("Bale.RustTest", "1.2.3.4", "Bale Rust", True))

    def test_the_versions_of_windows(self) -> None:
        family = Xml.fromstring(TEMPLATE).find(".//{*}TargetDeviceFamily")
        oldest, tested = (tuple(map(int, family.get(name).split("."))) for name in ("MinVersion", "MaxVersionTested"))
        # What a package for Windows.Xbox alone needs (schema of TargetDeviceFamily).
        self.assertGreaterEqual(oldest, (10, 0, 14393, 0))
        self.assertGreaterEqual(tested, oldest)

    def test_the_reserved_identity(self) -> None:
        reserved = identity.StoreIdentity("1234Example.Bale", "CN=0-1", "An example")
        made = make_layout.make_manifest(TEMPLATE, "1.2.3.0", is_debug=False, as_bale=True, reserved=reserved)
        package = Xml.fromstring(made)
        self.assertEqual(
            dict(package.find("{*}Identity").items()),
            dict(Xml.fromstring(TEMPLATE).find("{*}Identity").items())
            | {"Name": "1234Example.Bale", "Publisher": "CN=0-1", "Version": "1.2.3.0"},
        )
        self.assertEqual(package.findtext("{*}Properties/{*}PublisherDisplayName"), "An example")
        # What users see stays.
        self.assertEqual(package.findtext("{*}Properties/{*}DisplayName"), "Bale")

    def test_the_manifests_pictures_are_there_in_their_size(self) -> None:
        for name, (width, height) in check_package.PICTURES.items():
            self.assertIn(rf"Assets\{name}.png", TEMPLATE)
            made = (make_layout.ASSETS / f"{name}.scale-200.png").read_bytes()
            self.assertEqual(check_package.png_size(made), (2 * width, 2 * height), name)

    def test_the_wrappers_licence_is_no_asset(self) -> None:
        self.assertTrue(make_layout.WRAPPER_LICENSE.is_file())
        with tempfile.TemporaryDirectory() as folder:
            make_layout.copy_assets(Path(folder))
            names = {path.name for path in Path(folder).rglob("*") if path.is_file()}
        self.assertNotIn(make_layout.WRAPPER_LICENSE.name, names)
        # The fonts keep theirs beside them.
        self.assertIn("StartupWordmark.png", names)
        self.assertTrue([name for name in names if name.endswith(".txt")])


class Notices(unittest.TestCase):
    def test_every_crate_is_named(self) -> None:
        notices = "`serde` and\n`serde_json`, [claxon](https://example.org/lewton) and `h3-quinn`"
        tree = "bale-xbox v0.1.0 (/x/bale-xbox)\nserde v1.0.1\nserde_json v1.0.2 (*)\nclaxon v0.4.3 (/x/claxon)\n"
        self.assertEqual(check_notices.unnamed(tree, notices), [])
        more = "h3 v0.0.9\nh3 v0.0.9 (*)\nlewton v0.10.2\n"
        self.assertEqual(check_notices.unnamed(tree + more, notices), ["h3 v0.0.9", "lewton v0.10.2"])

    def refusal(self, always: str, in_debug: str) -> str:
        """What the check says when bale-gpu links these crates."""

        def linked(crate: str, features: str) -> str:
            return "" if crate != "bale-gpu" else always + (in_debug if features else "")

        with mock.patch.object(check_notices, "linked_crates", linked):
            try:
                check_notices.main()
            except SystemExit as refused:
                return str(refused)
        return ""

    def test_ass_rs_is_in_debug_packages_alone(self) -> None:
        core, renderer = (
            "ass-core v0.2.0 (https://example.org/x#1)\n",
            "ass-renderer v0.2.0 (https://example.org/x#1)\n",
        )
        other = "windows v0.62.0\n"
        self.assertEqual(self.refusal(other, core + renderer), "")
        self.assertIn("holds ass-core without debug-probes", self.refusal(other + core, renderer))
        self.assertIn("holds ass-core, ass-renderer without", self.refusal(core + renderer + other, ""))
        self.assertIn("update DEBUG_CRATES", self.refusal(other, core))


class Identity(unittest.TestCase):
    NAME, PUBLISHER, SHOWN = identity.NAME[0], identity.PUBLISHER[0], identity.PUBLISHER_DISPLAY_NAME[0]

    def test_the_template_has_the_development_one(self) -> None:
        element = Xml.fromstring(TEMPLATE).find("{*}Identity")
        self.assertEqual(
            (element.get("Name"), element.get("Publisher")),
            (identity.DEVELOPMENT_NAME, identity.DEVELOPMENT_PUBLISHER),
        )

    def test_read(self) -> None:
        reserved = {self.NAME: "1234Example.Bale", self.PUBLISHER: "CN=0A1B-2C"}
        empty = dict.fromkeys((self.NAME, self.PUBLISHER, self.SHOWN), "")
        for environ, expected in (
            ({}, None),
            (empty, None),
            (reserved, identity.StoreIdentity("1234Example.Bale", "CN=0A1B-2C", None)),
            (reserved | {self.SHOWN: "Ex & Co"}, identity.StoreIdentity("1234Example.Bale", "CN=0A1B-2C", "Ex & Co")),
        ):
            with self.subTest(environ=environ):
                self.assertEqual(identity.read_store_identity(environ), expected)
        for change, message in (
            ({self.NAME: ""}, "together, or neither"),
            ({self.PUBLISHER: " "}, "together, or neither"),
            ({self.NAME: "", self.PUBLISHER: "", self.SHOWN: "x"}, "together, or neither"),
            ({self.NAME: "a b"}, f"{self.NAME} is not"),
            ({self.PUBLISHER: "0A1B"}, f"{self.PUBLISHER} is not"),
            ({self.PUBLISHER: "CN=x/O=y"}, f"{self.PUBLISHER} is not"),
        ):
            with self.subTest(change=change), self.assertRaisesRegex(SystemExit, message):
                identity.read_store_identity(reserved | change)


class Pins(unittest.TestCase):
    def pin(self, name: str) -> dict:
        return json.loads((pins.ROOT / "scripts" / name).read_text(encoding="utf-8"))

    def test_the_repository_has_valid_pins(self) -> None:
        parts = pins.read_parts()
        self.assertEqual(len({asset.path(Path("cache")) for asset in parts.assets}), 5)

    def test_a_pin_that_does_not_fit_itself(self) -> None:
        for file, read, change, message in (
            ("ffmpeg-native.json", pins.read_ffmpeg, {"dav1d_version": "1.5.6"}, "version, release_tag"),
            ("ffmpeg-native.json", pins.read_ffmpeg, {"patch_revision": "p0"}, "patch_revision"),
            ("ffmpeg-native.json", pins.read_ffmpeg, {"sha256": "A" * 64}, "sha256"),
            ("ffmpeginteropx-wrapper.json", pins.read_wrapper, {"version": "2.1.0-bale.1"}, "release_tag"),
            ("ffmpeginteropx-wrapper.json", pins.read_wrapper, {"release_repository": "a/../b"}, "release_repository"),
            ("rav1g.json", pins.read_rav1g, {"abi_version": 3}, "abi_version"),
            ("rav1g.json", pins.read_rav1g, {"dll_asset": "../rav1g.dll"}, "dll_asset"),
            ("rav1g.json", pins.read_rav1g, {"release_tag": None}, "pins no release"),
        ):
            with self.subTest(file=file, change=change), self.assertRaisesRegex(SystemExit, message):
                read(self.pin(file) | change)


class Rav1gTestBuild(PackageTest):
    TAG = "v0.9.0-test.1"

    def setUp(self) -> None:
        super().setUp()
        self.dll = b"the test build"
        self.environ = {
            "RAV1G_TEST_TAG": f" {self.TAG} ",
            # Either case, as the tools print it.
            "RAV1G_TEST_DLL_SHA256": sha256(self.dll).hexdigest().upper(),
            "RAV1G_TEST_HEADER_SHA256": "1" * 64,
            "RAV1G_TEST_LICENSES_SHA256": "2" * 64,
        }

    def root(self, rav1g: dict) -> Path:
        """A repository with the real pins and this one of rav1g."""
        scripts = self.folder / "scripts"
        scripts.mkdir(exist_ok=True)
        for name in ("ffmpeg-native.json", "ffmpeginteropx-wrapper.json"):
            (scripts / name).write_bytes((pins.ROOT / "scripts" / name).read_bytes())
        (scripts / "rav1g.json").write_text(json.dumps(rav1g), encoding="utf-8")
        return self.folder

    def test_in_place_of_the_pin(self) -> None:
        pinned = json.loads((pins.ROOT / "scripts/rav1g.json").read_text(encoding="utf-8"))
        self.assertEqual(pinned["release_repository"], pins.RAV1G_TEST_REPOSITORY)
        # Over a complete pin and an empty one alike.
        for pin in (pinned, {"release_tag": None}):
            parts = pins.read_parts(self.root(pin), is_debug=True, environ=self.environ)
            self.assertEqual(parts.rav1g_test_tag, self.TAG)
            self.assertEqual(
                [asset.url for asset in (parts.rav1g_dll, parts.rav1g_header, parts.rav1g_licenses)],
                [
                    f"https://github.com/getbale/rav1g/releases/download/{self.TAG}/{name}"
                    for name in ("rav1g.dll", "rav1g.h", "rav1g-licenses.zip")
                ],
            )
            self.assertEqual(parts.rav1g_dll.sha256, sha256(self.dll).hexdigest())

    def test_nothing_set(self) -> None:
        pinned = pins.read_parts(environ={})
        self.assertIsNone(pinned.rav1g_test_tag)
        # CI passes empty variables when the inputs are not filled in.
        empty = dict.fromkeys(self.environ, "")
        for is_debug in (False, True):
            self.assertEqual(pins.read_parts(is_debug=is_debug, environ=empty), pinned)

    def test_refused(self) -> None:
        def assert_refused(message: str, change: dict[str, str], *, is_debug: bool = True) -> None:
            with self.subTest(change=change), self.assertRaisesRegex(SystemExit, message):
                pins.read_parts(is_debug=is_debug, environ=self.environ | change)

        assert_refused("for debug-server packages only", {}, is_debug=False)
        assert_refused("without its release tag", {"RAV1G_TEST_TAG": ""})
        for name in ("DLL", "HEADER", "LICENSES"):
            for value in ("", "g" * 64, "1" * 63):
                assert_refused(f"RAV1G_TEST_{name}_SHA256 must be", {f"RAV1G_TEST_{name}_SHA256": value})
        for tag in ("../v1", "v1/x", "v1 x", "-v1", "v1\nx", "v" * 101):
            assert_refused("must be a release tag name", {"RAV1G_TEST_TAG": tag})

    def test_the_package_must_hold_it(self) -> None:
        test = pins.read_parts(is_debug=True, environ=self.environ)
        pinned = pins.read_parts(environ={})
        for parts, dll, message in (
            (test, b"another", f"does not match the TEST build from tag {self.TAG}"),
            (pinned, self.dll, "does not match the pin"),
        ):
            with self.subTest(message=message), self.assertRaisesRegex(Refused, message):
                check_package.check_unchanged(self.package({"rav1g.dll": dll}), parts, self.folder)


class Downloads(PackageTest):
    CONTENT = b"the pinned file"

    def setUp(self) -> None:
        super().setUp()
        self.asset = pins.Asset("a/b", "v1", "x.zip", sha256(self.CONTENT).hexdigest())
        self.path = self.asset.path(self.folder)

    def fetch(self, answer: bytes | OSError) -> mock.Mock:
        """Fetches with a network that gives this answer; how often it was asked."""
        opened = mock.Mock(side_effect=answer if isinstance(answer, OSError) else lambda *_, **__: io.BytesIO(answer))
        with mock.patch("urllib.request.urlopen", opened), redirect_stderr(io.StringIO()):
            fetch_parts.fetch(self.asset, self.folder)
        return opened

    def test_once(self) -> None:
        self.assertEqual(self.fetch(self.CONTENT).call_count, 1)
        self.assertEqual(self.path.read_bytes(), self.CONTENT)
        self.assertEqual(self.fetch(OSError("no network")).call_count, 0)

    def test_a_changed_file_in_the_cache_is_replaced(self) -> None:
        self.path.parent.mkdir(parents=True)
        self.path.write_bytes(b"changed")
        self.assertEqual(self.fetch(self.CONTENT).call_count, 1)
        self.assertEqual(self.path.read_bytes(), self.CONTENT)

    def test_another_file_and_no_network_leave_nothing(self) -> None:
        for answer, message in ((b"another", "SHA256 mismatch"), (OSError("no route"), "no route.*network connection")):
            with self.subTest(message=message), self.assertRaisesRegex(SystemExit, message):
                self.fetch(answer)
            self.assertEqual(list(self.path.parent.iterdir()), [])

    def test_rav1g(self) -> None:
        header, licenses = self.folder / "rav1g.h", self.folder / "licenses.zip"

        def check(abi: int, names: tuple[str, ...]) -> None:
            header.write_text(f"#define RAV1G_ABI_VERSION {abi}\n", encoding="utf-8")
            with zipfile.ZipFile(licenses, "w") as archive:
                for name in names:
                    archive.writestr(name, "text")
            fetch_parts.check_rav1g(header, licenses)

        check(pins.RAV1G_ABI, pins.RAV1G_LICENSES)
        with self.assertRaisesRegex(SystemExit, "does not declare"):
            check(pins.RAV1G_ABI * 10, pins.RAV1G_LICENSES)
        for names in (pins.RAV1G_LICENSES[1:], (*pins.RAV1G_LICENSES, "../else")):
            with self.assertRaisesRegex(SystemExit, "must hold exactly"):
                check(pins.RAV1G_ABI, names)


if __name__ == "__main__":
    unittest.main()
