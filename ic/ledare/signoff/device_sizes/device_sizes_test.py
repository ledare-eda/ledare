"""Tests the device sizes' check of a block's circuit (device_sizes.py), on
circuits and answers made up for it and on each PDK's answer and models'
bins, and the sign-off report that the action writes with it
(signoff/main.py)."""

from __future__ import annotations

import unittest

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import inverter_case
from ic.ledare.layout.layout import Layout
from ic.ledare.pdk import model_bins, model_bins_pb2, pdk_pb2, signoff_pb2
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import signoff as signoff_lib
from ic.ledare.schematic import parts
from ic.ledare.schematic.parts import Part
from ic.ledare.schematic.schematic import Block, Netlist, ground, inp, out, supply
from ic.ledare.signoff import main
from ic.ledare.signoff.device_sizes import device_sizes

GF180 = pdk_lib.load("gf180mcuD")
SKY130 = pdk_lib.load("sky130A")
CORE = GF180.device_class("core")
PORTS = (inp("a"), out("y"), supply("vdd"), ground("vss"))
# The ports of the blocks made up of devices between them (`_block`).
BETWEEN = (out("y"), ground("vss"))


def _bin(w0: int, w1: int, l0: int, l1: int) -> model_bins_pb2.ModelBin:
    return model_bins_pb2.ModelBin(
        min_width_nm=w0, max_width_nm=w1, min_length_nm=l0, max_length_nm=l1
    )


# Bins of the tests' own for GF180MCU's core NMOS, which leave out the short
# and wide corner: fingers up to 2 um wide at every length, wider ones of
# 1 um and longer; its PMOS's model unbinned.
BINS = model_bins_pb2.ModelBins(
    cells=[
        model_bins_pb2.CellBins(
            cell=CORE.descriptor.nmos.cell,
            bins=[_bin(220, 2_000, 280, 10_000), _bin(220, 10_000, 1_000, 10_000)],
        ),
        model_bins_pb2.CellBins(cell=CORE.descriptor.pmos.cell, unbinned=True),
    ]
)


def _answer() -> signoff_pb2.DeviceSizes:
    """An answer of the tests' own for GF180MCU's classes: the core
    transistors by their models' bins, the thick-oxide ones unchecked, the
    1K resistor of one width and a length from 2 um, the MIM from 5 to
    30 um a side."""
    answer = signoff_pb2.DeviceSizes(source="the tests' sources")
    limits = answer.limits
    limits.mosfets.add(device_class="core", model_bins=True, source="the bins")
    limits.mosfets.add(
        device_class="thick_oxide", unchecked=pdk_pb2.Unchecked(reason="a test's")
    )
    resistor = limits.resistors.add(device_class="poly_high", source="a list")
    resistor.sizes.widths_nm.append(1_000)
    resistor.sizes.min_length_nm = 2_000
    limits.resistors.add(
        device_class="poly_p", unchecked=pdk_pb2.Unchecked(reason="a test's")
    )
    capacitor = limits.capacitors.add(device_class="mim", source="a generator")
    capacitor.sizes.min_width_nm = capacitor.sizes.min_length_nm = 5_000
    capacitor.sizes.max_width_nm = capacitor.sizes.max_length_nm = 30_000
    return answer


def _block(*devices: tuple[str, Part], name: str = "block") -> Block:
    """A block of `devices`, each between `y` and `vss`, a transistor's
    gate on `y`."""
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


def _found(
    block: Block,
    answer: signoff_pb2.DeviceSizes | None = None,
    bins: model_bins_pb2.ModelBins = BINS,
) -> dict[str, str]:
    """Each finding of `block`'s circuit, its item's context."""
    found = device_sizes.findings(block.package, answer or _answer(), bins)
    return {f.item: f.context for f in found}


