# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Refuses a build whose binaries hold a crate that THIRD_PARTY_NOTICES.md, which ships with the package, does not name, and one
whose release package would hold a crate that is for debug packages alone.

build.sh runs it before it builds. The crates are those that cargo links for the console: no build scripts, no macros, no tests.
"""

import re
import subprocess

import pins

NOTICES = pins.ROOT / "THIRD_PARTY_NOTICES.md"
TARGET = "x86_64-pc-windows-msvc"
# bale.exe and bale_gpu.dll, with the features that bring other crates: a debug package's bale_gpu.dll holds more of them.
CRATES = {"bale-xbox": "", "bale-gpu": "debug-probes"}
# ass-rs, which only a debug package has beside libass.
DEBUG_CRATES = ("ass-core", "ass-renderer")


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


def for_debug_alone(tree: str) -> list[str]:
    """The crates of `tree` that no release package may hold."""
    names = {line.split()[0] for line in tree.splitlines() if line.strip()}
    return sorted(names.intersection(DEBUG_CRATES))


def main() -> None:
    notices = NOTICES.read_text(encoding="utf-8")
    trees = {crate: linked_crates(crate, features) for crate, features in CRATES.items()}
    # Else they have other names now, and nothing would be found below.
    if (found := for_debug_alone(trees["bale-gpu"])) != sorted(DEBUG_CRATES):
        raise SystemExit(f"A debug bale_gpu.dll holds {found} of {DEBUG_CRATES}: update DEBUG_CRATES")
    for crate in CRATES:
        if found := for_debug_alone(linked_crates(crate, "")):
            raise SystemExit(
                f"{crate} holds {', '.join(found)} without debug-probes, which only a debug package may have."
            )
    missing = {each for tree in trees.values() for each in unnamed(tree, notices)}
    if missing:
        raise SystemExit(f"{NOTICES.name} does not name: {', '.join(sorted(missing))}. Add them, with their licences.")


if __name__ == "__main__":
    main()
