# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests that the model bins' build step takes each MOSFET cell's bins as
ngspice does, from model files of the tests' own, laid out as a PDK's
root, which the models' tool copies as it copies a PDK's (models.py), and
refuses what it can't take so."""

from __future__ import annotations

import contextlib
import io
import tempfile
import unittest
from decimal import Decimal
from pathlib import Path
from typing import NamedTuple

from ledare.pdk import model_bins, model_bins_pb2, pdk_pb2
from ledare.toolbox.ngspice import simulation_pb2
from ledare.toolbox.ngspice.models import model_bins_extraction
from ledare.toolbox.ngspice.models.model_bins_extraction import BinsError
from ledare.toolbox.ngspice.models.model_cards import CardError
from ledare.toolbox.ngspice.models.models import copy
from ledare.toolbox.spice import card_format_pb2

# A library of two corners, as SKY130's: each section includes a corner's
# file, which includes the cells' models, whose subcircuit holds its bins.
# The second bin's bounds take ngspice's tolerance of 1 nm, and a suffix.
_NFET = """\
* The NMOS's models.
.subckt nfet d g s b
+ l=1 w=1 nf=1
.param x = 1
mnfet d g s b nfet__model l = {l} w = {w} nf = {nf} $ the transistor
.model nfet__model.0 nmos
* bounds
+ lmin = 1.5e-07 lmax = 1.0e-06 wmin = 4.2e-07 wmax = 1.0e-05
.model nfet__model.1 nmos (
+ lmin=1.0e-06 lmax=5.0001e-05 wmin=0.42u wmax=10u vth0=0.5 )
.model nfet__model.2 nmos lmin=1e-6
.ends nfet
"""
_PFET = """\
.subckt pfet d g s b w=1 l=1
xinner d g s b inner w='w' l='l'
xresistor d g b resistor w='w'
.ends
.subckt inner d g s b w=1 l=1
m0 d g s b pfet__model w='w' l='l' nf=1
.ends
.subckt resistor a b c w=1
r1 a b 1k
.ends
.model pfet__model nmos vth0=0.4
"""
# Models outside any subcircuit, as GF180MCU's: a cell's subcircuit whose
# transistor names them, and a model that a cell names itself.
_GLOBAL = """\
.subckt gfet d g s b w=1e-5 l=2.8e-7 nf=1
m0 d g s b gfet ad=ad l='l' nf=nf w='w'
.ends
.model gfet.0 nmos lmin=2.8e-07 lmax=5e-007 wmin=2.2e-07 wmax=0.000100001
.model mfet.0 nmos lmin=1e-6 lmax=2e-6 wmin=1e-6 wmax=2e-6
"""
_LIBRARY = """\
.lib tt
.include "corners/tt.spice"
.endl tt
.lib ff
.include 'corners/ff.spice'
.endl
"""
_MODELS = "../../../libs.ref/models/spice"
_CORNER = f"""\
.option scale=1.0u
.include "{_MODELS}/nfet.spice"
.include "{_MODELS}/pfet.spice"
.include "{_MODELS}/global.spice"
"""
# The PDK's variant, under which the models' tool finds its files.
_VARIANT = "test"
_LIBRARY_FILE = f"{_VARIANT}/libs.tech/ngspice/library.spice"


class _Described(NamedTuple):
    """A test's PDK: its descriptor, its simulator's configuration and its
    cards' facts."""

    pdk: pdk_pb2.Pdk
    simulation: simulation_pb2.Simulation
    cards: card_format_pb2.CardFormat


def _descriptor(
    corners: tuple[str, ...] = ("tt", "ff"),
    unit: float = 1e-6,
    behaviour: str | None = None,
) -> _Described:
    """A descriptor of a class of `nfet` and `pfet`, with a simulator's
    configuration whose corners load the library's sections of their names,
    with sizes in `unit` metres, each finger written as a device; with
    `behaviour`, ngspice's compatibility, as its `ngbehavior` names it,
    instead."""
    descriptor = _Described(
        pdk_pb2.Pdk(name="test"),
        simulation_pb2.Simulation(),
        card_format_pb2.CardFormat(length_unit_m=unit),
    )
    core = descriptor.pdk.device_classes.add(name="core")
    core.nmos.cell = "nfet"
    core.pmos.cell = "pfet"
    if behaviour is None:
        descriptor.cards.fingers_as_devices = True
    else:
        descriptor.simulation.spiceinit.append(f"set ngbehavior={behaviour}")
    for name in corners:
        corner = descriptor.simulation.corners.add(name=name)
        corner.libs.add(file=_LIBRARY_FILE, section=name)
    return descriptor


