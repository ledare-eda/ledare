# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The device sizes' fixtures (fixture_files.py), circuits that its tests
read, built by the schematic API, each on the PDK of its name, and the
inverter of the sign-off tests' diagram drawn on gf180mcuD, whose reports
the program writes.

A circuit is a block of devices between `y` and `vss`, a transistor's gate
on `y` (`_block`), named by its devices, their classes and their sizes in
nm: `nmos_<w>_<l>`, `mim_<w>_<l>` and so on, a device a passive's
constructor refuses changed by hand after it (`_w<w>`, `_l<l>`). The PDKs'
classes are each a device of one block of the PDK: `diodes_least`, a diode
of each class at its least sides, and `diodes_narrow`, each a grid step
narrower; `transistors_least`, a transistor of each class and polarity at
its least sizes, and `transistors_beyond`, each a grid step longer than its
cell's longest bin; each device named by its class.

The inverter's reports: by the PDK's answer and its models' bins
(`inverter`); with its NMOS made longer than its models' bins, which the
cell doesn't see (`inverter_long`), by the PDK's bins and by `BINS`
(`inverter_long_bins`); and by no bins (`inverter_unbinned`).
"""

from __future__ import annotations

import dataclasses
from collections.abc import Callable, Sequence

from ledare.circuit import circuit_pb2
from ledare.pdk import model_bins, model_bins_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic import parts
from ledare.schematic.parts import Part
from ledare.schematic.schematic import Block, Netlist, ground, inp, out, supply
from ledare.signoff import fixture_files, placed_rows
from ledare.signoff.fixture_files import Fixture

PORTS = (inp("a"), out("y"), supply("vdd"), ground("vss"))
# The ports of the blocks made up of devices between them (`_block`).
BETWEEN = (out("y"), ground("vss"))


def _bin(w0: int, w1: int, l0: int, l1: int) -> model_bins_pb2.ModelBin:
    return model_bins_pb2.ModelBin(
        min_width_nm=w0, max_width_nm=w1, min_length_nm=l0, max_length_nm=l1
    )


def _bins() -> model_bins_pb2.ModelBins:
    """Bins of the tests' own for GF180MCU's core NMOS, which leave out the
    short and wide corner: fingers up to 2 um wide at every length, wider
    ones of 1 um and longer; its PMOS's model unbinned. The Rust tests give
    them as data too."""
    core = pdk_testing.load("gf180mcuD").device_class("core")
    return model_bins_pb2.ModelBins(
        cells=[
            model_bins_pb2.CellBins(
                cell=core.descriptor.nmos.cell,
                bins=[_bin(220, 2_000, 280, 10_000), _bin(220, 10_000, 1_000, 10_000)],
            ),
            model_bins_pb2.CellBins(cell=core.descriptor.pmos.cell, unbinned=True),
        ]
    )


def _block(*devices: tuple[str, Part], name: str = "block") -> Block:
    """A block of `devices`, each between `y` and `vss`, a transistor's gate
    on `y`."""
    netlist = Netlist()
    for device_name, part in devices:
        if device_name.startswith("M"):
            netlist.add(device_name, part, d="y", g="y", s="vss", b="vss")
        elif device_name.startswith("R"):
            netlist.add(device_name, part, a="y", b="vss", body="vss")
        elif device_name.startswith("D"):
            netlist.add(device_name, part, a="vss", c="y")
        else:
            netlist.add(device_name, part, a="y", b="vss")
    return netlist.build(name, BETWEEN)


Devices = Callable[[pdk_lib.Pdk], Sequence[tuple[str, Part]]]


def _resized(package: circuit_pb2.Package, **sizes: int) -> circuit_pb2.Package:
    """`package`, its top's passives each with its `width_nm` or its
    `length_nm`, `sizes`, set by hand, as its class's constructor refuses
    them."""
    changed = circuit_pb2.Package()
    changed.CopyFrom(package)
    (top,) = [m for m in changed.modules if m.name == changed.top]
    for device in top.netlist.devices:
        kind = device.WhichOneof("kind")
        assert kind in ("pdk_capacitor", "pdk_resistor", "pdk_diode"), kind
        passive = getattr(device, kind)
        for field, value in sizes.items():
            setattr(passive, field, value)
    return changed


def _of(devices: Devices, **sizes: int) -> fixture_files.Case:
    """The block of `devices` on the case's PDK, each passive resized to
    `sizes` where they are given."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        package = _block(*devices(pdk)).package
        if sizes:
            package = _resized(package, **sizes)
        return Fixture(None, package, pdk)

    return case


def _nmos(w: int, l: int, fingers: int = 1, name: str = "M1") -> Devices:
    return lambda pdk: [
        (name, pdk.device_class("core").nmos(w=w, l=l, fingers=fingers))
    ]


def _mim(w: int, l: int) -> Devices:
    return lambda pdk: [("C1", pdk.capacitor_class("mim").capacitor(w=w, l=l))]


