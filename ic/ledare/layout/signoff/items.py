"""How every check of a hazard names a device in its items, as a block
lists it in `known_violations`, in a library of its own, which judges
nothing and depends on no other library, so that the checks that read the
cell, the circuit or simulations, each a program of its own, name a device
one way (decisions/verification.md, "A check's accepted shortfalls are
entries of `known_violations`, ...")."""

from __future__ import annotations

from collections.abc import Sequence


def device(instances: Sequence[str], name: str) -> str:
    """Device `name` of the module that `instances` place, as an item names
    it: of the block's own module by its name, "M3", and of a placed block
    by the path of its instances, "/" between them, and ":", "X1:M3",
    "X1/X3:M3", as the matching test names a placed block's group."""
    return f"{'/'.join(instances)}:{name}" if instances else name
