#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 KassenSturz contributors
"""Fail when a msgstr (or msgid) repeats its own text in continuation lines.

A leftover `msgstr "full text"` followed by `"full text"` lines is
concatenated by gettext, so the user sees the text twice (#1481).
Usage: check-po-duplicates.py [file.po ...]   (default: po/*/kassensturz.po)
"""
import glob
import re
import sys


def entries(path):
    """Yield (line_number, keyword, [string pieces]) for every po string."""
    key, pieces, start = None, [], 0
    with open(path, encoding="utf-8") as f:
        for n, raw in enumerate(f, 1):
            line = raw.rstrip("\n")
            m = re.match(r'^(msgid|msgid_plural|msgstr(?:\[\d+\])?)\s+"(.*)"$', line)
            if m:
                if key:
                    yield start, key, pieces
                key, pieces, start = m.group(1), [m.group(2)], n
            elif key and re.match(r'^"(.*)"$', line):
                pieces.append(line[1:-1])
            else:
                if key:
                    yield start, key, pieces
                key, pieces = None, []
    if key:
        yield start, key, pieces


def doubled(pieces):
    """True when the pieces after the first are a repeat of the first (or the whole)."""
    if len(pieces) < 2:
        return False
    first = pieces[0]
    if len(first) < 20:
        return False
    rest = "".join(pieces[1:])
    whole = "".join(pieces)
    # first piece reappears later, or the whole text is two equal halves
    if rest.startswith(first) or rest == first:
        return True
    half = len(whole) // 2
    return len(whole) % 2 == 0 and whole[:half] == whole[half:] and half >= 20


def self_test():
    assert not doubled(["short"])
    assert not doubled(["A normal text that is long enough.", ""])
    assert not doubled(["", "A normal wrapped text that is long ", "enough to wrap."])
    one = "Sie können Rechnungen am bisherigen Ort verknüpfen."
    assert doubled([one, one])
    assert doubled([one, one[:20], one[20:]])
    return 0


def main(argv):
    if argv == ["--self-test"]:
        return self_test()
    files = argv or sorted(glob.glob("po/*/kassensturz.po"))
    bad = 0
    for path in files:
        for line, key, pieces in entries(path):
            if doubled(pieces):
                print(f"{path}:{line}: {key} repeats its own text in continuation lines")
                bad += 1
    if bad:
        print(f"{bad} duplicated entr{'y' if bad == 1 else 'ies'} found", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
