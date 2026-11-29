# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a reference names, "module:attribute", as the build names a
block's code to the programs of its actions (ledare/ledare.bzl): its
schematic generator, its spec's class, its layout generator. One function,
which depends on nothing, so that every program may call it, a layout
action's included, which carries no spec library (block_spec.py builds a
block's spec from its references)."""

from __future__ import annotations

import importlib


def imported(reference: str, expected: str | None = None) -> object:
    """The object that `reference`, "module:attribute", names, its module
    imported. Where `expected` says what a reference names after its
    colon, as "function" or "Class", a reference that names no attribute
    is refused, ValueError, before its module is imported; without it, the
    module is imported and the empty attribute looked up, as each program
    of the checks and the sweep did, which fails with AttributeError."""
    module_name, _, attribute = reference.partition(":")
    if expected is not None and not attribute:
        raise ValueError(f"expected module:{expected}, got {reference!r}")
    return getattr(importlib.import_module(module_name), attribute)
