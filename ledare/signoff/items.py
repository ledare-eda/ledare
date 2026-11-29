# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""How every check of a hazard names a device in its items, as a block
lists it in `known_violations`, the crate `signoff_items`'s (items.rs,
through `ledare.signoff._items`), in a library of its own, which judges
nothing and depends on no other library, so that the checks that read the
cell, the circuit or simulations, each a program of its own, Python's and
Rust's, name a device one way (decisions/verification.md, "A check's accepted shortfalls are
entries of `known_violations`, ...")."""

from __future__ import annotations

from collections.abc import Sequence

from ledare.signoff import _items


def device(instances: Sequence[str], name: str) -> str:
    """Device `name` of the module that `instances` place, as an item names
    it: of the block's own module by its name, "M3", and of a placed block
    by the path of its instances, "/" between them, and ":", "X1:M3",
    "X1/X3:M3", as the matching test names a placed block's group. The
    crate's of an exact `str` and an exact list or tuple of exact strs,
    whose truth, join and format are Python's own; of anything else, a
    subclass whose truth or format is its own code, items.py's f-string as
    it was, which runs that code where it ran it."""
    if (
        type(name) is str
        and type(instances) in (list, tuple)
        and all(type(instance) is str for instance in instances)
    ):
        return _items.device(instances, name)
    return f"{'/'.join(instances)}:{name}" if instances else name
