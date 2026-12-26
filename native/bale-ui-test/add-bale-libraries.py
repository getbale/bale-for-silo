# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Copies the libraries of a Bale package into the test app's layout, for playing a film (README.md).

    add-bale-libraries.py <Bale's .msix> <layout folder>

FFmpegInteropX's classes, the C++ runtime it needs and the capabilities for films come from Bale's manifest as well.
"""

import sys
import zipfile
from pathlib import Path
from xml.etree import ElementTree as Xml

NAMESPACES = {
    "": "http://schemas.microsoft.com/appx/manifest/foundation/windows10",
    "uap": "http://schemas.microsoft.com/appx/manifest/uap/windows10",
    "rescap": "http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities",
}
RUNTIME = "Microsoft.VCLibs.140.00"
# XAML's own, and the pages this app has built in.
NOT_NEEDED = {"Microsoft.Web.WebView2.Core.dll", "WebView2Loader.dll", "bale_ui.dll"}


def main(package: Path, layout: Path) -> None:
    for prefix, uri in NAMESPACES.items():
        Xml.register_namespace(prefix, uri)
    with zipfile.ZipFile(package) as bale:
        # Bale.exe carries .NET inside itself, so every DLL is a native one.
        for name in bale.namelist():
            if name.endswith(".dll") and "/" not in name and name not in NOT_NEEDED:
                (layout / name).write_bytes(bale.read(name))
        theirs = Xml.fromstring(bale.read("AppxManifest.xml"))
    path = layout / "AppxManifest.xml"
    ours = Xml.parse(path)
    root = ours.getroot()

    def only(tree: Xml.Element, name: str) -> Xml.Element:
        found = tree.find(name, NAMESPACES)
        if found is None:
            sys.exit(f"No {name} in a manifest")
        return found

    dependencies = only(root, "Dependencies")
    dependencies.extend(
        each for each in only(theirs, "Dependencies") if each.get("Name") == RUNTIME
    )
    root.insert(list(root).index(only(root, "Capabilities")), only(theirs, "Extensions"))
    only(root, "Capabilities").extend(
        each
        for each in only(theirs, "Capabilities")
        if each.tag.startswith("{" + NAMESPACES["rescap"])
    )
    root.set("IgnorableNamespaces", "uap rescap")
    ours.write(path, encoding="utf-8", xml_declaration=True)


if len(sys.argv) != 3:
    sys.exit(__doc__)
main(Path(sys.argv[1]), Path(sys.argv[2]))
