# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Validates every PDK's compiled binary protos (`<pdk>.binpb`,
`<pdk>_signoff.binpb`, `<pdk>_cell_devices.binpb`, `<pdk>_estimates.binpb` and
its split `<pdk>_<name>.binpb` parts).

The build compiles every PDK textproto with `//tools/proto:binary_proto`, which
checks protobuf syntax, types and descriptor-pool rules with no Python on the
build path. This test holds the PDK-specific semantic invariants on the
compiled binaries:

1. Every `ledare.Quantity` has both its value and its unit, and a unit of its
   field's declared `(ledare.dimension)` (`quantity.check`).
2. Conditionally required figures (`_REQUIRED`) are present wherever their
   enclosing message is set, e.g. `high_voltage_wells.limits.above` on
   `ledare.Signoff`.
3. A PDK's sign-off file (`ledare.Signoff`) answers no hazard that belongs to
   the descriptor (`ledare.DescriptorSignoff`).
"""

from __future__ import annotations

import os
import unittest
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.pdk import (
    cell_devices_pb2,
    estimates_pb2,
    pdk_pb2,
    signoff_pb2,
)
from ledare.pdk import (
    pdk as pdk_lib,
)
from ledare.pdk import (
    testing as pdk_testing,
)
from ledare.quantity import quantity
from ledare.runfiles import own_path

# Of each message, by its full name, the figures that an answer of it requires
# where it sets the field before them: a quantity has presence, so that one
# left out is told apart from 0, and a check reads it only when it measures,
# after layouts are drawn.
_REQUIRED: dict[str, tuple[tuple[str, ...], ...]] = {
    "ledare.Signoff": (("high_voltage_wells", "limits", "above"),),
}


def _descriptor(signoff: str) -> str:
    """The descriptor beside the sign-off file at path `signoff`."""
    return Path(signoff).name.removesuffix("_signoff.txtpb") + ".txtpb"


def _missing_required(message: Message, source: str, prefix: str = "") -> list[str]:
    """Each figure of `_REQUIRED` that `message`, from `source`, leaves out
    though it sets the field that holds it."""
    descriptor = message.DESCRIPTOR
    assert descriptor is not None
    found: list[str] = []
    for path in _REQUIRED.get(descriptor.full_name, ()):
        holder = message
        for name in path[:-1]:
            if not holder.HasField(name):
                break
            holder = getattr(holder, name)
        else:
            if not holder.HasField(path[-1]):
                dotted = ".".join(path)
                where = f"{prefix}.{dotted}" if prefix else dotted
                found.append(f"{source}: {where} is required")
    if isinstance(message, estimates_pb2.Estimates):
        for index, estimate in enumerate(message.estimates):
            if estimate.HasField("signoff"):
                found.extend(
                    _missing_required(
                        estimate.signoff, source, f"estimates[{index}].signoff"
                    )
                )
    elif isinstance(message, estimates_pb2.PdkEstimate):
        if message.HasField("signoff"):
            found.extend(_missing_required(message.signoff, source, "signoff"))
    return found


def _misplaced_hazards(message: signoff_pb2.Signoff, source: str) -> list[str]:
    """Each hazard that `message`, a sign-off file's `Signoff`, answers though
    the descriptor (`DescriptorSignoff`) holds it."""
    held = pdk_pb2.DescriptorSignoff.DESCRIPTOR
    assert held is not None
    found: list[str] = []
    for field, _ in message.ListFields():
        if field.name not in held.fields_by_name:
            continue
        found.append(
            f"{source}: answers {field.name}, which programs that draw or "
            f"simulate read: answer it in {_descriptor(source)}"
        )
    return found


def _layout_problems(message: pdk_pb2.Pdk, source: str) -> list[str]:
    """Layout descriptor invariants on `message`, naming `source`."""
    if not message.HasField("layout"):
        return []
    layout = message.layout
    found: list[str] = []
    if layout.latchup_mark and not layout.latchup_mark_source.strip():
        found.append(
            f"{source}: layout.latchup_mark_source is required when "
            "layout.latchup_mark is set"
        )
    if layout.HasField("fill_exclusion_limit"):
        limit = layout.fill_exclusion_limit
        if not layout.fill_exclusion:
            found.append(
                f"{source}: layout.fill_exclusion is required when "
                "layout.fill_exclusion_limit is set"
            )
        if not limit.rule.strip():
            found.append(f"{source}: layout.fill_exclusion_limit.rule is blank")
        if limit.area_nm2 <= 0:
            found.append(
                f"{source}: layout.fill_exclusion_limit.area_nm2 must be positive"
            )
    layers = {layer.name for layer in layout.layers}
    for index, seam in enumerate(layout.seam_spaces):
        for field, value in (("layer", seam.layer), ("other", seam.other)):
            if value not in layers:
                found.append(
                    f"{source}: layout.seam_spaces[{index}].{field} names "
                    f"unknown layer {value!r}"
                )
        for when_index, when in enumerate(seam.when):
            if when not in layers:
                found.append(
                    f"{source}: layout.seam_spaces[{index}].when[{when_index}] "
                    f"names unknown layer {when!r}"
                )
        if seam.space_nm <= 0:
            found.append(
                f"{source}: layout.seam_spaces[{index}].space_nm must be positive"
            )
        if not seam.rules:
            found.append(
                f"{source}: layout.seam_spaces[{index}].rules must be non-empty"
            )
        for rule_index, rule in enumerate(seam.rules):
            if not rule.strip():
                found.append(
                    f"{source}: layout.seam_spaces[{index}].rules[{rule_index}] "
                    "is blank"
                )
    cuts = {cut.name for cut in layout.cuts}
    for cap_index, cap in enumerate(layout.capacitors):
        for cut_index, forbidden in enumerate(cap.forbidden_bottom_cuts):
            if forbidden.cut not in cuts:
                found.append(
                    f"{source}: layout.capacitors[{cap_index}]"
                    f".forbidden_bottom_cuts[{cut_index}].cut names unknown "
                    f"cut {forbidden.cut!r}"
                )
            if not forbidden.rules:
                found.append(
                    f"{source}: layout.capacitors[{cap_index}]"
                    f".forbidden_bottom_cuts[{cut_index}].rules must be non-empty"
                )
            for rule_index, rule in enumerate(forbidden.rules):
                if not rule.strip():
                    found.append(
                        f"{source}: layout.capacitors[{cap_index}]"
                        f".forbidden_bottom_cuts[{cut_index}].rules[{rule_index}] "
                        "is blank"
                    )
    return found


def validate(message: Message, source: str) -> list[str]:
    """Every PDK-specific semantic problem in `message`, naming `source`."""
    problems: list[str] = []
    try:
        quantity.check(message, source)
    except quantity.QuantityError as error:
        problems.append(str(error))
    problems.extend(_missing_required(message, source))
    if isinstance(message, pdk_pb2.Pdk):
        problems.extend(_layout_problems(message, source))
    if isinstance(message, signoff_pb2.Signoff):
        problems.extend(_misplaced_hazards(message, source))
    return problems


def _read_binpb[M: Message](rlocation: str, message: M) -> M:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    message.ParseFromString(Path(located).read_bytes())
    return message


def _pdks() -> list[str]:
    raw = os.environ.get("PDKS", "")
    pdks = raw.split()
    assert pdks, "PDKS environment variable must list the PDKs to validate"
    return pdks


class CompiledPdkFilesTest(unittest.TestCase):
    """Validates every compiled PDK binary proto in `//pdks/...`."""

    def test_descriptors_are_valid(self) -> None:
        for pdk in _pdks():
            with self.subTest(pdk=pdk):
                descriptor = _read_binpb(
                    own_path(f"pdks/{pdk}/{pdk}.binpb"), pdk_pb2.Pdk()
                )
                self.assertEqual(descriptor.name, pdk)
                self.assertEqual(validate(descriptor, f"pdks/{pdk}/{pdk}.txtpb"), [])

    def test_signoff_files_are_valid(self) -> None:
        for pdk in _pdks():
            with self.subTest(pdk=pdk):
                answers = _read_binpb(
                    own_path(f"pdks/{pdk}/{pdk}_signoff.binpb"),
                    signoff_pb2.Signoff(),
                )
                self.assertEqual(
                    validate(answers, f"pdks/{pdk}/{pdk}_signoff.txtpb"), []
                )

    def test_cell_devices_files_are_valid(self) -> None:
        for pdk in _pdks():
            with self.subTest(pdk=pdk):
                devices = _read_binpb(
                    own_path(f"pdks/{pdk}/{pdk}_cell_devices.binpb"),
                    cell_devices_pb2.CellDevices(),
                )
                self.assertTrue(devices.cells, pdk)
                self.assertEqual(
                    validate(devices, f"pdks/{pdk}/{pdk}_cell_devices.txtpb"),
                    [],
                )

    def test_estimates_files_and_split_parts_are_valid(self) -> None:
        for pdk in _pdks():
            with self.subTest(pdk=pdk):
                source = f"pdks/{pdk}/{pdk}_estimates.txtpb"
                all_estimates = _read_binpb(
                    own_path(f"pdks/{pdk}/{pdk}_estimates.binpb"),
                    estimates_pb2.Estimates(),
                )
                self.assertEqual(validate(all_estimates, source), [])
                by_name = {est.name: est for est in all_estimates.estimates}
                expected_names = sorted(
                    pdk_lib.manifest_of(pdk_testing.load(pdk)).estimate_read_files
                )
                self.assertEqual(sorted(by_name), expected_names)
                for name in expected_names:
                    with self.subTest(pdk=pdk, estimate=name):
                        part = _read_binpb(
                            own_path(f"pdks/{pdk}/{pdk}_{name}.binpb"),
                            estimates_pb2.PdkEstimate(),
                        )
                        self.assertEqual(validate(part, source), [])
                        self.assertEqual(part, by_name[name])


class ValidatorTest(unittest.TestCase):
    """Focused checks of `validate` on synthetic inputs."""

    def test_a_figure_is_a_whole_quantity_of_its_fields_dimension(self) -> None:
        """A figure without its value or its unit, or in a unit of another
        dimension than its field's, fails validation naming the source and the
        field's path; one in another unit of its dimension passes."""
        source = "ledare/pdk/toy.txtpb"
        supply = 'device_classes {\n  name: "core"\n  nominal_supply { %s }\n}\n'
        valid = text_format.Parse(supply % 'value: 1800 unit: "mV"', pdk_pb2.Pdk())
        self.assertEqual(validate(valid, source), [])

        for stated, wrong in (
            ("value: 1.8", "is a quantity without its unit"),
            ('unit: "V"', "is a quantity without its value"),
            ('value: 1.8 unit: "A"', '"A" is no unit of dimension "V"'),
        ):
            with self.subTest(stated=stated):
                bad = text_format.Parse(supply % stated, pdk_pb2.Pdk())
                problems = validate(bad, source)
                self.assertEqual(len(problems), 1, problems)
                self.assertTrue(
                    problems[0].startswith(
                        f"{source}: device_classes[0].nominal_supply"
                    ),
                    problems[0],
                )
                self.assertIn(wrong, problems[0])

    def test_a_signoff_files_figures_are_checked(self) -> None:
        source = "ledare/pdk/toy_signoff.txtpb"
        bad = text_format.Parse(
            "resistor_currents {\n  limits {\n    resistors {\n"
            '      device_class: "poly"\n'
            '      at_most { value: 1 unit: "mA" }\n'
            "    }\n  }\n}\n",
            signoff_pb2.Signoff(),
        )
        problems = validate(bad, source)
        self.assertEqual(len(problems), 1, problems)
        self.assertTrue(
            problems[0].startswith(
                f"{source}: resistor_currents.limits.resistors[0].at_most: "
            ),
            problems[0],
        )
        self.assertIn('"mA" is no unit of dimension "A/m"', problems[0])

    def test_an_estimates_figures_are_checked(self) -> None:
        source = "ledare/pdk/toy_estimates.txtpb"
        bad = text_format.Parse(
            'estimates {\n  name: "estimated_a"\n'
            '  mismatch { cell: "r" coefficient { value: 1.0 unit: "V" } }\n}\n',
            estimates_pb2.Estimates(),
        )
        problems = validate(bad, source)
        self.assertEqual(len(problems), 1, problems)
        self.assertTrue(
            problems[0].startswith(f"{source}: estimates[0].mismatch.coefficient: "),
            problems[0],
        )
        self.assertIn('is no unit of dimension "%*um"', problems[0])

    def test_an_answer_without_a_figure_it_requires_fails(self) -> None:
        """The high-voltage wells' limits without the voltage that they name
        fail validation, rather than the check once it measures."""
        source = "ledare/pdk/toy_signoff.txtpb"
        rule = 'high_voltage_wells {\n  limits { well: "nwell" %s}\n}\n'
        missing = text_format.Parse(rule % "", signoff_pb2.Signoff())
        self.assertEqual(
            validate(missing, source),
            [f"{source}: high_voltage_wells.limits.above is required"],
        )
        present = text_format.Parse(
            rule % 'above { value: 1.8 unit: "V" } ', signoff_pb2.Signoff()
        )
        self.assertEqual(validate(present, source), [])

    def test_a_misplaced_hazard_in_signoff_names_descriptor(self) -> None:
        """A sign-off file answering a hazard that programs which draw or
        simulate read fails, naming the descriptor file."""
        source = "ledare/pdk/toy_signoff.txtpb"
        misplaced = text_format.Parse(
            'aging { unchecked { reason: "toy\'s" } }\n'
            'voltages { unchecked { reason: "toy\'s" } }\n',
            signoff_pb2.Signoff(),
        )
        self.assertEqual(
            validate(misplaced, source),
            [
                f"{source}: answers voltages, which programs that draw or "
                "simulate read: answer it in toy.txtpb"
            ],
        )
        valid = text_format.Parse(
            'aging { unchecked { reason: "toy\'s" } }\n',
            signoff_pb2.Signoff(),
        )
        self.assertEqual(validate(valid, source), [])

    def test_cell_devices_validates_cleanly(self) -> None:
        devices = text_format.Parse(
            'cells { cell: "nfet" devices: "m0" }\n',
            cell_devices_pb2.CellDevices(),
        )
        self.assertEqual(validate(devices, "ledare/pdk/toy_cell_devices.txtpb"), [])

    def test_latchup_mark_requires_source(self) -> None:
        source = "pdks/toy/toy.txtpb"
        missing = text_format.Parse(
            'layout { latchup_mark: "latchup_mk" }\n',
            pdk_pb2.Pdk(),
        )
        self.assertEqual(
            validate(missing, source),
            [
                f"{source}: layout.latchup_mark_source is required when "
                "layout.latchup_mark is set"
            ],
        )
        blank = text_format.Parse(
            'layout { latchup_mark: "latchup_mk" latchup_mark_source: " " }\n',
            pdk_pb2.Pdk(),
        )
        self.assertEqual(
            validate(blank, source),
            [
                f"{source}: layout.latchup_mark_source is required when "
                "layout.latchup_mark is set"
            ],
        )
        present = text_format.Parse(
            'layout { latchup_mark: "latchup_mk" latchup_mark_source: "toy 1.2" }\n',
            pdk_pb2.Pdk(),
        )
        self.assertEqual(validate(present, source), [])

    def test_fill_exclusion_limit_is_validated(self) -> None:
        source = "pdks/toy/toy.txtpb"
        bad = text_format.Parse(
            'layout { fill_exclusion_limit { rule: " " area_nm2: 0 } }\n',
            pdk_pb2.Pdk(),
        )
        self.assertEqual(
            validate(bad, source),
            [
                f"{source}: layout.fill_exclusion is required when "
                "layout.fill_exclusion_limit is set",
                f"{source}: layout.fill_exclusion_limit.rule is blank",
                f"{source}: layout.fill_exclusion_limit.area_nm2 must be positive",
            ],
        )
        valid = text_format.Parse(
            'layout {\n  fill_exclusion: "ndmy"\n'
            '  fill_exclusion_limit { rule: "DE.3" area_nm2: 15000000000 }\n}\n',
            pdk_pb2.Pdk(),
        )
        self.assertEqual(validate(valid, source), [])

    def test_seam_spaces_and_forbidden_bottom_cuts_are_validated(self) -> None:
        source = "pdks/toy/toy.txtpb"
        bad = text_format.Parse(
            "layout {\n"
            '  layers { name: "m4" }\n'
            '  seam_spaces { layer: "m4" other: "missing" space_nm: 0 when: [ "nope" ] }\n'
            '  capacitors { cell: "cap" forbidden_bottom_cuts { cut: "via3" } }\n'
            "}\n",
            pdk_pb2.Pdk(),
        )
        self.assertEqual(
            validate(bad, source),
            [
                f"{source}: layout.seam_spaces[0].other names unknown layer 'missing'",
                f"{source}: layout.seam_spaces[0].when[0] names unknown layer 'nope'",
                f"{source}: layout.seam_spaces[0].space_nm must be positive",
                f"{source}: layout.seam_spaces[0].rules must be non-empty",
                f"{source}: layout.capacitors[0].forbidden_bottom_cuts[0].cut names unknown cut 'via3'",
                f"{source}: layout.capacitors[0].forbidden_bottom_cuts[0].rules must be non-empty",
            ],
        )
        blank_rules = text_format.Parse(
            "layout {\n"
            '  layers { name: "m4" }\n'
            '  layers { name: "poly" }\n'
            '  cuts { name: "via3" }\n'
            '  seam_spaces { layer: "m4" other: "poly" space_nm: 100 rules: [ "" ] }\n'
            "  capacitors {\n"
            '    cell: "cap"\n'
            '    forbidden_bottom_cuts { cut: "via3" rules: [ "R.2", " " ] }\n'
            "  }\n"
            "}\n",
            pdk_pb2.Pdk(),
        )
        self.assertEqual(
            validate(blank_rules, source),
            [
                f"{source}: layout.seam_spaces[0].rules[0] is blank",
                f"{source}: layout.capacitors[0].forbidden_bottom_cuts[0].rules[1] is blank",
            ],
        )
        valid = text_format.Parse(
            "layout {\n"
            '  layers { name: "m4" }\n'
            '  layers { name: "poly" }\n'
            '  cuts { name: "via3" }\n'
            '  seam_spaces { layer: "m4" other: "poly" space_nm: 100 rules: [ "R.1" ] }\n'
            "  capacitors {\n"
            '    cell: "cap"\n'
            '    forbidden_bottom_cuts { cut: "via3" rules: [ "R.2" ] }\n'
            "  }\n"
            "}\n",
            pdk_pb2.Pdk(),
        )
        self.assertEqual(validate(valid, source), [])


if __name__ == "__main__":
    unittest.main()
