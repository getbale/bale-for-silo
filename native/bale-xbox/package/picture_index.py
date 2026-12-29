# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""resources.pri, the package's index of its pictures, as the Store takes it: with no wish to be merged with other packages'.

`pri new` (pri-rs) always sets that wish, AutoMerge, which the certification kit refuses ("App resources"). makepri.exe leaves it
out unless it is asked. As a program this takes it out of the file.
"""

import argparse
import struct
from pathlib import Path

# The section that describes the file begins with its flags. AutoMerge is the first of them.
DESCRIPTOR = b"[mrm_pridescex]\0"
AUTO_MERGE = 1
# Of the file: where the list of its sections and the first section begin, and how many there are.
HEADER = struct.Struct("<16xIIH")
# In the list: a section's name and where it is.
ENTRY = struct.Struct("<16s8xI4x")
# A section repeats its name in its own header.
SECTION_HEADER = 32
FLAGS = struct.Struct("<H")
UNREADABLE = "resources.pri is not an index of resources"


class NoIndex(Exception):
    """What is no resources.pri."""


def flags_at(index: bytes) -> int:
    """Where the file's flags are."""
    try:
        entries, first, count = HEADER.unpack_from(index)
        for number in range(count):
            name, place = ENTRY.unpack_from(index, entries + number * ENTRY.size)
            start = first + place
            if name == DESCRIPTOR and index[start : start + len(name)] == name:
                FLAGS.unpack_from(index, start + SECTION_HEADER)
                return start + SECTION_HEADER
    except struct.error as error:
        raise NoIndex(UNREADABLE) from error
    raise NoIndex(UNREADABLE)


def merges_itself(index: bytes) -> bool:
    return bool(FLAGS.unpack_from(index, flags_at(index))[0] & AUTO_MERGE)


def without_merging(index: bytes) -> bytes:
    place = flags_at(index)
    (flags,) = FLAGS.unpack_from(index, place)
    return index[:place] + FLAGS.pack(flags & ~AUTO_MERGE) + index[place + FLAGS.size :]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("index", type=Path, help="resources.pri")
    path = parser.parse_args().index
    path.write_bytes(without_merging(path.read_bytes()))


if __name__ == "__main__":
    main()