class _Root:
    """A PDK's root in a temporary directory, with the model files of the
    tests' own, which a test may write again, and the copy of them that the
    models' tool makes (`copied`)."""

    def __init__(self) -> None:
        self.path = Path(tempfile.mkdtemp())
        (self.path / "PDK_ROOT").write_text("")
        self.write("libs.tech/ngspice/library.spice", _LIBRARY)
        self.write("libs.tech/ngspice/corners/tt.spice", _CORNER)
        self.write("libs.tech/ngspice/corners/ff.spice", _CORNER)
        self.write("libs.ref/models/spice/nfet.spice", _NFET)
        self.write("libs.ref/models/spice/pfet.spice", _PFET)
        self.write("libs.ref/models/spice/global.spice", _GLOBAL)

    def write(self, name: str, text: str) -> None:
        """Writes the variant's file `name`, by its path under the
        variant."""
        path = self.path / _VARIANT / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def copied(self) -> Path:
        """The copy of the models that the models' tool makes of them."""
        output = Path(tempfile.mkdtemp()) / "models"
        copy(self.path, _VARIANT, output)
        return output


def _bin(w0: int, w1: int, l0: int, l1: int) -> model_bins_pb2.ModelBin:
    return model_bins_pb2.ModelBin(
        min_width_nm=w0, max_width_nm=w1, min_length_nm=l0, max_length_nm=l1
    )


