# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks the PDK descriptors against the PDKs' actual files."""

from __future__ import annotations

import dataclasses
import os
import re
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.descriptor import FieldDescriptor

from ledare import units
from ledare.pdk import (
    manifest_pb2,
    pdk,
    pdk_pb2,
    section_files,
    signoff_pb2,
    simulator_facts_pb2,
)
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import value_in
from ledare.spec import conditions
from ledare.toolbox.ngspice import simulation as simulation_lib
from ledare.toolbox.ngspice import simulation_pb2
from ledare.toolbox.ngspice.models.mismatch_models import Restored

_PDKS = ("sky130A", "gf180mcuD")

# The PDKs' models beside the ngspice ones that Ledare simulates, which a
# mismatch that the copy puts back (`MismatchCell.restored`) is read from.
_OTHER_MODELS = "libs.tech/xyce"


class DescriptorTest(unittest.TestCase):
    def test_lists_are_sorted(self) -> None:
        for name in _PDKS:
            loaded = pdk_testing.load(name)
            descriptor = loaded.descriptor
            simulation = simulation_lib.simulation_of(loaded)
            for field in (
                [c.name for c in descriptor.device_classes],
                [c.name for c in descriptor.resistor_classes],
                [c.name for c in descriptor.capacitor_classes],
                [c.name for c in simulation.corners],
                *([p.name for p in c.passive_corners] for c in simulation.corners),
            ):
                with self.subTest(pdk=name, field=field):
                    self.assertEqual(field, sorted(field))

    def test_every_pdk_has_the_standard_corners_and_core_devices(self) -> None:
        """Every PDK has the MOSFET corners that `conditions.corners()`
        names, and with each of them the passive corners that
        `conditions.passive_corners()` names."""
        for name in _PDKS:
            loaded = pdk_testing.load(name)
            corners = simulation_lib.simulation_of(loaded).corners
            self.assertEqual([c.name for c in corners], sorted(conditions.ALL_CORNERS))
            for corner in corners:
                with self.subTest(pdk=name, corner=corner.name):
                    self.assertEqual(
                        [p.name for p in corner.passive_corners],
                        sorted(conditions.ALL_PASSIVE_CORNERS),
                    )
            loaded.device_class("core")

    def test_library_sections_are_files_of_the_copies(self) -> None:
        for name in _PDKS:
            loaded = pdk_testing.load(name)
            simulation = simulation_lib.simulation_of(loaded)
            libraries: list[simulation_pb2.LibSection] = list(simulation.always)
            for corner in simulation.corners:
                libraries.extend(corner.libs)
                for passives in corner.passive_corners:
                    libraries.extend(passives.libs)
            for root in (pdk.models_root(loaded), pdk.mismatch_root(loaded)):
                for library in libraries:
                    own = section_files.section_file(library.file, library.section)
                    with self.subTest(pdk=name, file=own):
                        self.assertTrue((root / own).is_file())
                for include in simulation.includes:
                    self.assertTrue((root / include).is_file(), include)

    def test_cells_exist_in_the_models(self) -> None:
        for name in _PDKS:
            loaded = pdk_testing.load(name)
            root = pdk.root(loaded)
            descriptor = loaded.descriptor
            model_text = "\n".join(
                path.read_text(errors="replace").lower()
                for directory in (
                    root / name / "libs.tech" / "ngspice",
                    root / name / "libs.ref",
                )
                if directory.exists()
                for path in directory.rglob("*.spice")
            ) + "\n".join(
                path.read_text(errors="replace").lower()
                for path in (root / name / "libs.tech" / "ngspice").glob("*.ngspice")
            )
            cells = [c.nmos.cell for c in descriptor.device_classes]
            cells += [c.pmos.cell for c in descriptor.device_classes]
            cells += [c.cell for c in descriptor.resistor_classes]
            cells += [c.cell for c in descriptor.capacitor_classes]
            for cell in cells:
                with self.subTest(pdk=name, cell=cell):
                    pattern = rf"(\.subckt|\.model)\s+{re.escape(cell.lower())}[\s.]"
                    self.assertRegex(model_text, pattern)

    def test_a_restored_mismatch_is_the_one_that_the_pdks_other_models_draw(
        self,
    ) -> None:
        """A mismatch that the copy of the models puts back is what the
        PDK's other models draw, as `Restored.expression` writes it, its
        pair's coefficient the figure of the simulator's configuration:
        GF180MCU's Xyce models give ppolyf_u `mis_r='agauss(0,var_r,1)'`,
        `var_r='0.7071*par_r*1e-06/par_sqrtarea'`,
        `par_sqrtarea='sqrt(par*(r_l)*(r_w))'` and `par_r=0.021` on its
        .subckt line, so that a release that changes the figure or the form
        there fails here, while its ngspice models keep their 0."""
        for name in _PDKS:
            loaded = pdk_testing.load(name)
            simulation = simulation_lib.simulation_of(loaded)
            for cell in simulation.mismatch_cells:
                if not cell.HasField("restored"):
                    continue
                restored = cell.restored
                with self.subTest(pdk=name, cell=cell.cell):
                    models = pdk.root(loaded) / name / _OTHER_MODELS
                    pattern = re.compile(
                        rf"^\.subckt\s+{re.escape(cell.cell)}\s.*$",
                        re.IGNORECASE | re.MULTILINE,
                    )
                    lines = [
                        match.group(0)
                        for path in sorted(models.rglob("*"))
                        if path.is_file()
                        for match in pattern.finditer(path.read_text(errors="replace"))
                    ]
                    self.assertTrue(lines, f"no .subckt {cell.cell} in {models}")
                    for line in lines:
                        values = {
                            key: value.strip("'")
                            for key, value in re.findall(
                                r"(\w+)\s*=\s*('[^']*'|[^\s']+)", line
                            )
                        }
                        draw = re.fullmatch(
                            r"agauss\(\s*0\s*,\s*(\w+)\s*,\s*1\s*\)",
                            values.get(restored.parameter, ""),
                        )
                        assert draw is not None, line
                        sigma = values[draw.group(1)]
                        # The coefficient, the one number that it names.
                        (pair,) = [
                            key
                            for key in re.findall(r"[A-Za-z_]\w*", sigma)
                            if _number(values.get(key, "")) is not None
                        ]
                        self.assertEqual(
                            _number(values[pair]),
                            value_in(restored.pair_coefficient, "um"),
                        )
                        # The rest by their values, but the area's
                        # parameters and the count of units, which the
                        # copy's form names too.
                        kept = {*restored.area, restored.parallel}
                        for _ in range(len(values)):
                            expanded = re.sub(
                                r"\b[A-Za-z_]\w*\b",
                                lambda word: _value(values, word.group(0), kept),
                                sigma,
                            )
                            if expanded == sigma:
                                break
                            sigma = expanded
                        form = Restored.of(
                            cell.cell,
                            restored,
                            simulation_lib.cards_of(loaded).length_unit_m,
                        )
                        self.assertEqual(
                            form.expression(),
                            f"{sigma}*mm_{restored.parameter.lower()}",
                        )

    def test_the_intervening_rows_markers_are_the_rules(self) -> None:
        """gf180mcuD's descriptor asks for a row between RES_MK or NDMY and a
        channel near it (DCF.8b and DCF.11b), at the rules' figures; sky130A's,
        whose rules ask for no such row, names no marker. The drawing
        program's `finish` holds a cell to the row where the descriptor names
        a marker, and to nothing else."""
        rows = pdk_testing.load("gf180mcuD").descriptor.layout.intervening_rows
        self.assertEqual(
            [(m.layer, m.rule) for m in rows.markers],
            [("res_mk", "DCF.8b"), ("ndmy", "DCF.11b")],
        )
        self.assertEqual(
            (rows.marker_side_nm, rows.reach_nm, rows.gap_nm), (80000, 20000, 3000)
        )
        sky = pdk_testing.load("sky130A").descriptor.layout.intervening_rows
        self.assertEqual(list(sky.markers), [])

    def test_every_resistor_class_states_its_thermal_noise_with_source(self) -> None:
        for name in _PDKS:
            descriptor = pdk_testing.load(name).descriptor
            self.assertTrue(descriptor.resistor_classes, name)
            for resistor in descriptor.resistor_classes:
                with self.subTest(pdk=name, resistor_class=resistor.name):
                    self.assertTrue(resistor.HasField("noise"))
                    self.assertTrue(resistor.noise.HasField("thermal"))
                    self.assertTrue(resistor.noise.source.strip())