class FindingsTest(unittest.TestCase):
    def test_a_transistor_within_its_bins_finds_nothing(self) -> None:
        for w, l in ((220, 280), (2_000, 10_000), (10_000, 1_000)):
            with self.subTest(w=w, l=l):
                self.assertEqual(_found(_block(("M1", CORE.nmos(w=w, l=l)))), {})

    def test_a_transistor_in_no_bin_falls_short(self) -> None:
        """A finding of a rule, by the device, with its class's source, no
        figure and no place; between the bins, as beyond them. As the bins'
        union is no rectangle, it names the nearest bin."""
        block = _block(("M1", CORE.nmos(w=5_000, l=500)))
        (finding,) = device_sizes.findings(block.package, _answer(), BINS)
        self.assertEqual(
            (finding.hazard, finding.item, finding.value, finding.limit),
            ("device_sizes", "M1", 0, 0),
        )
        self.assertEqual((finding.ratio, finding.unit), (0, ""))
        self.assertFalse(finding.HasField("x_um") or finding.HasField("y_um"))
        self.assertEqual((finding.source, finding.guideline), ("the bins", False))
        self.assertEqual(
            finding.context,
            "its fingers, 5 um wide and 0.5 um long, are in no bin of nfet_03v3's "
            "models, of which the nearest holds fingers from 0.22 um to 10 um wide "
            "and from 1 um to 10 um long",
        )
        self.assertEqual(
            list(_found(_block(("M2", CORE.nmos(w=1_000, l=20_000))))), ["M2"]
        )

    def test_bins_whose_union_is_a_rectangle_are_named_whole(self) -> None:
        """Bins that meet, and bins that overlap, are a rectangle, which a
        transistor beyond it is told."""
        for second in (_bin(220, 2_000, 1_001, 10_000), _bin(220, 2_000, 900, 10_000)):
            with self.subTest(second=str(second)):
                bins = model_bins_pb2.ModelBins(
                    cells=[
                        model_bins_pb2.CellBins(
                            cell=CORE.descriptor.nmos.cell,
                            bins=[_bin(220, 2_000, 280, 1_000), second],
                        )
                    ]
                )
                block = _block(("M1", CORE.nmos(w=3_000, l=500)))
                self.assertEqual(
                    _found(block, bins=bins),
                    {
                        "M1": "its fingers, 3 um wide and 0.5 um long, are in no "
                        "bin of nfet_03v3's models, whose 2 bins hold fingers from "
                        "0.22 um to 2 um wide and from 0.28 um to 10 um long"
                    },
                )

    def test_ideal_elements_have_no_class(self) -> None:
        """A testbench's ideal elements are of no class of the PDK's; a
        device of a kind that the check doesn't know is its error."""
        bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        bench.add("V1", parts.vsource(1.0), p="y", n="vss")
        bench.add("M1", CORE.nmos(w=1_000, l=500), d="y", g="y", s="vss", b="vss")
        block = bench.build("bench", BETWEEN)
        self.assertEqual(_found(block), {})
        package = circuit_pb2.Package()
        package.CopyFrom(block.package)
        (top,) = [m for m in package.modules if m.name == package.top]
        top.netlist.devices.add(name="Q1")
        with self.assertRaisesRegex(
            device_sizes.DeviceSizesError,
            "Q1 is a device of kind None, whose sizes the check doesn't know",
        ):
            device_sizes.findings(package, _answer(), BINS)

    def test_it_holds_each_finger_not_the_whole_width(self) -> None:
        """Four fingers, each 2 um wide, of 8 um in all, within the bin of
        short fingers."""
        block = _block(("M1", CORE.nmos(w=8_000, l=500, fingers=4)))
        self.assertEqual(_found(block), {})
        self.assertEqual(
            list(_found(_block(("M1", CORE.nmos(w=8_000, l=500, fingers=2))))),
            ["M1"],
        )

    def test_an_unbinned_model_and_an_unchecked_class_hold_nothing(self) -> None:
        thick = GF180.device_class("thick_oxide")
        block = _block(
            ("M1", CORE.pmos(w=100_000, l=100_000)),
            ("M2", thick.nmos(w=100_000, l=100_000)),
        )
        self.assertEqual(_found(block), {})

    def test_a_transistor_class_by_the_sizes_that_its_source_states(
        self,
    ) -> None:
        """Each finger's width, which it names so, and its length, against
        the sizes of a class that the answer gives by its source."""
        answer = _answer()
        (thick,) = [c for c in answer.limits.mosfets if c.device_class == "thick_oxide"]
        thick.ClearField("unchecked")
        thick.sizes.max_width_nm = 10_000
        thick.sizes.max_length_nm = 1_000
        device_class = GF180.device_class("thick_oxide")
        block = _block(
            ("M1", device_class.nmos(w=20_000, l=700, fingers=2)),
            ("M2", device_class.nmos(w=20_000, l=2_000)),
        )
        self.assertEqual(
            _found(block, answer),
            {
                "M2": "its finger width, 20 um, is above the most that thick_oxide "
                "allows, 10 um; its length, 2 um, is above the most that "
                "thick_oxide allows, 1 um"
            },
        )

    def test_a_passive_s_sizes_against_its_class_s(self) -> None:
        """Each of its sizes that its class doesn't allow, with what the
        class allows: a width that isn't one of its widths, a length below
        its least, and a capacitor above its most on both sides."""
        resistors = GF180.resistor_class("poly_high")
        mim = GF180.capacitor_class("mim")
        block = _block(
            ("R1", resistors.resistor(w=1_000, l=2_000)),
            ("R2", resistors.resistor(w=2_000, l=1_000)),
            ("C1", mim.capacitor(w=30_000, l=5_000)),
            ("C2", mim.capacitor(w=31_000, l=40_000)),
        )
        self.assertEqual(
            _found(block),
            {
                "R2": "its width, 2 um, isn't one that poly_high allows, 1 um; its "
                "length, 1 um, is below the least that poly_high allows, 2 um",
                "C2": "its width, 31 um, is above the most that mim allows, 30 um; "
                "its length, 40 um, is above the most that mim allows, 30 um",
            },
        )

    def test_a_capacitor_s_area_against_its_class_s(self) -> None:
        """Its width times its length, where its class states an area,
        whatever its sides: at its least and its most, and beyond the
        most."""
        answer = _answer()
        (mim,) = answer.limits.capacitors
        mim.sizes.Clear()
        mim.sizes.min_area_nm2 = 25_000_000
        mim.sizes.max_area_nm2 = 10_000_000_000
        capacitors = GF180.capacitor_class("mim")
        block = _block(
            ("C1", capacitors.capacitor(w=5_000, l=5_000)),
            ("C2", capacitors.capacitor(w=50_000, l=200_000)),
            ("C3", capacitors.capacitor(w=50_000, l=201_000)),
        )
        self.assertEqual(
            _found(block, answer),
            {
                "C3": "its area, 10050 um^2, is above the most that mim allows, "
                "10000 um^2"
            },
        )

    def test_a_placed_block_s_devices_by_their_paths(self) -> None:
        child = _block(("M1", CORE.nmos(w=5_000, l=500)), name="child")
        netlist = Netlist()
        netlist.add("X1", child, y="y", vss="vss")
        parent = netlist.build("parent", BETWEEN)
        netlist = Netlist()
        netlist.add("XP", parent, y="y", vss="vss")
        netlist.add("M1", CORE.nmos(w=5_000, l=500), d="y", g="y", s="vss", b="vss")
        grandparent = netlist.build("grandparent", BETWEEN)
        self.assertEqual(list(_found(grandparent)), ["M1", "XP/X1:M1"])

    def test_a_pdk_that_doesn_t_answer_by_its_classes_finds_nothing(self) -> None:
        block = _block(("M1", CORE.nmos(w=5_000, l=500)))
        unchecked = signoff_pb2.DeviceSizes(
            unchecked=pdk_pb2.Unchecked(reason="a test's")
        )
        self.assertEqual(_found(block, unchecked), {})

    def test_what_it_can_t_see_is_its_error(self) -> None:
        package = circuit_pb2.Package()
        package.CopyFrom(_block(("M1", CORE.nmos(w=1_000, l=500))).package)
        (top,) = [m for m in package.modules if m.name == package.top]
        top.external_spice.subckt = top.name
        with self.assertRaisesRegex(device_sizes.DeviceSizesError, "SPICE text"):
            device_sizes.findings(package, _answer(), BINS)
        answer = _answer()
        del answer.limits.capacitors[:]
        block = _block(("C1", GF180.capacitor_class("mim").capacitor(w=9_000, l=9_000)))
        with self.assertRaisesRegex(
            device_sizes.DeviceSizesError,
            "C1 is of class 'mim', which the PDK's answer doesn't name",
        ):
            _found(block, answer)
        with self.assertRaisesRegex(
            device_sizes.DeviceSizesError,
            "M1's cell, nfet_03v3, has no bins in the PDK's models",
        ):
            _found(
                _block(("M1", CORE.nmos(w=1_000, l=500))),
                bins=model_bins_pb2.ModelBins(),
            )


