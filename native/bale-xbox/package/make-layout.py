# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Fills the program's package layout: what a finished Bale package has besides .NET and XAML, and a manifest (../README.md)."""

import argparse
import re
import zipfile
from pathlib import Path, PurePosixPath
from xml.etree import ElementTree as Xml

RESCAP = "http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
NAMESPACES = {
    "": "http://schemas.microsoft.com/appx/manifest/foundation/windows10",
    "uap": "http://schemas.microsoft.com/appx/manifest/uap/windows10",
    "rescap": RESCAP,
}
# The C++ runtime that FFmpegInteropX needs. Bale's package names XAML's library besides.
RUNTIME = "Microsoft.VCLibs.140.00"
# The program holds the Rust library itself; the others are XAML's own.
NOT_NEEDED = {"bale_native.dll", "Microsoft.Web.WebView2.Core.dll", "WebView2Loader.dll"}
# The pictures of the debug server's sample page.
SAMPLES = "Assets/RustHome/"
# Without a resource index each picture has one size. 200 is a console's at 1080p.
SCALE = ".scale-200"
SIZED = re.compile(r"\.(scale|targetsize)-")


def file_in_layout(name: str) -> str | None:
    """Where a file of Bale's package goes. None: it stays out."""
    path = PurePosixPath(name)
    if len(path.parts) == 1:
        return name if path.suffix == ".dll" and name not in NOT_NEEDED else None
    if path.parts[0] not in ("Assets", "Licenses") or name.startswith(SAMPLES):
        return None
    if not SIZED.search(path.name):
        return name
    return name.replace(SCALE, "") if path.stem.endswith(SCALE) else None


def only(tree: Xml.Element, name: str) -> Xml.Element:
    found = tree.find(name, NAMESPACES)
    if found is None:
        raise SystemExit(f"No {name} in a manifest")
    return found


def make_manifest(ours: Xml.Element, theirs: Xml.Element, options: argparse.Namespace) -> None:
    """Turns the C# app's manifest into the program's. `theirs`: that of the finished package."""
    identity = only(ours, "Identity")
    identity.set("Version", options.version)
    identity.set("ProcessorArchitecture", "x64")
    application = only(ours, "Applications/Application")
    application.set("Executable", "bale.exe")
    application.set("EntryPoint", "Bale.App")
    only(ours, "Resources/Resource").set("Language", "en-US")
    if not options.as_bale:
        identity.set("Name", "Bale.RustTest")
        only(ours, "Properties/DisplayName").text = "Bale Rust"
        only(application, "uap:VisualElements").set("DisplayName", "Bale Rust")
    needed = [each for each in only(theirs, "Dependencies") if each.get("Name") == RUNTIME]
    if not needed:
        raise SystemExit(f"Bale's package doesn't name {RUNTIME}")
    only(ours, "Dependencies").extend(needed)
    capabilities = only(ours, "Capabilities")
    # FFmpegInteropX's classes.
    ours.insert(list(ours).index(capabilities), only(theirs, "Extensions"))
    if options.debug:
        Xml.SubElement(capabilities, f"{{{RESCAP}}}Capability", Name="inputInjectionBrokered")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--debug", action="store_true", help="for a build with debug-probes")
    parser.add_argument("--as-bale", action="store_true", help="with Bale's own identity and name")
    parser.add_argument("package", type=Path, help="Bale's .msix")
    parser.add_argument("manifest", type=Path, help="the C# app's Package.appxmanifest")
    parser.add_argument("version")
    parser.add_argument("layout", type=Path)
    options = parser.parse_args()
    for prefix, uri in NAMESPACES.items():
        Xml.register_namespace(prefix, uri)
    with zipfile.ZipFile(options.package) as bale:
        for name in bale.namelist():
            if (place := file_in_layout(name)) is not None:
                path = options.layout / place
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(bale.read(name))
        theirs = Xml.fromstring(bale.read("AppxManifest.xml"))
    ours = Xml.parse(options.manifest)
    make_manifest(ours.getroot(), theirs, options)
    # Its prefixes are only named in here, which the writer doesn't count as used.
    ours.getroot().set("IgnorableNamespaces", "uap rescap")
    ours.write(options.layout / "AppxManifest.xml", encoding="utf-8", xml_declaration=True)


main()
