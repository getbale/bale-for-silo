#!/usr/bin/env python3
"""Require one bale_ui ABI number on both sides of the C ABI.

bale_native.dll reports `ABI_VERSION` (native/bale-native/src/abi.rs). The C# side keeps the number once, in
`RustUi.ExpectedAbi`; every other C# file that asks `bale_ui_abi_version()` must compare against that constant,
never a number of its own. A stale copy makes the piece refuse to open and fall back to XAML without an error (12-17:
the bar, dialogs, menus, panel and pieces expected 46 while the DLL was at 48).

An optional repository-root argument lets this check run on temporary bad samples.
Uses only Python's standard library.
"""

import argparse
import re
import sys
from pathlib import Path


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("root", nargs="?", default=Path(__file__).resolve().parent.parent, type=Path)
    root = parser.parse_args().root
    problems = []

    rust = (root / "native/bale-native/src/abi.rs").read_text(encoding="utf-8")
    rust_abi = re.search(r"const ABI_VERSION: u32 = (\d+);", rust)
    rust_ui = (root / "src/Bale.Xbox/Services/RustUi.cs").read_text(encoding="utf-8")
    cs_abi = re.search(r"internal const uint ExpectedAbi = (\d+);", rust_ui)
    if not rust_abi or not cs_abi:
        problems.append("could not read ABI_VERSION (bale-native abi.rs) or RustUi.ExpectedAbi (RustUi.cs)")
    elif rust_abi.group(1) != cs_abi.group(1):
        problems.append(f"bale_ui ABI_VERSION is {rust_abi.group(1)} but RustUi.ExpectedAbi is {cs_abi.group(1)}")

    for path in sorted((root / "src").rglob("*.cs")):
        text = path.read_text(encoding="utf-8")
        if "bale_ui_abi_version" not in text or path.name == "RustUi.cs":
            continue
        rel = path.relative_to(root)
        for m in re.finditer(r"ExpectedAbi\s*=\s*(\d+)\s*;", text):
            problems.append(f"{rel}: ExpectedAbi = {m.group(1)}; use RustUi.ExpectedAbi")
        for m in re.finditer(r"bale_ui_abi_version\(\)\s*[!=]=\s*(\d+)", text):
            problems.append(f"{rel}: compares bale_ui_abi_version() with {m.group(1)}; use RustUi.ExpectedAbi")

    for problem in problems:
        print(f"check-bale-ui-abi: {problem}", file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