def _resized(block: Block, **sizes: int) -> circuit_pb2.Package:
    """The circuit of `block`, of one passive, with its `width_nm` or its
    `length_nm`, `sizes`, set by hand, as its class's constructor refuses
    them."""
    package = circuit_pb2.Package()
    package.CopyFrom(block.package)
    (top,) = [m for m in package.modules if m.name == package.top]
    (device,) = top.netlist.devices
    kind = device.WhichOneof("kind")
    assert kind in ("pdk_capacitor", "pdk_resistor", "pdk_diode"), kind
    passive = getattr(device, kind)
    for field, value in sizes.items():
        setattr(passive, field, value)
    return package


class PdkTest(unittest.TestCase):
    """Each PDK's answer, with the bins of its models: what the DRC review
    found that Ledare would draw, a sky130A MiM larger than SkyWater's
    Magic generator allows; gf180mcuD's MIM by the area that its manual
    publishes, and its resistors' least length, which only their generator
    states; and each class's devices just beyond their sizes."""

    def _found(
        self, pdk: pdk_lib.Pdk, circuit: Block | circuit_pb2.Package
    ) -> dict[str, str]:
        answer = signoff_lib.load(pdk).device_sizes
        package = circuit.package if isinstance(circuit, Block) else circuit
        return {
            f.item: f.context
            for f in device_sizes.findings(package, answer, model_bins.load(pdk.name))
        }

    def test_a_sky130a_mim_from_2_to_30_um_a_side(self) -> None:
        """Its generator's sizes, as capm.1 and capm.12 give no figure: the
        least and the most pass, and a side a grid step beyond either
        doesn't."""
        mim = SKY130.capacitor_class("mim")
        least = _block(("C1", mim.capacitor(w=2_000, l=2_000)))
        most = _block(("C1", mim.capacitor(w=30_000, l=30_000)))
        self.assertEqual(self._found(SKY130, least), {})
        self.assertEqual(self._found(SKY130, most), {})
        self.assertEqual(
            self._found(SKY130, _resized(least, width_nm=1_995)),
            {"C1": "its width, 1.995 um, is below the least that mim allows, 2 um"},
        )
        self.assertEqual(
            self._found(SKY130, _resized(most, length_nm=30_005)),
            {"C1": "its length, 30.005 um, is above the most that mim allows, 30 um"},
        )
        self.assertEqual(
            self._found(SKY130, _block(("C1", mim.capacitor(w=40_000, l=40_000)))),
            {
                "C1": "its width, 40 um, is above the most that mim allows, 30 um; "
                "its length, 40 um, is above the most that mim allows, 30 um"
            },
        )

    def test_a_gf180mcud_mim_by_its_area(self) -> None:
        """MIMTM.8a's and 8b's areas, 25 to 10000 um^2, whatever its
        sides: one of 50 by 200 um passes, which its generator would clamp
        to 100 um a side, as does one of 4 by 6.25 um; one a grid step
        longer than 100 um square, and one a grid step shorter than
        6.25 um, don't."""
        mim = GF180.capacitor_class("mim")
        least = _block(("C1", mim.capacitor(w=5_000, l=5_000)))
        self.assertEqual(self._found(GF180, least), {})
        self.assertEqual(
            self._found(GF180, _block(("C1", mim.capacitor(w=50_000, l=200_000)))),
            {},
        )
        self.assertEqual(
            self._found(GF180, _resized(least, width_nm=4_000, length_nm=6_250)), {}
        )
        self.assertEqual(
            self._found(GF180, _block(("C1", mim.capacitor(w=100_000, l=100_005)))),
            {
                "C1": "its area, 10000.5 um^2, is above the most that mim allows, "
                "10000 um^2"
            },
        )
        self.assertEqual(
            self._found(GF180, _resized(least, width_nm=4_000, length_nm=6_245)),
            {"C1": "its area, 24.98 um^2, is below the least that mim allows, 25 um^2"},
        )

    def test_a_gf180mcud_resistor_from_its_generator_s_least_length(self) -> None:
        """Each class's least width, PRES.1's and HRES.2's, and its least
        length, its generator's, 1 um, as the manual gives none: a
        resistor at both passes, and one a grid step narrower or shorter,
        which the class's constructor refuses too, doesn't."""
        for name, width in (("poly_p", 800), ("poly_high", 1_000)):
            resistors = GF180.resistor_class(name)
            with self.subTest(device_class=name):
                least = _block(("R1", resistors.resistor(l=1_000)))
                self.assertEqual(self._found(GF180, least), {})
                with self.assertRaises(pdk_lib.PdkError):
                    resistors.resistor(l=995)
                self.assertEqual(
                    self._found(GF180, _resized(least, length_nm=995)),
                    {
                        "R1": "its length, 0.995 um, is below the least that "
                        f"{name} allows, 1 um"
                    },
                )
                narrower = width - GF180.grid_nm
                self.assertEqual(
                    self._found(GF180, _resized(least, width_nm=narrower)),
                    {
                        "R1": f"its width, {narrower / 1000:g} um, is below the "
                        f"least that {name} allows, {width / 1000:g} um"
                    },
                )

    def test_each_pdk_s_diodes_from_their_least(self) -> None:
        """A diode of each class at its least sides passes, and one a grid
        step narrower, which the class's constructor refuses too, doesn't
        where its source states a width: on sky130A, its generator's 0.45
        um; on gf180mcuD, DF.9's COMP area, 0.2025 um^2, and its PCells'
        0.36 um sides."""
        for pdk, short in (
            (SKY130, "its width, 0.445 um, is below the least that {} allows, 0.45 um"),
            (
                GF180,
                "its area, 0.20025 um^2, is below the least that {} allows, "
                "0.2025 um^2",
            ),
        ):
            for c in pdk.descriptor.diode_classes:
                with self.subTest(pdk=pdk.name, device_class=c.name):
                    diodes = pdk.diode_class(c.name)
                    least = _block(
                        ("D1", diodes.diode(w=c.min_width_nm, l=c.min_length_nm))
                    )
                    self.assertEqual(self._found(pdk, least), {})
                    with self.assertRaises(pdk_lib.PdkError):
                        diodes.diode(w=c.min_width_nm - 5, l=c.min_length_nm)
                    self.assertEqual(
                        self._found(pdk, _resized(least, width_nm=c.min_width_nm - 5)),
                        {"D1": short.format(c.name)},
                    )

    def test_each_pdk_s_transistors_by_their_bins(self) -> None:
        """A transistor at its class's least sizes is within its bins, and
        one longer than the longest is in none, of every class and
        polarity."""
        for pdk in (GF180, SKY130):
            bins = {c.cell: c for c in model_bins.load(pdk.name).cells}
            for c in pdk.descriptor.device_classes:
                device_class = pdk.device_class(c.name)
                for make, cell in (
                    (device_class.nmos, c.nmos),
                    (device_class.pmos, c.pmos),
                ):
                    longest = max(b.max_length_nm for b in bins[cell.cell].bins)
                    longer = longest - longest % pdk.grid_nm + pdk.grid_nm
                    least = make(w=cell.min_finger_width_nm, l=cell.min_length_nm)
                    beyond = make(w=cell.min_finger_width_nm, l=longer)
                    with self.subTest(pdk=pdk.name, cell=cell.cell):
                        self.assertEqual(self._found(pdk, _block(("M1", least))), {})
                        (context,) = self._found(pdk, _block(("M1", beyond))).values()
                        # Each PDK's bins are a rectangle.
                        narrowest = min(b.min_width_nm for b in bins[cell.cell].bins)
                        self.assertIn(
                            f"bins hold fingers from {narrowest / 1000:g} um", context
                        )

    def test_a_sky130a_resistor_of_another_width(self) -> None:
        """res_high_po_0p35's 0.35 um alone, which the class's constructor
        holds too, so the circuit's device is changed by hand."""
        block = _block(("R1", SKY130.resistor_class("poly_high").resistor(l=5_000)))
        self.assertEqual(self._found(SKY130, block), {})
        self.assertEqual(
            self._found(SKY130, _resized(block, width_nm=690)),
            {"R1": "its width, 0.69 um, isn't one that poly_high allows, 0.35 um"},
        )