def _number(text: str) -> float | None:
    """`text` as a number, or None if it isn't one."""
    try:
        return float(text)
    except ValueError:
        return None


def _value(values: dict[str, str], word: str, kept: set[str]) -> str:
    """`word` of a .subckt line's expression replaced by its value on the
    line, a number as the copy of the models writes it, unless it is one
    of `kept` or none of the line's parameters."""
    if word in kept or word not in values:
        return word
    number = _number(values[word])
    return values[word] if number is None else f"{number:.6g}"


class LookupTest(unittest.TestCase):
    def test_unknown_class_lists_alternatives(self) -> None:
        with self.assertRaisesRegex(pdk.PdkError, "has: core, thick_oxide"):
            pdk_testing.load("sky130A").device_class("lvt")

    def test_mosfet_from_device_class(self) -> None:
        core = pdk_testing.load("sky130A").device_class("core")
        mosfet = core.nmos(w=units.um(2.0), l=150, fingers=2)
        self.assertEqual(mosfet.cell, "sky130_fd_pr__nfet_01v8")
        self.assertEqual(mosfet.finger_width_nm, 1000)
        self.assertEqual(mosfet.fingers, 2)
        self.assertEqual(core.nominal_supply, 1.8)

    def test_mosfet_rules(self) -> None:
        core = pdk_testing.load("gf180mcuD").device_class("core")
        with self.assertRaisesRegex(pdk.PdkError, "below the minimum 280 nm"):
            core.pmos(w=1000, l=150)
        with self.assertRaisesRegex(pdk.PdkError, "not on the 5 nm grid"):
            core.pmos(w=1001, l=280)
        with self.assertRaisesRegex(pdk.PdkError, "cannot be split into 3 fingers"):
            core.pmos(w=1000, l=280, fingers=3)

    def test_passives(self) -> None:
        sky130 = pdk_testing.load("sky130A")
        resistor = sky130.resistor_class("poly_high").resistor(l=units.um(10))
        self.assertEqual(resistor.width_nm, 350)
        capacitor = sky130.capacitor_class("mim").capacitor(w=5000, l=5000)
        self.assertEqual(capacitor.cell, "sky130_fd_pr__cap_mim_m3_1")

    def test_mim_aspect_ratio(self) -> None:
        sky = pdk_testing.load("sky130A").capacitor_class("mim")
        self.assertEqual(sky.descriptor.max_aspect_ratio, 20)
        sky.capacitor(w=2000, l=40000)
        sky.capacitor(w=40000, l=2000)
        with self.assertRaisesRegex(pdk.PdkError, "aspect ratio at most 20"):
            sky.capacitor(w=2000, l=40005)
        with self.assertRaisesRegex(pdk.PdkError, "aspect ratio at most 20"):
            sky.capacitor(w=40005, l=2000)
        self.assertEqual(
            pdk_testing.load("gf180mcuD")
            .capacitor_class("mim")
            .descriptor.max_aspect_ratio,
            0,
        )

    def test_grid(self) -> None:
        sky130 = pdk_testing.load("sky130A")
        sky130.check_on_grid("width", 420)
        with self.assertRaises(pdk.PdkError):
            sky130.check_on_grid("width", 421)


