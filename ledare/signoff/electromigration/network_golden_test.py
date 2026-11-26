"""Every field of a few cells' networks pinned to its bits, and each
error's class and words: what network.py built at 0074b68c0, before the
crate (proposals/layout_in_rust.md, step 16g). A cell's networks are
described whole (`described`): each array's dtype and bytes, each float's
type and hex, each int's and str's value, the cross-sections' CSR matrix
and the shares' types. The golden is the description's SHA-256, or the
error's class and words.

The fixtures hold what a change of the build's arithmetic or order would
move: pieces of a layer whose cross-sections interleave, blocks divided
unevenly beside each other, vias alone and in a compact array, contacts
on two regions, a MIM capacitor's plates, poly meshed with entries, one
of an int area, a pin whose middle and ends are on its metal's edge, and
a narrow corner. The cut-on-no-layer AssertionError, which no cell
reaches, is pinned by network_tests.rs."""

from __future__ import annotations

import copy
import dataclasses
import hashlib
import pickle
import unittest
from collections.abc import Callable, Mapping, Sequence
from typing import Any

import numpy as np

from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.signoff.electromigration.network import (
    Cut,
    Exit,
    Network,
    Section,
    networks,
)
from ledare.signoff.electromigration.shapes import Face
from ledare.signoff.electromigration.testing import TECH

Box = tuple[int, int, int, int]


def _cell(
    boxes: Sequence[tuple[str, Box, str]], pins: Sequence[tuple[str, str, Box]] = ()
) -> Cell:
    cell = Cell("golden")
    for layer, (x0, y0, x1, y1), net in boxes:
        cell.add(layer, Rect(x0, y0, x1, y1), net)
    for net, layer, (x0, y0, x1, y1) in pins:
        cell.pin(net, layer, Rect(x0, y0, x1, y1))
    cell.freeze()
    return cell


def _straps() -> tuple[Cell, dict[str, Any]]:
    """Two pieces of m1 whose cross-sections interleave, the first an L of
    blocks divided unevenly, m2 over it, a compact 2-by-2 array of vias
    and one alone, and a pin along the strap."""
    vias = [
        ("via1", (x, y, x + 260, y + 260), "n")
        for x, y in ((101, 0), (101, 260), (361, 0), (361, 260), (4001, 0))
    ]
    boxes = [
        ("m1", (0, 0, 10007, 521), "n"),
        ("m1", (0, 521, 77, 9001), "n"),
        ("m1", (2003, 3001, 9007, 3402), "n"),
        ("m1", (5003, 3402, 5404, 7007), "n"),
        ("m2", (0, 0, 10007, 521), "n"),
        *vias,
    ]
    return _cell(boxes, [("n", "m1", (0, 0, 10007, 521))]), {
        "size": 0.25,
        "aspect": 1.0,
    }


def _contacts() -> tuple[Cell, dict[str, Any]]:
    """Contacts on two regions of diffusion, with their implant."""
    boxes = [
        ("diff", (0, 0, 1000, 600), "s"),
        ("diff", (1000, 0, 2000, 600), "s"),
        ("diff", (3000, 0, 4000, 600), "s"),
        ("m1", (0, 0, 4000, 600), "s"),
        ("contact", (100, 100, 320, 320), "s"),
        ("contact", (1600, 100, 1820, 320), "s"),
        ("contact", (3100, 100, 3320, 320), "s"),
        ("nplus", (-100, -100, 4100, 700), ""),
    ]
    return _cell(boxes, [("s", "m1", (0, 0, 4000, 600))]), {}


def _plates(dx: int) -> Callable[[], tuple[Cell, dict[str, Any]]]:
    """A MIM capacitor's plates, the top's edges `dx` off the lines that
    the bottom's mesh would have, whose shares are their areas under the
    cells."""

    def made() -> tuple[Cell, dict[str, Any]]:
        boxes = [
            ("m4", (0, 0, 14000, 14000), "b"),
            ("capm", (2100 + dx, 2100, 11900, 11900 - dx), "a"),
        ]
        return _cell(boxes), {"size": 0.37}

    return made


def _poly() -> tuple[Cell, dict[str, Any]]:
    """Poly meshed, contacted, with entries partly over its cells and one
    within a cell."""
    boxes = [
        ("poly", (0, 0, 3001, 181), "g"),
        ("contact", (10, -20, 230, 200), "g"),
        ("m1", (0, -50, 400, 250), "g"),
    ]
    # The last within one cell, so that its area there is an int.
    entries = [
        Face(0, 0, "poly", Rect(333, 1, 1777, 179)),
        Face(0, 0, "poly", Rect(1, 0, 3001, 181)),
        Face(1, 0, "poly", Rect(2401, 41, 2411, 61)),
    ]
    poly = {"typical": 7.0, "high": 9.0, "low": 5.0}
    return _cell(boxes, [("g", "m1", (0, -50, 400, 250))]), {
        "poly": poly,
        "entries": entries,
    }


def _pin_end() -> tuple[Cell, dict[str, Any]]:
    """A pin whose middle and ends are all on its metal's right edge, the
    nearest that a nanometre would move off it."""
    return _cell(
        [("m1", (0, 0, 4000, 400), "n")], [("n", "m1", (3800, 0, 4200, 400))]
    ), {}


def _corner() -> tuple[Cell, dict[str, Any]]:
    """Two shapes that overlap only at a corner, narrowly."""
    boxes = [("m2", (0, 0, 1500, 10000), "n"), ("m2", (1200, 9700, 11200, 11200), "n")]
    return _cell(boxes), {}