class ExtractTest(unittest.TestCase):
    def setUp(self) -> None:
        self.root = _Root()

    def _extract(
        self, descriptor: _Described | None = None
    ) -> model_bins_pb2.ModelBins:
        found = descriptor or _descriptor()
        return model_bins_extraction.extract(
            found.pdk, found.simulation, found.cards, self.root.copied()
        )

    def _refused(self, descriptor: _Described | None = None) -> str:
        with self.assertRaises(BinsError) as raised:
            self._extract(descriptor)
        return str(raised.exception)

    def test_each_cells_bins_as_ngspice_takes_them(self) -> None:
        """The NMOS's two bins that give all four bounds, within 1 nm of
        each end, through its subcircuit's transistor; the PMOS's model,
        through two subcircuits, of the name alone, is unbinned."""
        self.assertEqual(
            self._extract(),
            model_bins_pb2.ModelBins(
                cells=[
                    model_bins_pb2.CellBins(
                        cell="nfet",
                        bins=[
                            _bin(420, 10_000, 150, 1_000),
                            _bin(420, 10_000, 1_000, 50_001),
                        ],
                    ),
                    model_bins_pb2.CellBins(cell="pfet", unbinned=True),
                ]
            ),
        )

    def test_in_hspice_compatibility_a_subcircuit_s_own_bins_end_below(
        self,
    ) -> None:
        """ngspice keeps of a subcircuit's own models those whose bounds
        hold its instance, below the most, before the tolerance: the NMOS's
        bins, SKY130's form; and divides w by nf, so that its fingers aren't
        written as devices. "spe" cancels "ps", which would cancel "hs"."""
        for behaviour in ("hsa", "spe", "speps"):
            with self.subTest(behaviour):
                (nmos, _) = self._extract(_descriptor(behaviour=behaviour)).cells
                self.assertEqual(
                    list(nmos.bins),
                    [_bin(420, 9_999, 150, 999), _bin(420, 9_999, 1_000, 50_000)],
                )

    def test_models_outside_a_subcircuit_take_the_tolerance(self) -> None:
        """In HSPICE compatibility too, GF180MCU's form: a subcircuit whose
        transistor names a model outside it, and a cell that is a model,
        as a descriptor whose MOSFETs are M instances names it."""
        descriptor = _descriptor(behaviour="hsa")
        descriptor.pdk.device_classes[0].nmos.cell = "gfet"
        descriptor.pdk.device_classes[0].pmos.cell = "mfet"
        self.assertEqual(
            self._extract(descriptor),
            model_bins_pb2.ModelBins(
                cells=[
                    model_bins_pb2.CellBins(
                        cell="gfet", bins=[_bin(220, 100_001, 280, 500)]
                    ),
                    model_bins_pb2.CellBins(
                        cell="mfet", bins=[_bin(1_000, 2_000, 1_000, 2_000)]
                    ),
                ]
            ),
        )

    def test_a_section_that_refers_to_another_library(self) -> None:
        """A corner's section that loads the models from a section of
        another library, by `.lib`, relative to its own file, as GF180MCU's
        corners do, which the copy makes an include of that section's file;
        a passive corner's sections loaded with it."""
        self.root.write(
            "libs.tech/ngspice/library.spice",
            ".lib tt\n.include scale.spice\n"
            ".lib '../../libs.ref/models/spice/all.lib' fets\n"
            ".endl tt\n.lib res\n.endl res\n",
        )
        self.root.write("libs.tech/ngspice/scale.spice", ".option scale=1u\n")
        self.root.write(
            "libs.ref/models/spice/all.lib",
            ".lib fets\n.include 'nfet.spice'\n.include pfet.spice\n.endl fets\n",
        )
        descriptor = _descriptor(("tt",))
        descriptor.simulation.corners[0].passive_corners.add(name="hl").libs.add(
            file=_LIBRARY_FILE, section="res"
        )
        self.assertEqual([len(c.bins) for c in self._extract(descriptor).cells], [2, 0])

    def test_bins_that_differ_between_corners_are_refused(self) -> None:
        self.root.write(
            "libs.tech/ngspice/corners/ff.spice",
            _CORNER.replace("nfet.spice", "nfet_ff.spice"),
        )
        self.root.write(
            "libs.ref/models/spice/nfet_ff.spice", _NFET.replace("1.0e-05", "2e-05")
        )
        self.assertEqual(self._refused(), "nfet's bins differ between tt and ff")

    def test_a_scale_other_than_the_descriptors_unit_is_refused(self) -> None:
        self.assertEqual(
            self._refused(_descriptor(unit=1.0)),
            "tt: the models scale sizes by 0.0000010, where the descriptor's "
            "unit of length is 1.0 m",
        )

    def test_without_a_scale_the_unit_is_a_metre(self) -> None:
        for corner in ("tt", "ff"):
            self.root.write(
                f"libs.tech/ngspice/corners/{corner}.spice", _CORNER.split("\n", 1)[1]
            )
        self.assertEqual(len(self._extract(_descriptor(unit=1.0)).cells), 2)
        self.assertIn("by 1, where", self._refused())

    def test_a_transistor_binned_by_all_its_fingers_is_refused(self) -> None:
        """Where the netlist writes its fingers as one device and ngspice
        wouldn't divide its w by its nf: outside HSPICE and Spectre
        compatibility, or with `wnflag` 0, set by the setup, by an option
        of the models or on the transistor; but not where the transistor's
        own `wnflag` divides it."""
        refused = (
            "nfet: ngspice would bin it by the width of all its fingers "
            "(wnflag), where the check holds each finger"
        )
        outside = _descriptor(behaviour="a")
        self.assertEqual(self._refused(outside), refused)
        set_to_0 = _descriptor(behaviour="hsa")
        set_to_0.simulation.spiceinit.append("set wnflag=0")
        self.assertEqual(self._refused(set_to_0), refused)
        self.root.write(
            "libs.tech/ngspice/corners/tt.spice", ".option wnflag=0\n" + _CORNER
        )
        self.assertEqual(self._refused(_descriptor(behaviour="hsa")), refused)
        self.setUp()
        self.root.write(
            "libs.ref/models/spice/nfet.spice",
            _NFET.replace("nf = {nf}", "nf = {nf} wnflag=0"),
        )
        self.assertEqual(self._refused(_descriptor(behaviour="hsa")), refused)
        self.root.write(
            "libs.ref/models/spice/nfet.spice",
            _NFET.replace("nf = {nf}", "nf = {nf} wnflag=1"),
        )
        self.root.write(
            "libs.ref/models/spice/pfet.spice",
            _PFET.replace("nf=1", "nf=1 wnflag=1"),
        )
        self.assertEqual(len(self._extract(outside).cells), 2)
        # Each finger a device of its own: nf is 1, whatever wnflag says.
        self.assertEqual(len(self._extract(_descriptor()).cells), 2)

    def test_pspice_compatibility_is_refused(self) -> None:
        """In which ngspice rewrites cards in ways that the extraction
        doesn't follow; "ps" cancels "hs" (inpcompat.c)."""
        for behaviour in ("ps", "hsps", "ltps"):
            with self.subTest(behaviour):
                self.assertEqual(
                    self._refused(_descriptor(behaviour=behaviour)),
                    f"ngbehavior={behaviour} selects ngspice's PSpice "
                    "compatibility, in which ngspice rewrites cards in ways that "
                    "the extraction doesn't follow",
                )

    def test_what_it_cant_take_as_ngspice_would_is_refused(self) -> None:
        for text, where, refused in (
            (
                _NFET.replace("w = {w}", "w = {2*w}"),
                "nfet.spice",
                "nfet's subcircuit doesn't pass its w and l on to its transistor "
                "unchanged, whose model, nfet__model, ngspice bins by them",
            ),
            (
                _PFET.replace("xresistor d g b resistor", "xresistor d g s b inner"),
                "pfet.spice",
                "pfet's subcircuit holds 2 transistors, where Ledare holds a cell "
                "of one to its model's bins",
            ),
            (
                _NFET.replace("wmax = 1.0e-05", "wmax = {wide}"),
                "nfet.spice",
                "test/libs.ref/models/spice/nfet.spice: nfet__model.0: '{wide}' "
                "isn't a number",
            ),
            (
                _NFET.replace("wmax = 1.0e-05", "wmax = 1.0e-08"),
                "nfet.spice",
                "model nfet__model.0 of nfet has a bin that holds no size",
            ),
            (
                _PFET.replace("pfet__model w=", "missing w="),
                "pfet.spice",
                "pfet: no model of the PDK's defines missing",
            ),
            (
                _PFET.replace(
                    ".subckt resistor",
                    ".model pfet__model.0 nmos lmin=0 lmax=1 wmin=0 wmax=1\n.ends\n"
                    ".subckt resistor",
                ).replace(
                    "m0 d g s b pfet__model w='w' l='l' nf=1\n.ends\n",
                    "m0 d g s b pfet__model w='w' l='l' nf=1\n",
                ),
                "pfet.spice",
                "model pfet__model.0 of pfet is inner's own, a subcircuit that the "
                "cell's places, whose bins Ledare doesn't know how ngspice keeps",
            ),
            (
                _NFET.replace(
                    ".ends nfet",
                    ".model nfet__model.0 nmos lmin=0 lmax=1 wmin=0 wmax=1\n.ends",
                ),
                "nfet.spice",
                "two definitions of nfet__model.0 that differ, in "
                "test/libs.ref/models/spice/nfet.spice",
            ),
            (
                _NFET + _NFET.replace("mnfet d g s b", "mnfet d s g b w=w l=l\nmx"),
                "nfet.spice",
                "two definitions of nfet that differ, in "
                "test/libs.ref/models/spice/nfet.spice",
            ),
        ):
            with self.subTest(refused):
                self.setUp()
                self.root.write(f"libs.ref/models/spice/{where}", text)
                self.assertEqual(self._refused(), refused)

    def test_differing_definitions_that_no_cell_reaches_are_taken(self) -> None:
        """ngspice keeps one of each, which no bin of a cell rests on."""
        self.root.write(
            "libs.ref/models/spice/global.spice",
            _GLOBAL
            + ".subckt other a\n.ends\n.subckt other a\nr1 a 0 1\n.ends\n"
            + ".model else.0 nmos lmin=0 lmax=1 wmin=0 wmax=1\n"
            + ".model else.0 nmos lmin=0 lmax=2 wmin=0 wmax=1\n",
        )
        self.assertEqual(len(self._extract().cells), 2)

    def test_a_card_that_ngspice_reads_otherwise_is_refused(self) -> None:
        """Each the error of the file that holds it."""
        where = "test/libs.ref/models/spice/nfet.spice"
        for text, refused in (
            (
                ".subckt a\n.subckt b\n.ends\n.ends\n",
                f"{where}: a subcircuit within a",
            ),
            (
                ".model lonely\n",
                f"{where}: a .model without its type: .model lonely",
            ),
        ):
            with self.subTest(refused):
                self.setUp()
                self.root.write("libs.ref/models/spice/nfet.spice", text + _NFET)
                self.assertEqual(self._refused(), refused)

    def test_what_ngspice_cant_read_is_refused(self) -> None:
        """By the copy, which reads every model file, with ngspice's error:
        a subcircuit without its `.ends`, a `.ends` without its subcircuit,
        and an include that names no file, or one that isn't there."""
        for text, message in (
            (".subckt\n" + _NFET, "Mismatch of .subckt ... .ends"),
            (".ends\n" + _NFET, "Mismatch of .subckt ... .ends"),
            (_NFET.replace(".ends nfet\n", ""), "Mismatch of .subckt ... .ends"),
            (".include\n" + _NFET, ".include filename missing"),
            ('.include "missing.spice"\n' + _NFET, "Could not find include file"),
        ):
            with self.subTest(message=message, text=text):
                self.setUp()
                self.root.write("libs.ref/models/spice/nfet.spice", text)
                with self.assertRaisesRegex(CardError, message):
                    self.root.copied()

    def test_an_include_is_followed_where_ngspice_reads_it(self) -> None:
        """ngspice expands an include where it stands, as it reads the line,
        before it joins continuations or drops comments, also where two
        backslashes fold it into a card that ngspice drops, and an `.inchs`
        or an `.incpslt`: the extraction sees what it includes, here a scale
        other than the descriptor's unit of length, in a library's section
        and in a file of no library."""
        hidden = '.param marker=1\n;c \\\\\n.inc "hidden.spice"\n.param marker2=2\n'
        for name, text in (
            (
                "libs.tech/ngspice/library.spice",
                _LIBRARY.replace(".lib tt\n", f".lib tt\n{hidden}"),
            ),
            ("libs.ref/models/spice/nfet.spice", hidden + _NFET),
            ("libs.ref/models/spice/nfet.spice", ".inchs 'hidden.spice'\n" + _NFET),
            ("libs.ref/models/spice/nfet.spice", ".incpslt 'hidden.spice'\n" + _NFET),
        ):
            with self.subTest(name=name, text=text):
                self.setUp()
                for at in ("libs.tech/ngspice", "libs.ref/models/spice"):
                    self.root.write(f"{at}/hidden.spice", ".option scale=2\n;c\n")
                self.root.write(name, text)
                self.assertIn("the models scale sizes by 2", self._refused())

    def test_a_card_that_changes_which_models_load_is_refused(self) -> None:
        """Of those by which ngspice changes which models a simulation loads,
        any that the extraction doesn't follow, in any case: a library's
        section that `.libsave` loads, which the copy refuses too (models_test),
        here in a copy that holds one; `.if` and its branches, of which
        ngspice keeps one; and `.cmodel`, which ngspice makes a `.model` of."""
        where = "test/libs.ref/models/spice/nfet.spice"
        for text, command in (
            (".libsave 'other.spice' tt\n", ".libsave"),
            (".IF (1)\n.model x nmos\n.ELSE\n.model y nmos\n.ENDIF\n", ".if"),
            (".if (0)\n.elseif (1)\n.model x nmos\n.endif\n", ".if"),
            (".cmodel nfet__model.9 nmos lmin=0 lmax=1 wmin=0 wmax=1\n", ".cmodel"),
        ):
            with self.subTest(command=command, text=text):
                self.setUp()
                output = self.root.copied()
                nfet = output / _VARIANT / "libs.ref/models/spice/nfet.spice"
                nfet.write_text(text + _NFET)
                with self.assertRaises(BinsError) as raised:
                    model_bins_extraction.extract(
                        _descriptor().pdk,
                        _descriptor().simulation,
                        _descriptor().cards,
                        output,
                    )
                self.assertTrue(
                    str(raised.exception).startswith(
                        f"{where}: a {command} card, by which ngspice changes which "
                        "models a simulation loads, as the extraction doesn't follow"
                    ),
                    raised.exception,
                )
        # `.if` and `.cmodel` pass the copy, which reads them as they are.
        self.setUp()
        self.root.write("libs.ref/models/spice/nfet.spice", ".if (1)\n.endif\n" + _NFET)
        self.assertIn("a .if card", self._refused())

    def test_a_library_included_whole_is_refused(self) -> None:
        """The copy keeps a library's `.lib` and `.endl` in its own file,
        which ngspice reads by its sections alone."""
        self.root.write("libs.tech/ngspice/whole.spice", ".lib x\n.endl x\n")
        self.root.write(
            "libs.tech/ngspice/corners/tt.spice", '.include "../whole.spice"\n'
        )
        self.assertEqual(
            self._refused(),
            "test/libs.tech/ngspice/whole.spice: a .lib card, which the copy of "
            "the models keeps only in a library's own file, which no simulation "
            "includes whole",
        )

    def test_a_descriptor_that_simulates_nothing_is_refused(self) -> None:
        self.assertEqual(
            self._refused(_descriptor(())),
            "the descriptor sets up no simulation that loads the models",
        )

    def test_a_file_outside_the_root_is_refused(self) -> None:
        """Which ngspice reads, where the descriptor's sections are all in
        the copy."""
        with tempfile.TemporaryDirectory() as directory:
            elsewhere = Path(directory) / "elsewhere.spice"
            elsewhere.write_text(".model elsewhere nmos\n")
            self.root.write(
                "libs.tech/ngspice/corners/tt.spice", f'.include "{elsewhere}"\n'
            )
            self.assertEqual(
                self._refused(),
                f"a simulation includes {elsewhere}, which is outside the copy of "
                "the PDK's models",
            )

    def test_a_section_that_the_copy_doesnt_hold_is_refused(self) -> None:
        self.assertEqual(
            self._refused(_descriptor(("ss",))),
            "test/libs.tech/ngspice/library.spice.ss.section isn't in the copy of "
            "the PDK's models",
        )

    def test_main_writes_the_bins(self) -> None:
        descriptor = self.root.path / "test.binpb"
        descriptor.write_bytes(_descriptor().pdk.SerializeToString())
        simulation = self.root.path / "test_simulation.binpb"
        simulation.write_bytes(_descriptor().simulation.SerializeToString())
        cards = self.root.path / "test_spice_card_format.binpb"
        cards.write_bytes(_descriptor().cards.SerializeToString())
        output = self.root.path / "bins.binpb"
        self.assertEqual(
            model_bins_extraction.main(
                [
                    f"--descriptor={descriptor}",
                    f"--simulation={simulation}",
                    f"--spice-card-format={cards}",
                    f"--models={self.root.copied()}",
                    f"--output={output}",
                ]
            ),
            0,
        )
        self.assertEqual(
            model_bins_pb2.ModelBins.FromString(output.read_bytes()), self._extract()
        )

    def test_main_fails_naming_the_pdk(self) -> None:
        descriptor = self.root.path / "test.binpb"
        descriptor.write_bytes(_descriptor(("ss",)).pdk.SerializeToString())
        simulation = self.root.path / "test_simulation.binpb"
        simulation.write_bytes(_descriptor(("ss",)).simulation.SerializeToString())
        cards = self.root.path / "test_spice_card_format.binpb"
        cards.write_bytes(_descriptor(("ss",)).cards.SerializeToString())
        output = self.root.path / "bins.binpb"
        error = io.StringIO()
        with contextlib.redirect_stderr(error):
            code = model_bins_extraction.main(
                [
                    f"--descriptor={descriptor}",
                    f"--simulation={simulation}",
                    f"--spice-card-format={cards}",
                    f"--models={self.root.copied()}",
                    f"--output={output}",
                ]
            )
        self.assertEqual(code, 1)
        self.assertEqual(
            error.getvalue(),
            "test's model bins: test/libs.tech/ngspice/library.spice.ss.section "
            "isn't in the copy of the PDK's models\n",
        )
        self.assertFalse(output.exists())


