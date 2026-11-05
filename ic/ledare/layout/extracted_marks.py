"""The comments that identify an extracted netlist and locate its devices.

`extraction.extract_parasitics` writes these marks; post-layout simulation and checks
read them without loading the programs that run DRC, LVS and extraction.
"""

from __future__ import annotations

# The first line of an extracted netlist, which says which GDS it is of.
EXTRACTED_FROM = "* ledare: extracted from the GDS with sha256 "
# The lines of the problem with an extracted netlist's names, after
# EXTRACTED_FROM's (see `naming_error`).
UNNAMED = "* ledare: not named as the schematic: "
# A line per transistor of an extracted netlist, with a point of its
# channel (see `device_points`): "* ledare: device X4 at -9820 17420".
DEVICE = "* ledare: device "


def extracted_from(spice: str) -> str | None:
    """The SHA-256 of the GDS that the netlist `spice` was extracted from
    by `extraction.extract_parasitics`, or None if it doesn't say."""
    first = spice.split("\n", 1)[0]
    return (
        first.removeprefix(EXTRACTED_FROM) if first.startswith(EXTRACTED_FROM) else None
    )


def naming_error(spice: str) -> str | None:
    """Why the netlist `spice` from `extraction.extract_parasitics` doesn't name its
    nets as the schematic does, or None if it does."""
    problem = [
        line.removeprefix(UNNAMED)
        for line in spice.splitlines()[1:]
        if line.startswith(UNNAMED)
    ]
    return "\n".join(problem) if problem else None


def device_points(spice: str) -> dict[str, tuple[int, int]]:
    """A point of each transistor's channel in the netlist `spice` from
    `extraction.extract_parasitics`, in nm in the layout's cell, by the device's name
    ("X4"): where Magic says it is (see `extraction._points`). Every finger is a
    device of the extracted netlist, so the points say where its fingers
    are, which ic/ledare/layout/places.py finds in the drawn cell."""
    found: dict[str, tuple[int, int]] = {}
    for line in spice.splitlines():
        if line.startswith(DEVICE):
            name, at, x, y = line.removeprefix(DEVICE).split()
            if at != "at":
                raise ValueError(f"not a device's point: {line}")
            found[name] = (int(x), int(y))
    return found
