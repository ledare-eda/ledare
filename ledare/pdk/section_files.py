# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The file that holds a section of a PDK's model library in Ledare's copies
of its models (sections.py), which the copies write and the simulations and
the model bins' extraction include: in a module of its own, so that what
includes a section's file depends on its name alone, not on the reading of
the model text that splits the libraries."""

from __future__ import annotations


def section_file(library: str, section: str) -> str:
    """The file that holds `section` of `library`, a path as the descriptor
    or a `.lib` reference names the library, beside it. ngspice matches
    sections' names regardless of case, so the file's name is in lower
    case."""
    return f"{library}.{section.lower()}.section"
