"""Tests Ledare's estimate of a finger's stress (ic/ledare/sim/stress.py)
against BSIM4's own, which sky130A's cards have: a core finger simulated
with SKY130's cards at a diffusion length moves, against another length,
as stress.py moves the same finger without its lengths, the cards then at
their reference, by the coefficients that gf180mcuD's estimate takes from
SKY130's core classes, against that other length as its reference: its
threshold by a source at its gate and its mobility by its multiplier. So
a form, a unit or a coefficient wrong by any factor fails, where
conformance_test.py's holds only the directions.

It is a regression test of tools/ngspice/bsim4_mulu0_stress.patch too:
without it, ngspice dropped BSIM4's stress from the mobility, setting it
back to the unstressed one times the instance's `mulu0`, so the cards
moved a finger by the threshold's term alone, by up to half as much again
less than the estimate (tools/ngspice/README.md, "Patches").

The two differ by what the estimate leaves out, KVSAT's factor on the
saturation velocity, which the bias, the linear region near threshold on
a finger 1 um long, keeps small, and by their base: the cards' fingers
move from the other length, the estimate's from the cards' own reference.
SKY130's core cards set XL, XW, STK2, STETA0, LKU0 and LKVTH0 to 0, so
BSIM4's form is the estimate's otherwise."""

from __future__ import annotations

import unittest
from dataclasses import replace

from ic.ledare.circuit import circuit_pb2
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2, stress_estimates
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import Block, Netlist, ground
from ic.ledare.sim import stress
from ic.ledare.sim.gradient import Polarity
from ic.ledare.spec.conditions import Condition, nominal

# The other length, the estimate's reference here, and the lengths that
# move a finger against it, a short one and a long one, in nm.
_REFERENCE_NM = 3000
_LENGTHS_NM = (270, 20_000)
# The finger's length, in nm, and the bias: the gate this share of the
# supply from the source, the drain 50 mV from it, in the linear region
# and near threshold, where the saturation velocity hardly counts.
_LENGTH_NM = 1000
_GATE = 0.45
_DRAIN_V = 0.05


def _current(
    condition: Condition,
    pdk: pdk_lib.Pdk,
    polarity: Polarity,
    sa_nm: int,
    cells: dict[str, tuple[Polarity, stress.Coefficients]] | None = None,
) -> float:
    """The drain current of a core finger of `polarity`, 4 times its
    class's least width wide and 1 um long (`_LENGTH_NM`), its sa and sb
    `sa_nm`, or none where 0; where `cells` gives its estimate, shifted by
    it from those lengths and then simulated without them, the cards at
    their reference."""
    core = pdk.device_class("core")
    simulation = pdk.descriptor.simulation
    unit = 1e-9 / simulation.length_unit_m
    cell = getattr(core.descriptor, polarity).cell
    w, l = 4 * core.min_width_nm * unit, _LENGTH_NM * unit
    lengths = f" sa={sa_nm * unit:.6g} sb={sa_nm * unit:.6g}" if sa_nm else ""
    prefix = "M" if simulation.mosfet_form == pdk_pb2.Simulation.MODEL else "X"
    spice = (
        ".subckt finger d g s b\n"
        f"{prefix}0 d g s b {cell} w={w:.6g} l={l:.6g}{lengths}\n"
        ".ends\n"
    )
    if cells is not None:
        shifted = stress.stressed("finger", spice, cells, simulation.length_unit_m)
        spice = (
            "\n".join(
                " ".join(
                    word for word in line.split() if not word.startswith(("sa=", "sb="))
                )
                for line in shifted.splitlines()
            )
            + "\n"
        )
    module = circuit_pb2.Module(
        name="finger",
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=[
            circuit_pb2.Port(name=name, direction=circuit_pb2.Port.INOUT)
            for name in "dgsb"
        ],
        external_spice=circuit_pb2.ExternalSpice(subckt="finger", spice=spice),
    )
    finger = Block(circuit_pb2.Package(top="finger", modules=[module]))
    vdd = condition.vdd
    nmos = polarity == "nmos"
    rail = "gnd" if nmos else "vdd"
    bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    bench.add("VDD", parts.vsource(vdd), p="vdd", n="gnd")
    bench.add(
        "VG", parts.vsource(_GATE * vdd if nmos else vdd - _GATE * vdd), p="g", n="gnd"
    )
    bench.add("VD", parts.vsource(_DRAIN_V if nmos else vdd - _DRAIN_V), p="d", n="gnd")
    bench.add("DUT", finger, d="d", g="g", s=rail, b=rail)
    result = condition._simulator.op(bench.build("stress", [ground("gnd")]))
    return abs(result.scalar_i("VD"))


class StressBsim4Test(unittest.TestCase):
    def test_the_estimate_moves_a_finger_as_bsim4_does(self) -> None:
        native = pdk_lib.load("sky130A")
        self.assertTrue(native.descriptor.simulation.diffusion_stress)
        estimated = pdk_lib.load("gf180mcuD")
        (estimate,) = stress_estimates.load(estimated)
        (condition,) = nominal.resolve(native)
        for polarity in ("nmos", "pmos"):
            (entry,) = [
                c
                for c in estimate.stress.classes
                if c.device_class == "core" and c.polarity == polarity
            ]
            cell = getattr(native.device_class("core").descriptor, polarity).cell
            cells: dict[str, tuple[Polarity, stress.Coefficients]] = {
                cell: (
                    polarity,
                    stress.Coefficients(
                        kvth0=entry.kvth0_v_m,
                        ku0=entry.ku0_m,
                        wkvth0=entry.wkvth0_m,
                        wku0=entry.wku0_m,
                        reference=_REFERENCE_NM * 1e-9,
                    ),
                )
            }
            vth_only = {c: (p, replace(k, ku0=0.0)) for c, (p, k) in cells.items()}
            plain = _current(condition, native, polarity, 0)
            reference = _current(condition, native, polarity, _REFERENCE_NM)
            for sa_nm in _LENGTHS_NM:
                with self.subTest(polarity=polarity, sa_nm=sa_nm):
                    models = _current(condition, native, polarity, sa_nm) / reference
                    whole = _current(condition, native, polarity, sa_nm, cells) / plain
                    threshold = (
                        _current(condition, native, polarity, sa_nm, vth_only) / plain
                    )
                    print(
                        f"{polarity} SA {sa_nm} nm against {_REFERENCE_NM} nm: "
                        f"SKY130's cards {models - 1:+.4%}, the estimate "
                        f"{whole - 1:+.4%}, its threshold's term alone "
                        f"{threshold - 1:+.4%}"
                    )
                    self.assertGreater(abs(models - 1), 0.02)
                    self.assertAlmostEqual(
                        whole - 1, models - 1, delta=0.02 * abs(models - 1)
                    )
                    # The multiplier is BSIM4's mobility factor.
                    (_, coefficients) = cells[cell]
                    w = 4 * native.device_class("core").min_width_nm * 1e-9
                    _, mobility = stress.shift(
                        coefficients,
                        w,
                        _LENGTH_NM * 1e-9,
                        sa_nm * 1e-9,
                        sa_nm * 1e-9,
                    )
                    self.assertAlmostEqual(whole / threshold, mobility, delta=1e-4)


if __name__ == "__main__":
    unittest.main()
