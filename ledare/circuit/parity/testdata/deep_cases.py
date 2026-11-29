# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The circuit parity test's deep cases: packages too deep to write by hand,
which a program writes: blocks each on the axis of the next, 120 deep, near
the depth past which the Python's recursion passes its limit, some 140
(proposals/done/procedural_schematics.md, "Where the Python raises"), so that
the two languages are held equal where the Rust finds the mirrors of
blocks on an axis on a stack of its own rather than by recursion.

- `hierarchy`: 120 modules, each with symmetric capacitors from `a` and
  `b` to `vss`, and, but the first, the one before it on its axis. Valid,
  so it is answered scrambled too.
- `hierarchy_broken`: the same, but the first's pair is a capacitor and a
  transistor, which differ, so that its `SymmetryError` is each module's,
  through every block on an axis above it.

Usage (the genrule `deep_cases` in ledare/circuit/parity/BUILD.bazel):

    deep_cases <case>.binpb ...

writes each case to its path, by the file's name, and fails on a name that
names no case, or where a case is left out.
"""

from __future__ import annotations

import sys
from collections.abc import Callable, Sequence
from pathlib import Path

from ledare.circuit import circuit_pb2

# How deep the blocks stand on each other's axes.
_DEPTH = 120


def _capacitor(name: str, a: str) -> circuit_pb2.Device:
    return circuit_pb2.Device(
        name=name,
        pdk_capacitor=circuit_pb2.PdkCapacitor(
            a=a,
            b="vss",
            cell="cap_mim_2f0fF",
            device_class="mim",
            width_nm=5000,
            length_nm=5000,
            multiplier=1,
        ),
    )


def _transistor(name: str, d: str) -> circuit_pb2.Device:
    return circuit_pb2.Device(
        name=name,
        mosfet=circuit_pb2.Mosfet(
            d=d,
            g="a",
            s="vss",
            b="vss",
            cell="nfet_03v3",
            device_class="core",
            polarity=circuit_pb2.NMOS,
            finger_width_nm=1000,
            length_nm=500,
            fingers=1,
            multiplier=1,
        ),
    )


def _hierarchy(broken: bool) -> bytes:
    """`_DEPTH` modules, each on the axis of the next; the first's pair
    differs where `broken`."""
    ports = [
        circuit_pb2.Port(
            name="a", direction=circuit_pb2.Port.INPUT, role=circuit_pb2.Port.SIGNAL
        ),
        circuit_pb2.Port(
            name="b", direction=circuit_pb2.Port.INPUT, role=circuit_pb2.Port.SIGNAL
        ),
        circuit_pb2.Port(
            name="vss", direction=circuit_pb2.Port.INOUT, role=circuit_pb2.Port.GROUND
        ),
    ]
    modules = []
    for level in range(_DEPTH):
        second = (
            _transistor("CB", "b") if broken and level == 0 else _capacitor("CB", "b")
        )
        instances = (
            []
            if level == 0
            else [
                circuit_pb2.Instance(
                    name="X",
                    module=f"cell{level - 1}",
                    connections=[
                        circuit_pb2.Connection(port=port, net=port)
                        for port in ("a", "b", "vss")
                    ],
                )
            ]
        )
        modules.append(
            circuit_pb2.Module(
                name=f"cell{level}",
                kind=circuit_pb2.Module.MANUFACTURABLE,
                ports=ports,
                netlist=circuit_pb2.Netlist(
                    nets=["a", "b", "vss"],
                    instances=instances,
                    devices=[_capacitor("CA", "a"), second],
                    intents=[
                        circuit_pb2.Intent(
                            symmetry=circuit_pb2.SymmetryPair(a="CA", b="CB")
                        )
                    ],
                ),
            )
        )
    package = circuit_pb2.Package(top=f"cell{_DEPTH - 1}", modules=modules)
    return package.SerializeToString(deterministic=True)


CASES: dict[str, Callable[[], bytes]] = {
    "hierarchy": lambda: _hierarchy(broken=False),
    "hierarchy_broken": lambda: _hierarchy(broken=True),
}


def main(argv: Sequence[str]) -> int:
    paths = [Path(arg) for arg in argv]
    names = {path.stem for path in paths}
    unknown = sorted(names - CASES.keys())
    missing = sorted(CASES.keys() - names)
    if unknown or missing:
        print(
            f"deep_cases: no case is named {unknown}; not written: {missing}",
            file=sys.stderr,
        )
        return 2
    for path in paths:
        path.write_bytes(CASES[path.stem]())
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
