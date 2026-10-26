"""Tests of the copy of a PDK's models that takes its mismatch from each
instance."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from ic.ledare.pdk.mismatch_models import MismatchModelsError, copy, transform

# As SKY130 declares a MOSFET: its parameters on the .param line after the
# .subckt line, and the mismatch in each bin's model card.
_SKY130 = """\
.subckt  cell d g s b
+
.param  l = 1 w = 1 mult = 1
mcell d g s b cell__model l = {l} w = {w}
.model cell__model.0 nmos
+ vth0 = {0.5+MC_MM_SWITCH*AGAUSS(0,1.0,1)*(0.003/sqrt(l*w*mult))} lvth0 = 1e-9
+ toxe = {4e-09+MC_MM_SWITCH*AGAUSS(0,1.0,1)*(4e-09*(0.003/sqrt(l*w*mult)))}
.model cell__model.1 nmos
+ vth0 = {0.6+MC_MM_SWITCH*AGAUSS(0,1.0,1)*(0.003/sqrt(l*w*mult))}
+ toxe = {4e-09+MC_MM_SWITCH*AGAUSS(0,1.0,1)*(4e-09*(0.003/sqrt(l*w*mult)))}
.ends
.subckt other a b
.param r = 'agauss(1,2,3)'
.ends
"""

# As GF180MCU declares one: its parameters on the .subckt line, and the
# mismatch drawn into parameters of its own.
_GF180 = """\
.subckt cell d g s b w=1e-5 l=2.8e-7 par=1
.param var_k='0.7*1e-06/sqrt(l*w)'
.param mis_k='agauss(0,var_k,1)'
.param mis_vth=agauss(0,var_vth,1)
m0 d g s b cell delvto='mis_vth*sw_stat_mismatch' mulu0='1-mis_k*sw_stat_mismatch'
.ends cell
"""


class TransformTest(unittest.TestCase):
    def test_sky130_cells_take_each_bins_values_from_the_instance(self) -> None:
        text, defined = transform(_SKY130, {"cell": ["toxe", "vth0"]})
        self.assertEqual(defined, {"cell": {"toxe", "vth0"}})
        self.assertIn(".param  l = 1 w = 1 mult = 1 mm_toxe=0 mm_vth0=0", text)
        self.assertEqual(text.count("((0)+(1.0)/(1)*mm_vth0)"), 2)
        self.assertEqual(text.count("((0)+(1.0)/(1)*mm_toxe)"), 2)
        self.assertIn(
            "+ vth0 = {0.5+MC_MM_SWITCH*((0)+(1.0)/(1)*mm_vth0)"
            "*(0.003/sqrt(l*w*mult))} lvth0 = 1e-9",
            text,
        )
        # A cell that isn't listed is as it was.
        self.assertIn(".param r = 'agauss(1,2,3)'", text)

    def test_gf180_cells_declare_them_on_the_subckt_line(self) -> None:
        text, _ = transform(_GF180, {"cell": ["mis_k", "mis_vth"]})
        self.assertIn(".subckt cell d g s b w=1e-5 l=2.8e-7 par=1 mm_mis_k=0", text)
        self.assertIn(".param mis_k='((0)+(var_k)/(1)*mm_mis_k)'", text)
        self.assertIn(".param mis_vth=((0)+(var_vth)/(1)*mm_mis_vth)", text)
        self.assertNotIn("agauss", text)

    def test_a_definition_draws_only_what_the_descriptor_lists(self) -> None:
        with self.assertRaises(MismatchModelsError):
            transform(_SKY130, {"cell": ["vth0"]})

    def test_a_definition_declares_every_listed_parameter(self) -> None:
        """SKY130's NMOS draws nfactor in some of its files only."""
        text, defined = transform(_SKY130, {"cell": ["nfactor", "toxe", "vth0"]})
        self.assertEqual(defined, {"cell": {"toxe", "vth0"}})
        self.assertIn("mult = 1 mm_nfactor=0 mm_toxe=0 mm_vth0=0", text)

    def test_another_random_function_is_an_error(self) -> None:
        """A draw that isn't an agauss assignment would come from ngspice's
        sequence, in the netlist's order."""
        for draw in ("gauss(0,1,1)", "aunif(0,1)", "unif(0,1)", "limit(0,1)"):
            text = _GF180.replace("agauss(0,var_vth,1)", draw)
            with (
                self.subTest(draw=draw),
                self.assertRaisesRegex(
                    MismatchModelsError, "isn't an agauss assignment"
                ),
            ):
                transform(text, {"cell": ["mis_k", "mis_vth"]})

    def test_two_draws_in_one_assignment_are_an_error(self) -> None:
        """One value for both would spread a + b, not their root sum of
        squares."""
        text = _GF180.replace(
            "mis_k='agauss(0,var_k,1)'", "mis_k='agauss(0,var_k,1)+agauss(0,var_k,1)'"
        )
        with self.assertRaisesRegex(MismatchModelsError, "two agauss"):
            transform(text, {"cell": ["mis_k", "mis_vth"]})

    def test_a_class_cell_that_draws_must_be_listed(self) -> None:
        with self.assertRaisesRegex(MismatchModelsError, "doesn't list it"):
            transform(_GF180, {}, others=["cell"])
        # One that draws nothing is as it was.
        text, defined = transform(_SKY130, {}, others=["other_quiet"])
        self.assertEqual((text, defined), (_SKY130, {}))

    def test_every_listed_cell_and_parameter_is_drawn(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / "root"
            spice = root / "pdk" / "libs.tech" / "ngspice"
            spice.mkdir(parents=True)
            (root / "PDK_ROOT").write_text("")
            (spice / "models.spice").write_text(_GF180)
            output = Path(directory) / "out"
            copy(root, "pdk", output, {"cell": ["mis_k", "mis_vth"]})
            self.assertIn(
                "mm_mis_vth",
                (output / "pdk/libs.tech/ngspice/models.spice").read_text(),
            )
            with self.assertRaisesRegex(MismatchModelsError, "no file defines absent"):
                copy(
                    root, "pdk", output, {"cell": ["mis_k", "mis_vth"], "absent": ["x"]}
                )
            with self.assertRaisesRegex(MismatchModelsError, "draws mis_extra"):
                copy(root, "pdk", output, {"cell": ["mis_extra", "mis_k", "mis_vth"]})


if __name__ == "__main__":
    unittest.main()
