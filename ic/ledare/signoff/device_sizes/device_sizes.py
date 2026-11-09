"""The device sizes' check of a block's circuit: each device whose sizes its
class doesn't allow, in the sign-off report's findings
(decisions/verification.md, "A device's sizes are held to what its class
allows, from the circuit, ...").

A transistor's finger width and length must lie within a bin of its cell's
models (ic/ledare/pdk/model_bins.proto), where ngspice finds a model for
it, where the PDK answers its class by them (`ClassSizes.model_bins`); a
resistor's or a capacitor's width, length and area, each strip's or
unit's, within the sizes that its class's source states (`SizeLimits`). A
class that the PDK answers unchecked holds nothing.

It reads the circuit alone, flat, as the well bias does
(signoff/well_bias/well_bias.py):
the block's own module and the modules that it places, at every level. The
layout draws each device at the circuit's sizes, which LVS holds the
extracted devices to, so the circuit's sizes are the drawn ones. A module
of SPICE text, whose devices it can't see, a device of a class that the
answer doesn't name, and a transistor whose cell has no bins are its
errors. Its item is the device, by its path as every item that names a
device names it (`items.device`: "M3", "X1:M3"). The rule states sizes,
not a figure that a ratio could hold, so a finding has value, limit and
ratio 0, and every one falls short; its `context` says which of the
device's sizes its class doesn't allow, and what the class allows. The
answer says whether it runs: by the classes' sizes (`limits`); a hazard
that a deck answers is DRC's, and one that is unchecked the report lists
without a finding."""

from __future__ import annotations

from collections.abc import Iterator, Mapping, Sequence
from typing import assert_never

from ic.ledare.circuit import circuit_pb2
from ic.ledare.circuit import devices as circuit_devices
from ic.ledare.pdk import model_bins, model_bins_pb2, signoff_pb2
from ic.ledare.signoff import items, report_pb2

HAZARD = "device_sizes"


class DeviceSizesError(ValueError):
    """The check can't see a device of the circuit, or what its class
    allows."""


def findings(
    package: circuit_pb2.Package,
    hazard: signoff_pb2.DeviceSizes,
    bins: model_bins_pb2.ModelBins,
) -> list[report_pb2.SignoffFinding]:
    """The device sizes' findings of the circuit `package`, its top module
    the block's: each device whose sizes its class doesn't allow, by the
    PDK's answer, `hazard`, and its cells' models' bins, `bins`, by its
    item; none where the PDK doesn't answer the hazard by its classes'
    sizes. Raises a DeviceSizesError where a module is SPICE text, or a
    device's class or a transistor's bins aren't there."""
    if hazard.WhichOneof("answer") != "limits":
        return []
    limits = hazard.limits
    classes = {
        kind: {c.device_class: c for c in getattr(limits, facts.limits)}
        for kind, facts in circuit_devices.KINDS.items()
        if facts.limits is not None
    }
    cells = {c.cell: c for c in bins.cells}
    modules = {m.name: m for m in package.modules}
    found: list[report_pb2.SignoffFinding] = []
    for item, device in sorted(_devices(modules, modules[package.top])):
        kind = circuit_devices.which(device)
        match kind:
            case "mosfet":
                m = device.mosfet
                sizes = _class(classes["mosfet"], m.device_class, item)
                context = _mosfet(sizes, cells, m, item)
            case "pdk_resistor":
                r = device.pdk_resistor
                sizes = _class(classes["pdk_resistor"], r.device_class, item)
                context = _passive(sizes, r.width_nm, r.length_nm)
            case "pdk_capacitor":
                c = device.pdk_capacitor
                sizes = _class(classes["pdk_capacitor"], c.device_class, item)
                context = _passive(sizes, c.width_nm, c.length_nm)
            case "pdk_diode":
                d = device.pdk_diode
                sizes = _class(classes["pdk_diode"], d.device_class, item)
                context = _passive(sizes, d.width_nm, d.length_nm)
            case (
                "ideal_resistor"
                | "ideal_capacitor"
                | "ideal_inductor"
                | "voltage_source"
                | "current_source"
                | "vcvs"
                | "vccs"
            ):
                # An ideal element, which only a testbench module holds, of
                # no class of the PDK's.
                continue
            case None:
                raise DeviceSizesError(
                    f"{item} is a device of kind {kind}, whose sizes the check doesn't know"
                )
            case _:
                assert_never(kind)
        if context:
            found.append(
                report_pb2.SignoffFinding(
                    hazard=HAZARD,
                    item=item,
                    source=sizes.source,
                    guideline=hazard.guideline,
                    context=context,
                )
            )
    return found


def _devices(
    modules: Mapping[str, circuit_pb2.Module], top: circuit_pb2.Module
) -> Iterator[tuple[str, circuit_pb2.Device]]:
    """Each device of module `top` and of the modules that it places, at
    every level, of `modules` by their names, by its item. Raises a
    DeviceSizesError on a module of SPICE text."""

    def walk(
        module: circuit_pb2.Module, path: tuple[str, ...]
    ) -> Iterator[tuple[str, circuit_pb2.Device]]:
        if module.WhichOneof("body") != "netlist":
            what = f"{'/'.join(path)}, a module of" if path else "the block is"
            raise DeviceSizesError(
                f"{what} SPICE text ({module.name}), whose devices the check can't see"
            )
        for device in module.netlist.devices:
            yield items.device(path, device.name), device
        for instance in module.netlist.instances:
            yield from walk(modules[instance.module], (*path, instance.name))

    return walk(top, ())