class DescriptorSignoffTest(unittest.TestCase):
    """The descriptor's sign-off figures, which drawing and planning read."""

    def test_the_descriptor_s_hazards_are_the_estimates_messages(self) -> None:
        """Each field of the descriptor's `DescriptorSignoff`,
        `IN_DESCRIPTOR`, is the field of an estimate's figures (`HazardAnswers`) of
        the same name, as the protos declare them: its number, label, type,
        message and oneof, so that an estimate's read part, which reads it as
        a `DescriptorSignoff`, keeps its figures."""
        held = pdk_pb2.DescriptorSignoff.DESCRIPTOR
        figures = signoff_pb2.HazardAnswers.DESCRIPTOR
        assert held is not None and figures is not None

        def declared(field: FieldDescriptor) -> tuple[object, ...]:
            message = field.message_type
            oneof = field.containing_oneof
            return (
                field.number,
                field.is_repeated,
                field.is_required,
                field.type,
                None if message is None else message.full_name,
                None if oneof is None else oneof.name,
            )

        for field in held.fields:
            with self.subTest(hazard=field.name):
                same = figures.fields_by_name[field.name]
                self.assertEqual(declared(field), declared(same))

    def test_the_descriptor_holds_no_other_hazard(self) -> None:
        """The descriptor's message has no field for a hazard beyond the
        figures that drawing and planning read, so that its compile fails on
        one."""
        with self.assertRaisesRegex(text_format.ParseError, 'no field named "aging"'):
            text_format.Parse("signoff { aging {} }", pdk_pb2.Pdk())