def _bench(unknown: bool) -> fixture_files.Case:
    """A testbench of an ideal source and an NMOS; with a device of no kind,
    Q1, where `unknown`."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        bench.add("V1", parts.vsource(1.0), p="y", n="vss")
        core = pdk.device_class("core")
        bench.add("M1", core.nmos(w=1_000, l=500), d="y", g="y", s="vss", b="vss")
        package = circuit_pb2.Package()
        package.CopyFrom(bench.build("bench", BETWEEN).package)
        if unknown:
            (top,) = [m for m in package.modules if m.name == package.top]
            top.netlist.devices.add(name="Q1")
        return Fixture(None, package, pdk)

    return case


def _grandparent(name: str) -> Fixture:
    """A child's NMOS in no bin, placed in a parent, placed in a block of an
    NMOS of its own as large."""
    pdk = pdk_testing.load(name)
    core = pdk.device_class("core")
    child = _block(("M1", core.nmos(w=5_000, l=500)), name="child")
    netlist = Netlist()
    netlist.add("X1", child, y="y", vss="vss")
    parent = netlist.build("parent", BETWEEN)
    netlist = Netlist()
    netlist.add("XP", parent, y="y", vss="vss")
    netlist.add("M1", core.nmos(w=5_000, l=500), d="y", g="y", s="vss", b="vss")
    return Fixture(None, netlist.build("grandparent", BETWEEN).package, pdk)


def _spice(name: str) -> Fixture:
    """A block of SPICE text."""
    pdk = pdk_testing.load(name)
    package = circuit_pb2.Package()
    core = pdk.device_class("core")
    package.CopyFrom(_block(("M1", core.nmos(w=1_000, l=500))).package)
    (top,) = [m for m in package.modules if m.name == package.top]
    top.external_spice.subckt = top.name
    return Fixture(None, package, pdk)


def _resistor(device_class: str, l: int) -> Devices:
    return lambda pdk: [("R1", pdk.resistor_class(device_class).resistor(l=l))]


def _diodes(pdk: pdk_lib.Pdk) -> list[tuple[str, Part]]:
    """A diode of each of the PDK's classes at its least sides, named by its
    class."""
    return [
        (
            f"D_{c.name}",
            pdk.diode_class(c.name).diode(w=c.min_width_nm, l=c.min_length_nm),
        )
        for c in pdk.descriptor.diode_classes
    ]


def _narrow_diodes(name: str) -> Fixture:
    """`diodes_least` with each diode a grid step narrower, as each class's
    constructor refuses it."""
    pdk = pdk_testing.load(name)
    package = circuit_pb2.Package()
    package.CopyFrom(_block(*_diodes(pdk)).package)
    (top,) = [m for m in package.modules if m.name == package.top]
    least = {c.name: c.min_width_nm for c in pdk.descriptor.diode_classes}
    for device in top.netlist.devices:
        device.pdk_diode.width_nm = least[device.name.removeprefix("D_")] - 5
    return Fixture(None, package, pdk)


def _transistors(beyond: bool) -> Devices:
    """A transistor of each of the PDK's classes and polarities at its least
    sizes, or a grid step longer than its cell's longest bin where
    `beyond`, named by its class and polarity."""

    def devices(pdk: pdk_lib.Pdk) -> list[tuple[str, Part]]:
        bins = {c.cell: c for c in model_bins.load(pdk).cells}
        found: list[tuple[str, Part]] = []
        for c in pdk.descriptor.device_classes:
            device_class = pdk.device_class(c.name)
            for polarity, make, cell in (
                ("n", device_class.nmos, c.nmos),
                ("p", device_class.pmos, c.pmos),
            ):
                length = cell.min_length_nm
                if beyond:
                    longest = max(b.max_length_nm for b in bins[cell.cell].bins)
                    length = longest - longest % pdk.grid_nm + pdk.grid_nm
                found.append(
                    (
                        f"M_{c.name}_{polarity}",
                        make(w=cell.min_finger_width_nm, l=length),
                    )
                )
        return found

    return devices


def _inverter(pdk: pdk_lib.Pdk) -> tuple[Block, Fixture]:
    """The inverter of the sign-off tests' diagram, drawn on `pdk`."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add("MP", core.pmos(w=1_000, l=280), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=1_000, l=280), d="y", g="a", s="vss", b="vss")
    block = netlist.build("inverter", PORTS)
    cells = placed_rows.of_block(block, "inverter.stk", pdk).library(pdk.name)
    return block, Fixture(cells, block.package, pdk)


def _inverter_case(name: str) -> Fixture:
    return _inverter(pdk_testing.load(name))[1]


def _long(bins: model_bins_pb2.ModelBins | None) -> fixture_files.Case:
    """The inverter with its NMOS made longer than its models' bins, which
    the cell doesn't see, by `bins`, the PDK's where None."""

    def case(name: str) -> Fixture:
        block, fixture = _inverter(pdk_testing.load(name))
        package = circuit_pb2.Package()
        package.CopyFrom(block.package)
        (top,) = [m for m in package.modules if m.name == package.top]
        (mn,) = [d for d in top.netlist.devices if d.name == "MN"]
        mn.mosfet.length_nm = 60_000
        return dataclasses.replace(fixture, circuit=package, bins=bins)

    return case


