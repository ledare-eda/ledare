# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of the copy of a PDK's models that takes its mismatch from each
instance."""

from __future__ import annotations

import tempfile
import unittest
from collections.abc import Collection, Mapping, Sequence
from pathlib import Path

from google.protobuf import text_format

from ledare.pdk import estimates_pb2, pdk_pb2
from ledare.quantity.quantity import Quantity
from ledare.toolbox.ngspice import simulation_pb2
from ledare.toolbox.ngspice.models import mismatch_models, model_cards
from ledare.toolbox.ngspice.models.mismatch_models import (
    Added,
    Dealing,
    MismatchModelsError,
    Restored,
)
from ledare.toolbox.ngspice.models.model_cards import CardError
from ledare.toolbox.ngspice.models.models import copy, main
from ledare.toolbox.spice import card_format_pb2

# A file that a definition includes, which draws.
_BESIDE = {"draws.spice": ".param drawn='agauss(0,1,1)'\n"}


def transform(
    text: str,
    cells: Mapping[str, Sequence[str]],
    others: Collection[str] = (),
    added: Mapping[str, Added | Restored] = {},
) -> tuple[str, dict[str, set[str]]]:
    """`text`, a model file, dealt, as the copy reads it, beside _BESIDE."""
    reading = model_cards.read_text(text, beside=_BESIDE)
    return mismatch_models.transform(reading, cells, others, added)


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

# As GF180MCU defines its MIM capacitor: a value that varies with the die
# alone, and a `par` that the definition declares and doesn't use.
_MIM = """\
.subckt mim 1 2 c_length=l c_width=w dtemp=0 par=1
.param c_cox='1.99e-3'
.param c_area='c_length*c_width'
* .param c_c0='c_cox*c_area'
.param c_c0='(c_cox*c_area)*(1+mc_die)'
c_cap 1 2 c=c_c0
.ends mim
"""

_ADDED = Added("c_c0", ("c_area",), "par", 5.27e-8)

# As GF180MCU defines its 1 kOhm a square poly resistor: its body's sheet
# resistance assigned once, before the length and width that its area is
# of, and a `par` that it declares and doesn't use.
_RESISTOR = """\
.subckt res 1 2 3 r_length=l r_width=w dtemp=0 par=1 s=1
.param r_rsh0='rsh_res*(1+mc_rsh_res/(rsh_res)*res_mc_skew*sw_stat_global)'
.param r_l='s*(r_length-2*r_dl)'
.param r_w='r_width-2*r_dw'
.model res_t r rsh='85.45+mc_rt_res'
rt1 1 11 res_t l='s*1u' w=r_w
rb 11 21 res_body r='r_rsh0*r_l/r_w'
rt2 21 2 res_t l='s*1u' w=r_w
.ends res
"""

# As GF180MCU's ngspice models define their unsalicided p+ poly resistor:
# every parameter on the .subckt line, the body's mismatch, `mis_r`, set to
# 0 there and used in the body's resistance, and a `par` that it declares
# and doesn't use.
_POLY = """\
.subckt poly 1 2 3 r_length=l r_width=w dtemp=0 par=1 s=1 r_rsh0='rsh_poly' r_dw='2.55e-8' r_dl=2e-11 r_l='s*(r_length-2*r_dl)' r_w='r_width-2*r_dw' r_n='r_l/r_w' mis_r=0
.model poly_t r rsh='60+mc_rt_poly'
rt1 1 11 poly_t l='s*1u' w=r_w
rb 11 21 poly_body r='(r_n*r_rsh0)*(1+mis_r*sw_stat_mismatch)' w=r_w l=r_l
rt2 21 2 poly_t l='s*1u' w=r_w
.ends poly
"""

_RESTORED = Restored("mis_r", ("r_l", "r_w"), "par", 0.021, 1e-6)

_ESTIMATE = text_format.Parse(
    """
    name: "estimated_resistor_mismatch"
    mismatch {
      cell: "res"
      parameter: "r_rsh0"
      area: ["r_l", "r_w"]
      parallel: "par"
      coefficient { value: 3.47 unit: "%*um" }
    }
    """,
    estimates_pb2.PdkEstimate(),
)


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

    def test_a_definition_that_includes_a_file_is_refused(self) -> None:
        """ngspice inserts an included file's cards, or a library's
        section's, into the definition before it joins continuations, so
        they could draw what the copy doesn't see: of a cell that varies and
        of one that must draw nothing, however the line spells it, also
        where two backslashes fold an include into a card that ngspice
        drops, whose last line then joins the included file's last card,
        which the reader refuses. A `.lib` that two backslashes fold so is
        part of the dropped card, as ngspice reads a file that a deck
        includes before it loads any section, and so no reference."""
        for line in ('.include "draws.spice"', "  .INC draws.spice", ".lib x.spice tt"):
            for before in ("", ";c \\\\\n"):
                text = _MIM.replace("c_cap 1 2", f"{before}{line}\nc_cap 1 2")
                with self.subTest(line=line, before=before):
                    if line.startswith(".lib") and before:
                        transform(text, {"mim": []}, added={"mim": _ADDED})
                        continue
                    refused = (MismatchModelsError, CardError)
                    message = "includes a file|a line of another file"
                    with self.assertRaisesRegex(refused, message):
                        transform(text, {"mim": []}, added={"mim": _ADDED})
                    with self.assertRaisesRegex(refused, message):
                        transform(text, {}, others=["mim"])

    def test_a_class_cell_that_draws_must_be_listed(self) -> None:
        with self.assertRaisesRegex(MismatchModelsError, "doesn't list it"):
            transform(_GF180, {}, others=["cell"])
        # One that draws nothing is as it was.
        text, defined = transform(_SKY130, {}, others=["other_quiet"])
        self.assertEqual((text, defined), (_SKY130, {}))

    def test_an_added_mismatch_multiplies_the_value(self) -> None:
        text, defined = transform(_MIM, {"mim": []}, added={"mim": _ADDED})
        self.assertEqual(defined, {"mim": set()})
        self.assertIn(
            ".subckt mim 1 2 c_length=l c_width=w dtemp=0 par=1 mm_c_c0=0", text
        )
        self.assertIn(
            ".param c_c0='((c_cox*c_area)*(1+mc_die))"
            "*(1+5.27e-08/sqrt(c_area*par)*mm_c_c0)'",
            text,
        )
        # The comment is as it was.
        self.assertIn("* .param c_c0='c_cox*c_area'", text)
        # The copy reads what ngspice reads of each line (model_cards.py):
        # an end-of-line comment stays after the value, and the definition's
        # declarations go before the .subckt line's; a comment line of any
        # form assigns nothing.
        commented = _MIM.replace("mc_die)'", "mc_die)' $ die").replace(
            " par=1", " par=1 ; units\n// .param c_c0='0'\n;.param c_c0='0'\n+ x=1"
        )
        text, _ = transform(commented, {"mim": []}, added={"mim": _ADDED})
        self.assertIn("c_length=l c_width=w dtemp=0 par=1 mm_c_c0=0 ; units\n", text)
        self.assertIn("*(1+5.27e-08/sqrt(c_area*par)*mm_c_c0)' $ die\n", text)

    def test_an_added_mismatch_needs_its_parameters(self) -> None:
        """Its value assigned once, its area, and its count of units, which
        a sample's netlist gives an instance of several."""
        twice = _MIM.replace("c_cap 1 2", ".param c_c0='2*c_c0'\nc_cap 1 2")
        for text, error in (
            (_MIM.replace(".param c_c0=", ".param c_c1="), "on 0 lines"),
            (twice, "on 2 lines"),
            (_MIM.replace(" par=1", ""), "doesn't declare par"),
            (_MIM.replace("c_area=", "c_size="), "doesn't assign c_area"),
            # A count of units that the definition uses would count them
            # again beside m.
            (_MIM.replace("c=c_c0", "c=c_c0 m=par"), "uses par"),
            # Its value as one expression, before any end-of-line comment.
            (_MIM.replace("mc_die)'", "mc_die)' die"), "more than one expression"),
            # Should the models draw one too, the two would add up.
            (
                _MIM.replace("c_cap 1 2", ".param c_x='agauss(0,1,1)'\nc_cap 1 2"),
                r"draws mismatch for \['c_x'\]",
            ),
        ):
            with (
                self.subTest(error=error),
                self.assertRaisesRegex(MismatchModelsError, error),
            ):
                transform(text, {"mim": []}, added={"mim": _ADDED})

    def test_an_added_mismatch_names_its_parameters(self) -> None:
        with self.assertRaisesRegex(MismatchModelsError, "mim's added mismatch"):
            Added.of(
                "mim", simulation_pb2.AddedMismatch(parameter="c_c0", area="c_area"), 1
            )
        whole = simulation_pb2.AddedMismatch(
            parameter="c_c0",
            area="c_area",
            parallel="par",
            coefficient=Quantity(value=5, unit="%*um"),
        )
        # In netlists in meters, A in % um is A / 100 um.
        for unit_m, scale in ((1, 5e-8), (1e-6, 5e-2)):
            found = Added.of("mim", whole, unit_m).scale
            assert found is not None
            self.assertAlmostEqual(found, scale)

    def test_an_estimate_multiplies_the_value_by_its_form_alone(self) -> None:
        """Over the product of its area's parameters, without its
        coefficient, which each instance's mm_<parameter> carries."""
        added = Added.estimated(_ESTIMATE.name, _ESTIMATE.mismatch)
        self.assertEqual(added, Added("r_rsh0", ("r_l", "r_w"), "par", None))
        text, defined = transform(_RESISTOR, {"res": []}, added={"res": added})
        self.assertEqual(defined, {"res": set()})
        self.assertIn(" par=1 s=1 mm_r_rsh0=0", text)
        self.assertIn(
            ".param r_rsh0='(rsh_res*(1+mc_rsh_res/(rsh_res)*res_mc_skew*"
            "sw_stat_global))*(1+mm_r_rsh0/sqrt(r_l*r_w*par))'",
            text,
        )
        self.assertNotIn("3.47", text)
        # The heads' model card is as it was.
        self.assertIn(".model res_t r rsh='85.45+mc_rt_res'", text)
        for broken, error in (
            (_RESISTOR.replace(".param r_w=", ".param r_width2="), "assign r_w"),
            (
                _RESISTOR.replace("rt2 21 2", ".param r_x='agauss(0,1,1)'\nrt2 21 2"),
                r"draws mismatch for \['r_x'\]",
            ),
        ):
            with (
                self.subTest(error=error),
                self.assertRaisesRegex(MismatchModelsError, error),
            ):
                transform(broken, {"res": []}, added={"res": added})

    def test_a_restored_mismatch_replaces_its_zero(self) -> None:
        """With GF180MCU's Xyce models' expression, its pair's coefficient
        in the netlists' unit, times mm_<parameter>, as the copy deals an
        agauss."""
        text, defined = transform(_POLY, {"poly": []}, added={"poly": _RESTORED})
        self.assertEqual(defined, {"poly": set()})
        self.assertIn(
            " r_n='r_l/r_w' "
            "mis_r='0.7071*0.021*1e-06/sqrt(par*(r_l)*(r_w))*mm_mis_r' mm_mis_r=0\n",
            text,
        )
        # The body's resistance and the heads are as they were.
        self.assertIn("r='(r_n*r_rsh0)*(1+mis_r*sw_stat_mismatch)'", text)
        self.assertIn(".model poly_t r rsh='60+mc_rt_poly'", text)

    def test_a_restored_mismatch_needs_its_parameters(self) -> None:
        """Its parameter set to 0, once, and used; its area; and its count of
        units, which a sample's netlist gives an instance of several."""
        for text, error in (
            (_POLY.replace(" mis_r=0", " mis_x=0"), "assigns mis_r 0 times"),
            (
                _POLY.replace("rt2 21 2", ".param mis_r=0\nrt2 21 2"),
                "assigns mis_r 2 times",
            ),
            # Should the models set it to something else, the copy would
            # replace a mismatch that they mean.
            (_POLY.replace(" mis_r=0", " mis_r=0.01"), "not 0"),
            (_POLY.replace("(1+mis_r*sw_stat_mismatch)", "1"), "doesn't use mis_r"),
            (_POLY.replace(" par=1", ""), "doesn't declare par"),
            (_POLY.replace(" r_w='r_width", " r_x='r_width"), "doesn't assign r_w"),
            (_POLY.replace("w=r_w l=r_l", "w=r_w l=r_l m=par"), "uses par"),
            # Should the models draw it, the two would add up.
            (
                _POLY.replace(" mis_r=0", " mis_r='agauss(0,1e-08,1)'"),
                r"draws mismatch for \['mis_r'\]",
            ),
        ):
            with (
                self.subTest(error=error),
                self.assertRaisesRegex(MismatchModelsError, error),
            ):
                transform(text, {"poly": []}, added={"poly": _RESTORED})

    def test_a_restored_mismatch_names_its_parameters(self) -> None:
        with self.assertRaisesRegex(MismatchModelsError, "poly's restored mismatch"):
            Restored.of(
                "poly",
                simulation_pb2.RestoredMismatch(parameter="mis_r", parallel="par"),
                1,
            )
        whole = simulation_pb2.RestoredMismatch(
            parameter="mis_r",
            area=["r_l", "r_w"],
            parallel="par",
            pair_coefficient=Quantity(value=0.021, unit="um"),
        )
        # A micrometre in netlists in meters, and in micrometres.
        for unit_m, um in ((1, 1e-6), (1e-6, 1)):
            restored = Restored.of("poly", whole, unit_m)
            self.assertEqual(restored.pair_um, 0.021)
            self.assertAlmostEqual(restored.um, um)
        simulation = simulation_pb2.Simulation()
        simulation.mismatch_cells.add(cell="poly").restored.CopyFrom(whole)
        self.assertEqual(
            Dealing.of(pdk_pb2.Pdk(), simulation, length_unit_m=1).added,
            {"poly": _RESTORED},
        )

    def test_an_estimate_of_a_listed_cell_is_an_error(self) -> None:
        """The PDK's own mismatch wins: an estimate fills only what it
        leaves out."""
        simulation = simulation_pb2.Simulation()
        simulation.mismatch_cells.add(cell="res", parameters=["mis_r"])
        with self.assertRaisesRegex(MismatchModelsError, "the PDK's own wins"):
            Dealing.of(pdk_pb2.Pdk(), simulation, [_ESTIMATE], length_unit_m=1)
        # Also one whose mismatch the copy puts back.
        simulation = simulation_pb2.Simulation()
        restored = simulation.mismatch_cells.add(cell="res").restored
        restored.CopyFrom(
            simulation_pb2.RestoredMismatch(
                parameter="mis_r",
                area=["r_l"],
                parallel="par",
                pair_coefficient=Quantity(value=1, unit="um"),
            )
        )
        with self.assertRaisesRegex(MismatchModelsError, "the PDK's own wins"):
            Dealing.of(pdk_pb2.Pdk(), simulation, [_ESTIMATE], length_unit_m=1)
        dealing = Dealing.of(
            pdk_pb2.Pdk(), simulation_pb2.Simulation(), [_ESTIMATE], length_unit_m=1
        )
        self.assertEqual(dealing.cells, {"res": []})
        self.assertEqual(
            dealing.added["res"], Added("r_rsh0", ("r_l", "r_w"), "par", None)
        )

    def test_every_listed_cell_and_parameter_is_drawn(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / "root"
            spice = root / "pdk" / "libs.tech" / "ngspice"
            spice.mkdir(parents=True)
            (root / "PDK_ROOT").write_text("")
            (spice / "models.spice").write_text(_GF180)
            output = Path(directory) / "out"
            copy(root, "pdk", output, Dealing({"cell": ["mis_k", "mis_vth"]}))
            self.assertIn(
                "mm_mis_vth",
                (output / "pdk/libs.tech/ngspice/models.spice").read_text(),
            )
            with self.assertRaisesRegex(MismatchModelsError, "no file defines absent"):
                copy(
                    root,
                    "pdk",
                    output,
                    Dealing({"cell": ["mis_k", "mis_vth"], "absent": ["x"]}),
                )
            with self.assertRaisesRegex(MismatchModelsError, "draws mis_extra"):
                copy(
                    root,
                    "pdk",
                    output,
                    Dealing({"cell": ["mis_extra", "mis_k", "mis_vth"]}),
                )

    def test_the_cell_that_magic_extracts_a_capacitor_as_varies_alike(self) -> None:
        descriptor = """
capacitor_classes { name: "mim" cell: "mim" extracted_cell: "mim_extracted" }
"""
        simulation = """
mismatch_cells {
  cell: "mim"
  added {
    parameter: "c_c0"
    area: "c_area"
    parallel: "par"
    coefficient { value: 5.27 unit: "%*um" }
  }
}
"""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / "root"
            spice = root / "pdk" / "libs.tech" / "ngspice"
            spice.mkdir(parents=True)
            (root / "PDK_ROOT").write_text("")
            (spice / "models.spice").write_text(
                _MIM + _MIM.replace("mim", "mim_extracted")
            )
            # As the descriptor's and the simulator's configuration's
            # compiles write them (`//tools/proto:binary_proto`).
            (Path(directory) / "pdk.binpb").write_bytes(
                text_format.Parse(descriptor, pdk_pb2.Pdk()).SerializeToString()
            )
            (Path(directory) / "simulation.binpb").write_bytes(
                text_format.Parse(
                    simulation, simulation_pb2.Simulation()
                ).SerializeToString()
            )
            # The PDK's cards' facts, of netlists in metres.
            (Path(directory) / "cards.binpb").write_bytes(
                card_format_pb2.CardFormat(length_unit_m=1).SerializeToString()
            )
            output = Path(directory) / "out"
            main(
                [
                    f"--descriptor={directory}/pdk.binpb",
                    f"--simulation={directory}/simulation.binpb",
                    f"--spice-card-format={directory}/cards.binpb",
                    f"--root={root}",
                    "--variant=pdk",
                    f"--output={output}",
                    "--mismatch",
                ]
            )
            text = (output / "pdk/libs.tech/ngspice/models.spice").read_text()
            self.assertEqual(text.count("*(1+5.27e-08/sqrt(c_area*par)*mm_c_c0)'"), 2)


if __name__ == "__main__":
    unittest.main()
