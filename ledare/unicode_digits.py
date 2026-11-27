"""The table of the characters that Python reads as digits, which the crate
`python_digits` (python_digits.rs) reads with no Python, for the sign-off
program's ordering of names (`signoff_items::Unicode`, signoff/items.rs),
Python's `float` of a str (python_float.rs) and the grammar of external
SPICE: each run of decimal digits, whose
values `unicodedata.decimal` gives and Python's `int` reads, and each run of
the other characters that `str.isdigit` accepts, of the Unicode version of
the Python that writes it (`unicodedata.unidata_version`), as the Rust source
unicode_digits.rs, which unicode_digits_test.py holds to this Python, every
code point:

    python -m ledare.unicode_digits > ledare/unicode_digits.rs
"""

from __future__ import annotations

import sys
import unicodedata


def runs() -> tuple[list[tuple[int, int, int]], list[tuple[int, int]]]:
    """Each run of decimal digits, its first code point, its last and its
    first's value, a run's values counting up by one; and each run of the
    other digits that `str.isdigit` accepts, its first and its last."""
    decimals: list[tuple[int, int, int]] = []
    digits: list[tuple[int, int]] = []
    for point in range(sys.maxunicode + 1):
        c = chr(point)
        value = unicodedata.decimal(c, None)
        if value is not None:
            last = decimals[-1] if decimals else None
            if (
                last is not None
                and last[1] == point - 1
                and last[2] + point - last[0] == value
            ):
                decimals[-1] = (last[0], point, last[2])
            else:
                decimals.append((point, point, value))
        elif c.isdigit():
            if digits and digits[-1][1] == point - 1:
                digits[-1] = (digits[-1][0], point)
            else:
                digits.append((point, point))
    return decimals, digits


def source() -> str:
    """unicode_digits.rs's text, of this Python's Unicode table."""
    decimals, digits = runs()
    lines = [
        "// The characters that Python reads as digits, of Unicode",
        f"// {unicodedata.unidata_version}, as ledare/unicode_digits.py",
        "// writes them; unicode_digits_test.py holds them to Python's.",
        "",
        "/// The Unicode version of the table, Python's",
        "/// `unicodedata.unidata_version`.",
        f'pub const UNICODE_VERSION: &str = "{unicodedata.unidata_version}";',
        "",
        "/// Each run of decimal digits: its first code point, its last, and its",
        "/// first's value, the values counting up by one.",
        "pub const DECIMALS: &[(u32, u32, u8)] = &[",
        *(f"    (0x{a:X}, 0x{b:X}, {v})," for a, b, v in decimals),
        "];",
        "",
        "/// Each run of the other characters that `str.isdigit` accepts: its",
        "/// first code point and its last.",
        "pub const DIGITS: &[(u32, u32)] = &[",
        *(f"    (0x{a:X}, 0x{b:X})," for a, b in digits),
        "];",
        "",
    ]
    return "\n".join(lines)


if __name__ == "__main__":
    sys.stdout.write(source())