FIXTURES: dict[str, Callable[[], tuple[Cell, dict[str, Any]]]] = {
    "straps": _straps,
    "contacts": _contacts,
    "plates": _plates(0),
    "plates, a nanometre off": _plates(1),
    "poly": _poly,
    "pin end": _pin_end,
    "corner": _corner,
}


def _float(value: float) -> str:
    return f"{type(value).__name__}:{float(value).hex()}"


def _array(array: np.ndarray) -> str:
    return f"{array.dtype.str}{array.shape}:{array.tobytes().hex()}"


def _network(n: Network) -> list[str]:
    crossing = n.crossing
    return [
        f"net {n.net} nodes {n.nodes}",
        f"a {_array(n.a)}",
        f"b {_array(n.b)}",
        f"layers {n.layers}",
        f"face_layer {_array(n.face_layer)}",
        f"face_factor {_array(n.face_factor)}",
        *(
            f"cut {c.layer} {c.cuts} {c.below} {c.implant!r} {_float(c.x_nm)}"
            f" {_float(c.y_nm)} {c.held}"
            for c in n.cuts
        ),
        *(
            f"section {s.layer} {s.axis} {_float(s.at)} {_float(s.low)} {_float(s.high)}"
            for s in n.sections
        ),
        f"crossing {crossing.shape} {_array(crossing.data)}"
        f" {_array(crossing.indices)} {_array(crossing.indptr)}",
        *(f"shapes {layer} {rects}" for layer, rects in n.shapes.items()),
        *(f"pin {exits}" for exits in n.pins),
        *(
            f"contacts {region} "
            + " ".join(f"{node}:{type(c).__name__}:{c!r}" for node, c in found)
            for region, found in n.contacts.items()
        ),
        f"held {n.held}",
        f"sheets {sorted((k, sorted(v.items())) for k, v in n.sheets.items())}",
    ]


def described(found: Mapping[str, Network] | BaseException) -> str:
    """A cell's networks, every field, or the error that their build
    raised, its class and words."""
    if isinstance(found, BaseException):
        return f"{type(found).__name__}: {found}"
    return "\n".join(line for n in found.values() for line in _network(n))


def built(name: str) -> Mapping[str, Network] | BaseException:
    cell, kwargs = FIXTURES[name]()
    try:
        return networks(cell, TECH, **kwargs)
    except Exception as error:  # noqa: BLE001
        return error


def golden(found: Mapping[str, Network] | BaseException) -> str:
    """The golden of a description: an error's words whole, a network's
    SHA-256."""
    text = described(found)
    if isinstance(found, BaseException):
        return text
    return hashlib.sha256(text.encode()).hexdigest()


# What network.py built at 0074b68c0.
GOLDEN = {
    "straps": "fd260bdd35befa2dd3f5bc3f3a5aa8cd8fc7402149221edba8de1557648438d6",
    "contacts": "069e5c4c81c6a812a74135be40f2028f54c85ccd5ac881ee87ee1fa90e34670d",
    "plates": "8fe218575363866bcebcd07bf8515c619fe5d2f937535f3fab01ec5dbd0c0790",
    "plates, a nanometre off": (
        "01ebe69427627404e8ef9c57aaad4d0ae54622a729e0d0ed44accf973d09742e"
    ),
    "poly": "f1aae02ca212a21dc68c61480b1cdc3196873fe9c0dcb99e7795618fb8085005",
    "pin end": "284c7236b684a53a8e97ce0205011de8686c15a0cc3fd918be2e1232fe7cf512",
    "corner": (
        "ElectromigrationError: n's m2 shapes (0, 0)-(1.5, 10) um and"
        " (1.2, 9.7)-(11.2, 11.2) um overlap only at a corner, over"
        " (1.2, 9.7)-(1.5, 10) um, where the metal narrows to 0.424 um across"
        " the overlap's diagonal, narrower than either, which the check's"
        " cross-sections don't measure: draw them to overlap across one's"
        " whole width"
    ),
}


class GoldenTest(unittest.TestCase):
    def test_each_cell_s_networks_are_the_python_s_bit_for_bit(self) -> None:
        for name in FIXTURES:
            with self.subTest(name):
                found = built(name)
                self.assertEqual(golden(found), GOLDEN[name], described(found))

    def test_a_copy_a_pickle_and_a_dict_are_the_python_s_too(self) -> None:
        """A `Network` holds no crate object, so a deep copy of a cell's
        networks, their pickle and their `dataclasses.asdict`, made back
        into networks, are each what network.py built, whole."""
        for name in FIXTURES:
            found = built(name)
            if isinstance(found, BaseException):
                continue
            made = {
                "a deep copy": copy.deepcopy(found),
                "a pickle": pickle.loads(pickle.dumps(found)),
                "a dict": {
                    net: _from_dict(dataclasses.asdict(n)) for net, n in found.items()
                },
            }
            for how, again in made.items():
                with self.subTest(name, how=how):
                    self.assertEqual(golden(again), GOLDEN[name])


def _from_dict(fields: dict[str, Any]) -> Network:
    """The `Network` that `dataclasses.asdict` made `fields` of."""
    fields["cuts"] = [Cut(**cut) for cut in fields["cuts"]]
    fields["sections"] = [Section(**section) for section in fields["sections"]]
    fields["pins"] = [tuple(Exit(**e) for e in exits) for exits in fields["pins"]]
    return Network(**fields)


if __name__ == "__main__":
    unittest.main()