def _unbinned(name: str) -> Fixture:
    """The inverter by no bins."""
    return dataclasses.replace(
        _inverter(pdk_testing.load(name))[1], bins=model_bins_pb2.ModelBins()
    )


def _cases() -> dict[str, fixture_files.Case]:
    thick = lambda pdk: pdk.device_class("thick_oxide")  # noqa: E731
    high = lambda pdk: pdk.resistor_class("poly_high")  # noqa: E731
    mim = lambda pdk: pdk.capacitor_class("mim")  # noqa: E731
    return {
        "nmos_220_280": _of(_nmos(220, 280)),
        "nmos_2000_10000": _of(_nmos(2_000, 10_000)),
        "nmos_10000_1000": _of(_nmos(10_000, 1_000)),
        "nmos_5000_500": _of(_nmos(5_000, 500)),
        "nmos_3000_500": _of(_nmos(3_000, 500)),
        "nmos_1000_500": _of(_nmos(1_000, 500)),
        "m2_1000_20000": _of(_nmos(1_000, 20_000, name="M2")),
        "nmos_8000_500_f4": _of(_nmos(8_000, 500, fingers=4)),
        "nmos_8000_500_f2": _of(_nmos(8_000, 500, fingers=2)),
        "bench": _bench(unknown=False),
        "bench_q1": _bench(unknown=True),
        "unbinned": _of(
            lambda pdk: [
                ("M1", pdk.device_class("core").pmos(w=100_000, l=100_000)),
                ("M2", thick(pdk).nmos(w=100_000, l=100_000)),
            ]
        ),
        "thick": _of(
            lambda pdk: [
                ("M1", thick(pdk).nmos(w=20_000, l=700, fingers=2)),
                ("M2", thick(pdk).nmos(w=20_000, l=2_000)),
            ]
        ),
        "passives": _of(
            lambda pdk: [
                ("R1", high(pdk).resistor(w=1_000, l=2_000)),
                ("R2", high(pdk).resistor(w=2_000, l=1_000)),
                ("C1", mim(pdk).capacitor(w=30_000, l=5_000)),
                ("C2", mim(pdk).capacitor(w=31_000, l=40_000)),
            ]
        ),
        "mim_areas": _of(
            lambda pdk: [
                ("C1", mim(pdk).capacitor(w=5_000, l=5_000)),
                ("C2", mim(pdk).capacitor(w=50_000, l=200_000)),
                ("C3", mim(pdk).capacitor(w=50_000, l=201_000)),
            ]
        ),
        "grandparent": _grandparent,
        "spice": _spice,
        "mim_9000_9000": _of(_mim(9_000, 9_000)),
        "mim_2000_2000": _of(_mim(2_000, 2_000)),
        "mim_2000_2000_w1995": _of(_mim(2_000, 2_000), width_nm=1_995),
        "mim_30000_30000": _of(_mim(30_000, 30_000)),
        "mim_30000_30000_l30005": _of(_mim(30_000, 30_000), length_nm=30_005),
        "mim_40000_40000": _of(_mim(40_000, 40_000)),
        "mim_5000_5000": _of(_mim(5_000, 5_000)),
        "mim_50000_200000": _of(_mim(50_000, 200_000)),
        "mim_5000_5000_w4000_l6250": _of(
            _mim(5_000, 5_000), width_nm=4_000, length_nm=6_250
        ),
        "mim_5000_5000_w4000_l6245": _of(
            _mim(5_000, 5_000), width_nm=4_000, length_nm=6_245
        ),
        "mim_100000_100005": _of(_mim(100_000, 100_005)),
        "poly_p_1000": _of(_resistor("poly_p", 1_000)),
        "poly_p_1000_l995": _of(_resistor("poly_p", 1_000), length_nm=995),
        "poly_p_1000_w795": _of(_resistor("poly_p", 1_000), width_nm=795),
        "poly_high_1000": _of(_resistor("poly_high", 1_000)),
        "poly_high_1000_l995": _of(_resistor("poly_high", 1_000), length_nm=995),
        "poly_high_1000_w995": _of(_resistor("poly_high", 1_000), width_nm=995),
        "poly_high_5000": _of(_resistor("poly_high", 5_000)),
        "poly_high_5000_w690": _of(_resistor("poly_high", 5_000), width_nm=690),
        "diodes_least": _of(_diodes),
        "diodes_narrow": _narrow_diodes,
        "transistors_least": _of(_transistors(beyond=False)),
        "transistors_beyond": _of(_transistors(beyond=True)),
        "inverter": _inverter_case,
        "inverter_long": _long(None),
        "inverter_long_bins": _long(_bins()),
        "inverter_unbinned": _unbinned,
    }


CASES = _cases()


if __name__ == "__main__":
    fixture_files.main(CASES)