class ReportTest(unittest.TestCase):
    """The sign-off report that the action writes (`main.measure`), of the
    inverter of Ledare's layout tests drawn on gf180mcuD."""

    def test_it_checks_the_circuit_s_devices(self) -> None:
        netlist = Netlist()
        netlist.add("MP", CORE.pmos(w=1_000, l=280), d="y", g="a", s="vdd", b="vdd")
        netlist.add("MN", CORE.nmos(w=1_000, l=280), d="y", g="a", s="vss", b="vss")
        block = netlist.build("inverter", PORTS)
        layout = Layout(block, GF180)
        inverter_case.draw_inverter(layout)
        cells = layout.finish().library(GF180.name)
        report = main.measure(cells, block.package, GF180)
        self.assertIn("device_sizes", report.checked)
        self.assertEqual([f for f in report.findings if f.hazard == "device_sizes"], [])
        # The circuit's NMOS made longer than its models' bins, which the
        # cell doesn't see.
        package = circuit_pb2.Package()
        package.CopyFrom(block.package)
        (top,) = [m for m in package.modules if m.name == package.top]
        (mn,) = [d for d in top.netlist.devices if d.name == "MN"]
        mn.mosfet.length_nm = 60_000
        report = main.measure(cells, package, GF180)
        self.assertEqual(
            [f.item for f in report.findings if f.hazard == "device_sizes"], ["MN"]
        )
        self.assertEqual(
            main.measure(cells, package, GF180, bins=BINS).findings[-1].item, "MN"
        )
        self.assertEqual(report.findings[-1].hazard, "device_sizes")

    def test_an_error_keeps_it_from_the_checked(self) -> None:
        netlist = Netlist()
        netlist.add("MP", CORE.pmos(w=1_000, l=280), d="y", g="a", s="vdd", b="vdd")
        netlist.add("MN", CORE.nmos(w=1_000, l=280), d="y", g="a", s="vss", b="vss")
        block = netlist.build("inverter", PORTS)
        layout = Layout(block, GF180)
        inverter_case.draw_inverter(layout)
        cells = layout.finish().library(GF180.name)
        report = main.measure(
            cells, block.package, GF180, bins=model_bins_pb2.ModelBins()
        )
        self.assertNotIn("device_sizes", report.checked)
        self.assertEqual(
            [(e.hazard, e.reason) for e in report.errors],
            [("device_sizes", "MN's cell, nfet_03v3, has no bins in the PDK's models")],
        )


if __name__ == "__main__":
    unittest.main()
