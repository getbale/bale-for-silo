# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Refuses a build whose binaries hold a crate that THIRD_PARTY_NOTICES.md, which ships with the package, does not name.

build.sh runs it before it builds. The crates are those that cargo links for the console: no build scripts, no macros, no tests.
"""

import re
import subprocess

import pins

NOTICES = pins.ROOT / "THIRD_PARTY_NOTICES.md"
TARGET = "x86_64-pc-windows-msvc"
# bale.exe and bale_gpu.dll, with the features that bring other crates: a debug package's bale_gpu.dll holds more of them.
CRATES = {"bale-xbox": "", "bale-gpu": "debug-probes"}


def linked_crates(crate: str, features: str) -> str:
    """What cargo prints: a line for each crate, with its version and, for one of a folder or of git, where it is from."""
    command = ["cargo", "tree", "--color", "never", "--locked", "--target", TARGET, "--prefix", "none"]
    command += ["--edges", "normal,no-proc-macro", "--features", features]
    return subprocess.run(
        command, cwd=pins.ROOT / "native" / crate, stdout=subprocess.PIPE, text=True, check=True
    ).stdout


def unnamed(tree: str, notices: str) -> list[str]:
    """The crates of others that the notices don't name. A name counts in backquotes, or as the text of a link."""
    named = set(re.findall(r"[`\[]([A-Za-z0-9_-]+)[`\]]", notices))
    crates = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    return sorted(f"{name} {version}" for name, version in crates if name not in named and not name.startswith("bale-"))


def main() -> None:
    notices = NOTICES.read_text(encoding="utf-8")
    missing = {each for crate, features in CRATES.items() for each in unnamed(linked_crates(crate, features), notices)}
    if missing:
        raise SystemExit(f"{NOTICES.name} does not name: {', '.join(sorted(missing))}. Add them, with their licences.")


if __name__ == "__main__":
    main()