class SimulatorFactsTest(unittest.TestCase):
    """What Ledare's planning reads of a PDK's simulator, `SimulatorFacts`,
    which its manifest names, loaded on first use (`simulator_facts_of`)."""

    def test_each_pdk_s_facts_are_its_configuration_s(self) -> None:
        """The facts that the ngspice simulator's package writes of the
        configuration (ledare/toolbox/ngspice/facts) state what the
        configuration does."""
        for name in _PDKS:
            with self.subTest(pdk=name):
                loaded = pdk_testing.load(name)
                facts = pdk.simulator_facts_of(loaded)
                simulation = simulation_lib.simulation_of(loaded)
                self.assertEqual(facts.samples, simulation.monte_carlo_session or 1)
                self.assertEqual(
                    [(c.name, list(c.passive_corners)) for c in facts.corners],
                    [
                        (c.name, [p.name for p in c.passive_corners])
                        for c in simulation.corners
                    ],
                )
                expected_res_groups = (
                    [["hh", "hl"], ["lh", "ll"]] if name == "gf180mcuD" else []
                )
                expected_cap_groups = (
                    [["hh", "lh"], ["hl", "ll"]] if name == "gf180mcuD" else []
                )
                for corner in facts.corners:
                    self.assertEqual(
                        [list(g.passive_corners) for g in corner.resistor_only_groups],
                        expected_res_groups,
                    )
                    self.assertEqual(
                        [list(g.passive_corners) for g in corner.capacitor_only_groups],
                        expected_cap_groups,
                    )
                self.assertEqual(
                    list(facts.mismatch_cells),
                    [c.cell for c in simulation.mismatch_cells],
                )
                self.assertEqual(
                    [(a.cell, a.coefficient) for a in facts.added],
                    [
                        (c.cell, c.added.coefficient)
                        for c in simulation.mismatch_cells
                        if c.HasField("added")
                    ],
                )
                # Loaded once: the same message again.
                self.assertIs(pdk.simulator_facts_of(loaded), facts)

    def test_a_pdk_without_a_simulator_has_no_facts(self) -> None:
        """A manifest without a simulator names no facts, and a PDK of no
        manifest has none to load."""
        descriptor = pdk_pb2.Pdk(name="custom")
        bare = pdk.Pdk(
            descriptor,
            _manifest=manifest_pb2.PdkManifest(
                name="custom", path_kind=manifest_pb2.PdkManifest.EXEC_PATH
            ),
        )
        with self.assertRaisesRegex(FileNotFoundError, "has no simulator_facts"):
            pdk.simulator_facts_of(bare)
        with self.assertRaisesRegex(FileNotFoundError, "has no PDK manifest"):
            pdk.simulator_facts_of(pdk.Pdk(descriptor))

    def test_a_sample_s_session_is_of_the_facts_samples(self) -> None:
        """A Monte Carlo sample's session and its place in it
        (`Condition.monte_carlo_session`) are of the facts' samples a
        session, 1 where they state none, whatever the configuration
        says."""
        loaded = pdk_testing.load("sky130A")
        for samples, expected in (
            (3, [(0, 0), (0, 1), (0, 2), (1, 0)]),
            (0, [(0, 0), (1, 0), (2, 0), (3, 0)]),
        ):
            with self.subTest(samples=samples):
                given = dataclasses.replace(
                    loaded, _facts=simulator_facts_pb2.SimulatorFacts(samples=samples)
                )
                found = [
                    condition.monte_carlo_session
                    for condition in conditions.monte_carlo(4).resolve(given)
                    if condition.sample
                ]
                self.assertEqual(found, expected)