class SpiceTest(unittest.TestCase):
    def test_numbers_with_their_scales(self) -> None:
        for text, value in (
            ("1.5e-07", "1.5e-07"),
            ("0.42u", "4.2e-07"),
            ("2MEG", "2e6"),
            ("3mil", "7.62e-05"),
            ("1e-6", "1e-6"),
        ):
            with self.subTest(text):
                self.assertEqual(model_bins_extraction.number(text), Decimal(value))
        for text in ("{w}", "'1u'", "1x", ""):
            with self.subTest(text), self.assertRaises(BinsError):
                model_bins_extraction.number(text)


class HoldsTest(unittest.TestCase):
    def test_a_size_within_a_bin_inclusive(self) -> None:
        bins = model_bins_pb2.CellBins(
            cell="nfet", bins=[_bin(420, 1_000, 150, 500), _bin(420, 2_000, 500, 900)]
        )
        for width, length, held in (
            (420, 150, True),
            (1_000, 500, True),
            (2_000, 900, True),
            (1_500, 300, False),
            (419, 150, False),
            (420, 901, False),
        ):
            with self.subTest(width=width, length=length):
                self.assertEqual(model_bins.holds(bins, width, length), held)
        unbinned = model_bins_pb2.CellBins(cell="pfet", unbinned=True)
        self.assertTrue(model_bins.holds(unbinned, 1, 10**9))


if __name__ == "__main__":
    unittest.main()
