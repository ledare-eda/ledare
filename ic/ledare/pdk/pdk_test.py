"""Checks the PDK descriptors against the PDKs' actual files."""

from __future__ import annotations

import re
import unittest

from google.protobuf import text_format
from google.protobuf.descriptor import FieldDescriptor

from ic.ledare import units
from ic.ledare.pdk import pdk, pdk_pb2, sections, signoff, signoff_pb2
from ic.ledare.spec import conditions

_PDKS = ("sky130A", "gf180mcuD")


class DescriptorTest(unittest.TestCase):
    def test_lists_are_sorted(self) -> None:
        for name in _PDKS:
            descriptor = pdk.load(name).descriptor
            for field in (
                [c.name for c in descriptor.device_classes],
                [c.name for c in descriptor.resistor_classes],
                [c.name for c in descriptor.capacitor_classes],
                [c.name for c in descriptor.simulation.corners],
                *(
                    [p.name for p in c.passive_corners]
                    for c in descriptor.simulation.corners
                ),
            ):
                with self.subTest(pdk=name, field=field):
                    self.assertEqual(field, sorted(field))

    def test_every_pdk_has_the_standard_corners_and_core_devices(self) -> None:
        """Every PDK has the MOSFET corners that `conditions.corners()`
        names, and with each of them the passive corners that
        `conditions.passive_corners()` names."""
        for name in _PDKS:
            loaded = pdk.load(name)
            corners = loaded.descriptor.simulation.corners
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
            loaded = pdk.load(name)
            simulation = loaded.descriptor.simulation
            libraries: list[pdk_pb2.LibSection] = list(simulation.always)
            for corner in simulation.corners:
                libraries.extend(corner.libs)
                for passives in corner.passive_corners:
                    libraries.extend(passives.libs)
            for root in (pdk.models_root(loaded), pdk.mismatch_root(loaded)):
                for library in libraries:
                    own = sections.section_file(library.file, library.section)
                    with self.subTest(pdk=name, file=own):
                        self.assertTrue((root / own).is_file())
                for include in simulation.includes:
                    self.assertTrue((root / include).is_file(), include)

    def test_cells_exist_in_the_models(self) -> None:
        for name in _PDKS:
            loaded = pdk.load(name)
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

    def test_verification_files_exist(self) -> None:
        for name in _PDKS:
            loaded = pdk.load(name)
            root = pdk.root(loaded)
            verification = loaded.descriptor.verification
            self.assertTrue((root / verification.magicrc).is_file())
            self.assertTrue((root / verification.netgen_setup).is_file())
            self.assertTrue(
                verification.HasField("magic_drc")
                or verification.HasField("klayout_drc"),
                name,
            )
            if verification.HasField("klayout_drc"):
                self.assertTrue((root / verification.klayout_drc.deck).is_file())


class LookupTest(unittest.TestCase):
    def test_unknown_class_lists_alternatives(self) -> None:
        with self.assertRaisesRegex(pdk.PdkError, "has: core, thick_oxide"):
            pdk.load("sky130A").device_class("lvt")

    def test_mosfet_from_device_class(self) -> None:
        core = pdk.load("sky130A").device_class("core")
        mosfet = core.nmos(w=units.um(2.0), l=150, fingers=2)
        self.assertEqual(mosfet.cell, "sky130_fd_pr__nfet_01v8")
        self.assertEqual(mosfet.finger_width_nm, 1000)
        self.assertEqual(mosfet.fingers, 2)
        self.assertEqual(core.nominal_supply, 1.8)

    def test_mosfet_rules(self) -> None:
        core = pdk.load("gf180mcuD").device_class("core")
        with self.assertRaisesRegex(pdk.PdkError, "below the minimum 280 nm"):
            core.pmos(w=1000, l=150)
        with self.assertRaisesRegex(pdk.PdkError, "not on the 5 nm grid"):
            core.pmos(w=1001, l=280)
        with self.assertRaisesRegex(pdk.PdkError, "cannot be split into 3 fingers"):
            core.pmos(w=1000, l=280, fingers=3)

    def test_passives(self) -> None:
        sky130 = pdk.load("sky130A")
        resistor = sky130.resistor_class("poly_high").resistor(l=units.um(10))
        self.assertEqual(resistor.width_nm, 350)
        capacitor = sky130.capacitor_class("mim").capacitor(w=5000, l=5000)
        self.assertEqual(capacitor.cell, "sky130_fd_pr__cap_mim_m3_1")

    def test_grid(self) -> None:
        sky130 = pdk.load("sky130A")
        sky130.check_on_grid("width", 420)
        with self.assertRaises(pdk.PdkError):
            sky130.check_on_grid("width", 421)


class SignoffTest(unittest.TestCase):
    """A PDK's answers to what sign-off checks, its descriptor's and its
    sign-off file's (`signoff.load`, `signoff.whole`)."""

    def test_the_catalogue_is_both_files(self) -> None:
        sky130 = pdk.load("sky130A")
        answers = signoff.load(sky130)
        self.assertEqual(answers.tap_distance, sky130.descriptor.signoff.tap_distance)
        self.assertTrue(answers.HasField("antenna"))

    def test_the_descriptor_s_hazards_are_the_catalogue_s(self) -> None:
        """Each field of the descriptor's `DescriptorSignoff`,
        `IN_DESCRIPTOR`, is the catalogue's of the same name, as the protos
        declare them: its number, label, type, message and oneof, so that
        `whole` adds it to the sign-off file's answers."""
        held = pdk_pb2.DescriptorSignoff.DESCRIPTOR
        catalogue = signoff_pb2.Signoff.DESCRIPTOR
        assert held is not None and catalogue is not None

        def declared(field: FieldDescriptor) -> tuple[object, ...]:
            message = field.message_type
            oneof = field.containing_oneof
            return (
                field.number,
                field.label,
                field.type,
                None if message is None else message.full_name,
                None if oneof is None else oneof.name,
            )

        for field in held.fields:
            with self.subTest(hazard=field.name):
                same = catalogue.fields_by_name[field.name]
                self.assertEqual(declared(field), declared(same))

    def test_a_hazard_in_the_wrong_file_is_refused(self) -> None:
        """Each hazard in one file, as its readers load it: a hazard that
        programs which draw or simulate read in the descriptor, and every
        other in the sign-off file. The descriptor's message has no field
        for another, so that its compile fails on one."""
        with self.assertRaisesRegex(text_format.ParseError, 'no field named "aging"'):
            text_format.Parse("signoff { aging {} }", pdk_pb2.Pdk())
        answers = signoff_pb2.Signoff()
        answers.voltages.unchecked.reason = "toy's"
        with self.assertRaisesRegex(
            pdk.PdkError, "toy_signoff.textproto answers voltages, which programs"
        ):
            signoff.whole(pdk_pb2.Pdk(name="toy"), answers)
        descriptor = pdk_pb2.Pdk(name="toy")
        descriptor.signoff.voltages.unchecked.reason = "toy's"
        answers = signoff_pb2.Signoff()
        answers.aging.unchecked.reason = "toy's"
        whole = signoff.whole(descriptor, answers)
        self.assertEqual(
            sorted(field.name for field, _ in whole.ListFields()),
            ["aging", "voltages"],
        )


if __name__ == "__main__":
    unittest.main()