class ManifestTest(unittest.TestCase):
    """`EXEC_PATH` manifests resolve relative paths strictly against the
    current working directory, never by canonicalizing the manifest or
    searching an execution root."""

    def test_exec_path_fails_when_missing_from_working_directory(self) -> None:
        with tempfile.TemporaryDirectory() as root_str:
            root = Path(root_str)
            execroot = root / "execroot"
            bin_dir = execroot / "out" / "cfg" / "bin"
            manifest_dir = bin_dir / "pdks" / "custom"
            descriptor = bin_dir / "ledare" / "pdk" / "custom.binpb"
            pdk_root = execroot / "external" / "custom_repo"
            root_marker = pdk_root / "PDK_ROOT"
            lyp = execroot / "other_pkg" / "custom.lyp"
            manifest_dir.mkdir(parents=True)
            descriptor.parent.mkdir(parents=True)
            pdk_root.mkdir(parents=True)
            lyp.parent.mkdir(parents=True)
            descriptor.write_bytes(pdk_pb2.Pdk(name="custom").SerializeToString())
            root_marker.write_bytes(b"")
            lyp.write_text("<layer-properties/>", encoding="utf-8")

            manifest = manifest_pb2.PdkManifest(
                name="custom",
                path_kind=manifest_pb2.PdkManifest.EXEC_PATH,
                descriptor="out/cfg/bin/ledare/pdk/custom.binpb",
                root="external/custom_repo/PDK_ROOT",
                layer_properties="other_pkg/custom.lyp",
            )
            real_manifest = manifest_dir / "custom_manifest.binpb"
            real_manifest.write_bytes(manifest.SerializeToString())

            # A sandbox containing only a symlink to the manifest (without the
            # descriptor, root marker, or layer properties) must fail rather
            # than follow the symlink back into the real execution root.
            sandbox = root / "sandbox"
            sandbox_manifest = (
                sandbox
                / "out"
                / "cfg"
                / "bin"
                / "pdks"
                / "custom"
                / "custom_manifest.binpb"
            )
            sandbox_manifest.parent.mkdir(parents=True)
            sandbox_manifest.symlink_to(real_manifest)

            previous_cwd = Path.cwd()
            self.addCleanup(os.chdir, previous_cwd)
            os.chdir(sandbox)
            with self.assertRaisesRegex(FileNotFoundError, "does not exist"):
                pdk.from_manifest(sandbox_manifest)

            # Even when the descriptor is declared in the sandbox, missing
            # root marker and layer properties must fail rather than resolve
            # from the real execroot.
            sandbox_descriptor = (
                sandbox / "out" / "cfg" / "bin" / "ledare" / "pdk" / "custom.binpb"
            )
            sandbox_descriptor.parent.mkdir(parents=True)
            sandbox_descriptor.symlink_to(descriptor)
            loaded = pdk.from_manifest(sandbox_manifest)
            self.assertEqual(loaded.name, "custom")
            with self.assertRaisesRegex(FileNotFoundError, "does not exist"):
                pdk.root(loaded)
            with self.assertRaisesRegex(FileNotFoundError, "does not exist"):
                pdk.layer_properties_path(loaded)

            # Relative exec paths succeed when present in the working directory.
            os.chdir(execroot)
            loaded = pdk.from_manifest(real_manifest)
            self.assertEqual(loaded.name, "custom")
            self.assertEqual(pdk.root(loaded), Path("external/custom_repo"))
            self.assertEqual(
                pdk.layer_properties_path(loaded), Path("other_pkg/custom.lyp")
            )


if __name__ == "__main__":
    unittest.main()
