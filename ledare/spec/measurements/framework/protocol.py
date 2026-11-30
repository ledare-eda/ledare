# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Framework-side helpers for the measurement protocol: building `Fixture`
and `Condition` messages from Python blocks and conditions (`fixture_proto`,
`condition_proto`).

Kept under `ledare/spec/measurements/framework` so that the measurement API
(`//ledare/spec/measurements`) carries nothing of Ledare's simulator,
schematic, circuit or PDK Python.
"""

from __future__ import annotations

from ledare.quantity.quantity import Quantity
from ledare.schematic.schematic import Block
from ledare.sim.compile import compile_pb2
from ledare.spec.conditions import Condition
from ledare.spec.measurements.protocol import ProtocolError


def condition_proto(condition: Condition) -> compile_pb2.Condition:
    """`condition` as a `CompileCall` holds it: every field of it but its PDK,
    which `CompileInputs` holds once (`CompileInputs.pdk`)."""
    message = compile_pb2.Condition(
        corner=condition.corner,
        passive_corner=condition.passive_corner,
        temperature=Quantity(value=condition.temperature_c, unit="degC"),
        supply_scale=Quantity(value=condition.supply_scale, unit="1"),
        supply_class=condition.supply_class,
        sample=condition.sample,
        mismatch=condition.mismatch,
        process=condition.process,
        swept=[
            compile_pb2.Swept(name=name, quantity=Quantity(value=value, unit=unit))
            for name, value, unit in condition.values
        ],
    )
    gradient = condition.gradient
    if gradient is not None:
        message.gradient.polarity = gradient.polarity
        message.gradient.dx = gradient.dx
        message.gradient.dy = gradient.dy
        match gradient.parameter:
            case "threshold":
                message.gradient.threshold.CopyFrom(
                    Quantity(value=gradient.size, unit="V/m")
                )
            case "current_factor":
                message.gradient.current_factor.CopyFrom(
                    Quantity(value=gradient.size, unit="1/m")
                )
    for estimated in condition.estimated:
        estimate = message.estimated.add(
            name=estimated.name,
            cell=estimated.cell,
            parameter=estimated.parameter,
            parallel=estimated.parallel,
        )
        if estimated.scale is not None:
            estimate.scale = estimated.scale
    return message


def _blocks(block: Block) -> list[Block]:
    """`block` and every block placed in it, at any depth."""
    found = [block]
    for inner in block.blocks.values():
        found.extend(_blocks(inner))
    return found


def _annotated(block: Block) -> compile_pb2.Annotated:
    """What `block` carries beside its circuit, by its module: its places
    and units found, which may draw its layout, its scale of the stress,
    and of an extracted block its schematic's circuit, whose nets every
    deck's capture of the operating point keeps."""
    annotated = compile_pb2.Annotated(module=block.name)
    if block.places is not None:
        annotated.places.SetInParent()
        for place in block.places():
            annotated.places.places.add(
                device=place.device,
                polarity=place.polarity,
                x=Quantity(value=place.x, unit="nm"),
                y=Quantity(value=place.y, unit="nm"),
                instance=place.instance,
            )
    if block.units is not None:
        annotated.units.SetInParent()
        for unit in block.units():
            annotated.units.units.add(
                instance=unit.instance,
                device=unit.device,
                index=unit.index,
                cell=unit.cell,
            )
    if block.stress_scale is not None:
        annotated.stress_scale = block.stress_scale
    if block.schematic is not None:
        annotated.schematic.CopyFrom(block.schematic.package)
    return annotated


def fixture_proto(testbench: Block) -> compile_pb2.Fixture:
    """`testbench` as a request holds it: its circuit, and what its blocks
    carry beside it, by module, which finds their places and units, as a
    simulation under a gradient or a sample does; raises ProtocolError
    where two blocks of one module carry different ones, which one
    subcircuit of the module couldn't."""
    found: dict[str, compile_pb2.Annotated] = {}
    for block in _blocks(testbench):
        annotated = _annotated(block)
        if found.setdefault(block.name, annotated) != annotated:
            raise ProtocolError(
                f"{testbench.name} has blocks of module {block.name} that carry "
                "different places, units, scales of the stress or schematics"
            )
    fixture = compile_pb2.Fixture(testbench=testbench.package)
    fixture.annotated.extend(
        found[name]
        for name in sorted(found)
        if any(
            found[name].HasField(field)
            for field in ("places", "units", "stress_scale", "schematic")
        )
    )
    return fixture
