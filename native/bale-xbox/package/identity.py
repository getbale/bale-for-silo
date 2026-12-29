# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Whose package it is: the development identity, or for the Store the one that Partner Center reserved.

The reserved one comes from the environment (docs/store-readiness.md): BALE_STORE_IDENTITY_NAME, BALE_STORE_PUBLISHER and, if it
differs, BALE_STORE_PUBLISHER_DISPLAY_NAME. Only a package for the Store takes it. As a program this prints the publisher, which
the certificate that signs the package must have as its subject.
"""

import argparse
import os
import re
from collections.abc import Mapping
from dataclasses import dataclass

DEVELOPMENT_NAME = "Bale.ClientForSilo"
DEVELOPMENT_PUBLISHER = "CN=Bale Development"
# The names of the variables, and the shape of what Partner Center gives (Product identity page).
NAME = "BALE_STORE_IDENTITY_NAME", r"[A-Za-z0-9.-]{3,50}"
PUBLISHER = "BALE_STORE_PUBLISHER", r"CN=[A-Za-z0-9][A-Za-z0-9 .-]*"
PUBLISHER_DISPLAY_NAME = "BALE_STORE_PUBLISHER_DISPLAY_NAME", r"[^\x00-\x1f]{1,256}"


@dataclass(frozen=True)
class StoreIdentity:
    name: str
    publisher: str
    # None: the manifest's own stays.
    publisher_display_name: str | None


def read_store_identity(environ: Mapping[str, str]) -> StoreIdentity | None:
    """None without the variables. An empty one counts as missing: that is what CI makes of a variable that is not set."""

    def value(variable: str, pattern: str) -> str | None:
        text = environ.get(variable, "").strip()
        if text and not re.fullmatch(pattern, text):
            raise SystemExit(
                f"{variable} is not what Partner Center's Product identity page shows (docs/store-readiness.md)"
            )
        return text or None

    name, publisher, display_name = value(*NAME), value(*PUBLISHER), value(*PUBLISHER_DISPLAY_NAME)
    if name and publisher:
        return StoreIdentity(name, publisher, display_name)
    if name or publisher or display_name:
        raise SystemExit(f"Set {NAME[0]} and {PUBLISHER[0]} together, or neither (docs/store-readiness.md)")
    return None


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--store", action="store_true", help="for a package for the Store")
    options = parser.parse_args()
    reserved = read_store_identity(os.environ) if options.store else None
    print(reserved.publisher if reserved else DEVELOPMENT_PUBLISHER)


if __name__ == "__main__":
    main()