def _class(
    classes: Mapping[str, signoff_pb2.ClassSizes], name: str, item: str
) -> signoff_pb2.ClassSizes:
    """The answer of class `name`, of device `item`. Raises a
    DeviceSizesError where the PDK's answer names no such class."""
    if name not in classes:
        raise DeviceSizesError(
            f"{item} is of class {name!r}, which the PDK's answer doesn't name"
        )
    return classes[name]


def _um(nm: int) -> str:
    return f"{nm / 1000:g} um"


def _um2(nm2: int) -> str:
    return f"{nm2 / 1e6:g} um^2"


def _mosfet(
    sizes: signoff_pb2.ClassSizes,
    cells: Mapping[str, model_bins_pb2.CellBins],
    m: circuit_pb2.Mosfet,
    item: str,
) -> str:
    """What of transistor `m`, `item`, its class, `sizes`, doesn't allow,
    by its cells' bins, `cells`; empty where it allows it all."""
    allowed = sizes.WhichOneof("allowed")
    if allowed == "sizes":
        return _passive(sizes, m.finger_width_nm, m.length_nm, "finger width")
    if allowed != "model_bins":
        return ""
    if m.cell not in cells:
        raise DeviceSizesError(
            f"{item}'s cell, {m.cell}, has no bins in the PDK's models"
        )
    bins = cells[m.cell]
    if model_bins.holds(bins, m.finger_width_nm, m.length_nm):
        return ""
    whole = _rectangle(bins.bins)
    held = (
        f"whose {len(bins.bins)} bins hold"
        if whole is not None
        else "of which the nearest holds"
    )
    near = whole or _nearest(bins.bins, m.finger_width_nm, m.length_nm)
    return (
        f"its fingers, {_um(m.finger_width_nm)} wide and {_um(m.length_nm)} long, "
        f"are in no bin of {m.cell}'s models, {held} fingers from "
        f"{_um(near.min_width_nm)} to {_um(near.max_width_nm)} wide and from "
        f"{_um(near.min_length_nm)} to {_um(near.max_length_nm)} long"
    )


def _rectangle(
    bins: Sequence[model_bins_pb2.ModelBin],
) -> model_bins_pb2.ModelBin | None:
    """The union of `bins`, where it is a rectangle, as a bin; None where it
    isn't: where some size between their least and their most is in no
    bin."""
    widths = sorted({b.min_width_nm for b in bins} | {b.max_width_nm + 1 for b in bins})
    lengths = sorted(
        {b.min_length_nm for b in bins} | {b.max_length_nm + 1 for b in bins}
    )
    # Each stretch between two ends holds the same bins throughout, so its
    # first size stands for it.
    for width in widths[:-1]:
        for length in lengths[:-1]:
            if not any(
                b.min_width_nm <= width <= b.max_width_nm
                and b.min_length_nm <= length <= b.max_length_nm
                for b in bins
            ):
                return None
    return model_bins_pb2.ModelBin(
        min_width_nm=widths[0],
        max_width_nm=widths[-1] - 1,
        min_length_nm=lengths[0],
        max_length_nm=lengths[-1] - 1,
    )


def _nearest(
    bins: Sequence[model_bins_pb2.ModelBin], width_nm: int, length_nm: int
) -> model_bins_pb2.ModelBin:
    """The bin of `bins` nearest a finger `width_nm` wide and `length_nm`
    long: the one that it falls short of by the fewest nanometres, its
    width's and its length's together, the first of those as near."""

    def short(b: model_bins_pb2.ModelBin) -> int:
        return max(0, b.min_width_nm - width_nm, width_nm - b.max_width_nm) + max(
            0, b.min_length_nm - length_nm, length_nm - b.max_length_nm
        )

    return min(bins, key=short)


def _passive(
    sizes: signoff_pb2.ClassSizes,
    width_nm: int,
    length_nm: int,
    width: str = "width",
) -> str:
    """What of a device `width_nm` wide and `length_nm` long its class,
    `sizes`, doesn't allow, each of its sizes that falls short, its area
    the two's product, with what the class allows, its width named
    `width`; empty where it allows it all."""
    if sizes.WhichOneof("allowed") != "sizes":
        return ""
    s = sizes.sizes
    name = sizes.device_class
    wrong: list[str] = []
    if s.widths_nm and width_nm not in s.widths_nm:
        allowed = ", ".join(_um(w) for w in s.widths_nm)
        wrong.append(
            f"its {width}, {_um(width_nm)}, isn't one that {name} allows, {allowed}"
        )
    for what, value, least, most, unit in (
        (width, width_nm, s.min_width_nm, s.max_width_nm, _um),
        ("length", length_nm, s.min_length_nm, s.max_length_nm, _um),
        ("area", width_nm * length_nm, s.min_area_nm2, s.max_area_nm2, _um2),
    ):
        if least and value < least:
            wrong.append(
                f"its {what}, {unit(value)}, is below the least that {name} "
                f"allows, {unit(least)}"
            )
        if most and value > most:
            wrong.append(
                f"its {what}, {unit(value)}, is above the most that {name} "
                f"allows, {unit(most)}"
            )
    return "; ".join(wrong)
