#!/usr/bin/env python3
# TITLE: Save SHA-256 checksums
# TOOLTIP: Write checksums.txt beside the selected files
# SHOW_WINDOW: false

import hashlib
import pathlib
import sys

with open("checksums.txt", "w", encoding="utf-8") as out:
    for path in map(pathlib.Path, sys.argv[1:]):
        if path.is_file():
            with path.open("rb") as f:
                digest = hashlib.file_digest(f, "sha256").hexdigest()
            out.write(f"{digest}  {path.name}\n")
