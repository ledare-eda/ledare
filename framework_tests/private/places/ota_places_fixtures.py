# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes Python-to-Rust parity fixtures for live real blocks' drawn cells
(`//blocks/ota:ota_low_offset` on gf180mcuD and sky130A), recording `places.drawn`
and `places.attach` outputs and wire protobufs in `places_fixtures.proto`'s
`FixtureSuite`."""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence
from pathlib import Path

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, places
from ledare.layout.cell import Cell, from_library
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity
from ledare.schematic.schematic import Block
from ledare.sim.compile import compile_pb2
from ledare.sim.gradient import Place
from ledare.spec.dut.places import places_fixtures_pb2
from ledare.spec.measurements.framework.protocol import fixture_proto


def _places_bytes(items: Sequence[Place]) -> bytes:
    msg = compile_pb2.Places()
    for p in items:
        msg.places.add(
            device=p.device,
            polarity=p.polarity,
            x=Quantity(value=p.x, unit="nm"),
            y=Quantity(value=p.y, unit="nm"),
            instance=p.instance,
        )
    return msg.SerializeToString(deterministic=True)


def _record_places(
    outcome: places_fixtures_pb2.Outcome, items: Sequence[Place], proto_bytes: bytes
) -> None:
    for p in items:
        outcome.places.add(
            device=p.device,
            polarity=p.polarity,
            x=p.x,
            y=p.y,
            instance=p.instance,
        )
    outcome.places_proto = proto_bytes
    outcome.has_places_proto = True


def _add_block_cases(
    suite: places_fixtures_pb2.FixtureSuite,
    name: str,
    pdk_name: str,
    cells_path: Path,
    circuit_path: Path,
) -> None:
    library_bytes = cells_path.read_bytes()
    package = circuit_pb2.Package.FromString(circuit_path.read_bytes())
    pdk = pdk_testing.load(pdk_name)

    def cell_fn() -> Cell:
        return from_library(cell_pb2.Library.FromString(library_bytes))

    # 1. `places.drawn` directly on the layout action's drawn cell.
    drawn_case = suite.drawn.add(name=f"{name}_drawn", library=library_bytes)
    drawn_case.package.CopyFrom(package)
    found_drawn = places.drawn(cell_fn(), package)
    _record_places(drawn_case.expected, found_drawn, _places_bytes(found_drawn))

    # 2. `places.attach` on the pre-layout schematic block, including
    # `fixture_proto`'s wire encoding.
    dut = Block(package)
    attach_case = suite.attach.add(name=f"{name}_attach", library=library_bytes)
    attach_case.dut.CopyFrom(dut.module)
    attach_case.package.CopyFrom(package)
    attach_case.pdk.CopyFrom(pdk.descriptor)
    attach_case.facts.CopyFrom(pdk_lib.simulator_facts_of(pdk))

    attached = places.attach(dut, cell_fn, package, pdk)
    assert attached.places is not None
    assert attached.units is None
    found_attach = attached.places()
    fixture = fixture_proto(attached)
    (annotated,) = [a for a in fixture.annotated if a.module == dut.name]
    _record_places(
        attach_case.expected,
        found_attach,
        annotated.places.SerializeToString(deterministic=True),
    )


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(allow_abbrev=False)
    parser.add_argument("--out", required=True)
    parser.add_argument(
        "--case",
        action="append",
        required=True,
        help="<name>:<pdk>:<cells.binpb>:<circuit.binpb>",
    )
    args = parser.parse_args(argv)

    suite = places_fixtures_pb2.FixtureSuite()
    for spec in args.case:
        name, pdk_name, cells_file, circuit_file = spec.split(":", 3)
        _add_block_cases(suite, name, pdk_name, Path(cells_file), Path(circuit_file))

    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_bytes(suite.SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
