# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Ledare's literals in Python, the crate `ledare_literals`'s
(ledare/literals.rs; decisions/layout_library.md, "Ledare writes floats and
names as literals of its own, ..."), through the extension
`ledare._literals`, for the Python whose words a Rust copy is held to: a
name quoted (`quoted`), and a value written as a message writes one
(`spelled`), as `_core`'s held value is written, which calls the same
`spelled`. A float needs nothing of its own: Python's `repr` spells it as
Ledare does."""

from __future__ import annotations

from ledare._literals import quoted, spelled

__all__ = ["quoted", "spelled"]
