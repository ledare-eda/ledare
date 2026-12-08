# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Validates every PDK's compiled binary protos (`<pdk>.binpb`,
`<pdk>_cell_devices.binpb`, `<pdk>_estimates.binpb` and its split
`<pdk>_<name>.binpb` parts, and the configurations of its checks that the
build compiles: the sign-off tool's own, the matching configuration, and each
check tool's configuration as the build fills it (`CHECK_CONFIGS`), which the
PDK's sign-off file held a copy of, validated so, until step 2's 2.18).

The build compiles every PDK textproto with `//tools/proto:binary_proto`, which
checks protobuf syntax, types and descriptor-pool rules with no Python on the
build path. This test holds the PDK-specific semantic invariants on the
compiled binaries:

1. Every `ledare.Quantity` has both its value and its unit, and a unit of its
   field's declared `(ledare.dimension)` (`quantity.check`).
2. Conditionally required figures (`_REQUIRED`) are present wherever their
   enclosing message is set, e.g. `high_voltage_wells.limits.above` of an
   estimate's figures (`ledare.HazardAnswers`) or `limits.above` of the high-voltage
   wells' configuration (`ledare.HighVoltageWells`).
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
    signoff_tool_pb2,
)
from ledare.pdk import (
    pdk as pdk_lib,
)
from ledare.pdk import (
    testing as pdk_testing,
)
from ledare.quantity import quantity
from ledare.runfiles import own_path
from ledare.signoff.hot_carriers import hot_carriers_config_pb2
from ledare.signoff.matching import matching_config_pb2
from ledare.signoff.poly_currents import poly_currents_config_pb2
from ledare.signoff.voltages import voltages_config_pb2

# Each check tool's configuration of a PDK, by its kind in the test PDKs'
# table (ledare/tests/pdks.bzl), with its message: the files that its runs
# read, filled from the PDK package's estimates where the tool fills them.
_CHECK_CONFIGS: dict[str, type[Message]] = {
    "diode_bias_config": signoff_pb2.DiodeBias,
    "electromigration_config": pdk_pb2.Electromigration,
    "high_voltage_wells_config": signoff_pb2.HighVoltageWells,
    "hot_carriers_config": hot_carriers_config_pb2.HotCarriersConfig,
    "narrow_poly_config": poly_currents_config_pb2.PolyCurrentsConfig,
    "poly_currents_config": poly_currents_config_pb2.PolyCurrentsConfig,
    "preferred_resistor_currents_config": signoff_pb2.ResistorCurrents,
    "resistor_currents_config": signoff_pb2.ResistorCurrents,
    "voltages_config": voltages_config_pb2.VoltagesConfig,
}

# Of each message, by its full name, the figures that an answer of it requires
# where it sets the field before them: a quantity has presence, so that one
# left out is told apart from 0, and a check reads it only when it measures,
# after layouts are drawn.
_REQUIRED: dict[str, tuple[tuple[str, ...], ...]] = {
    "ledare.HazardAnswers": (("high_voltage_wells", "limits", "above"),),
    "ledare.HighVoltageWells": (("limits", "above"),),
}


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
    marker_layers: set[str] = set()
    for marker_index, marker in enumerate(layout.mos_markers):
        prefix = f"{source}: layout.mos_markers[{marker_index}]"
        if marker.layer not in layers:
            found.append(f"{prefix}.layer names unknown layer {marker.layer!r}")
        elif marker.layer in marker_layers:
            found.append(f"{prefix}.layer duplicates marker {marker.layer!r}")
        else:
            marker_layers.add(marker.layer)
        if marker.diffusion_enclosure_nm < 0:
            found.append(f"{prefix}.diffusion_enclosure_nm must be non-negative")
        if marker.poly_enclosure_nm < 0:
            found.append(f"{prefix}.poly_enclosure_nm must be non-negative")
        if marker.uncontacted_nm < 0:
            found.append(f"{prefix}.uncontacted_nm must be non-negative")
        for out_index, outside in enumerate(marker.outside):
            if outside.layer not in layers:
                found.append(
                    f"{prefix}.outside[{out_index}].layer names unknown layer "
                    f"{outside.layer!r}"
                )
            if outside.space_nm <= 0:
                found.append(f"{prefix}.outside[{out_index}].space_nm must be positive")
        for layer_index, override in enumerate(marker.layers):
            if override.name not in layers:
                found.append(
                    f"{prefix}.layers[{layer_index}].name names unknown layer "
                    f"{override.name!r}"
                )
            if override.min_width_nm < 0:
                found.append(
                    f"{prefix}.layers[{layer_index}].min_width_nm must be non-negative"
                )
            if override.min_space_nm < 0:
                found.append(
                    f"{prefix}.layers[{layer_index}].min_space_nm must be non-negative"
                )
        for rule_index, rule in enumerate(marker.rules):
            for field, value in (("layer", rule.layer), ("other", rule.other)):
                if value not in layers:
                    found.append(
                        f"{prefix}.rules[{rule_index}].{field} names unknown "
                        f"layer {value!r}"
                    )
        for cite_index, cite in enumerate(marker.cites):
            if not cite.strip():
                found.append(f"{prefix}.cites[{cite_index}] is blank")
    device_classes = {dc.name for dc in message.device_classes}
    seen_classes: set[str] = set()
    seen_marker_sets: set[frozenset[str]] = set()
    for class_index, mos_class in enumerate(layout.mos_classes):
        prefix = f"{source}: layout.mos_classes[{class_index}]"
        if mos_class.device_class not in device_classes:
            found.append(
                f"{prefix}.device_class names unknown device class "
                f"{mos_class.device_class!r}"
            )
        elif mos_class.device_class in seen_classes:
            found.append(
                f"{prefix}.device_class duplicates class {mos_class.device_class!r}"
            )
        else:
            seen_classes.add(mos_class.device_class)
        seen_in_entry: set[str] = set()
        for m_index, marker_name in enumerate(mos_class.markers):
            if marker_name not in marker_layers:
                found.append(
                    f"{prefix}.markers[{m_index}] names unknown marker {marker_name!r}"
                )
            elif marker_name in seen_in_entry:
                found.append(
                    f"{prefix}.markers[{m_index}] duplicates marker {marker_name!r}"
                )
            else:
                seen_in_entry.add(marker_name)
        marker_set = frozenset(mos_class.markers)
        if marker_set in seen_marker_sets:
            found.append(f"{prefix}.markers duplicates another class's marker set")
        else:
            seen_marker_sets.add(marker_set)
    return found


def _flared_source_drain_problems(message: pdk_pb2.Pdk, source: str) -> list[str]:
    """Device-class `flared_source_drain` invariants on `message`, naming `source`."""
    found: list[str] = []
    for index, device_class in enumerate(message.device_classes):
        if not device_class.HasField("flared_source_drain"):
            continue
        flared = device_class.flared_source_drain
        values = (
            flared.width_nm,
            flared.neck_nm,
            flared.end_nm,
            flared.shared_nm,
        )
        if all(value == 0 for value in values):
            continue
        prefix = f"{source}: device_classes[{index}].flared_source_drain"
        if flared.width_nm <= 0:
            found.append(f"{prefix}.width_nm must be positive")
        if flared.neck_nm <= 0:
            found.append(f"{prefix}.neck_nm must be positive")
        if flared.end_nm <= 0:
            found.append(f"{prefix}.end_nm must be positive")
        elif flared.neck_nm > 0 and flared.end_nm <= flared.neck_nm:
            found.append(f"{prefix}.end_nm must be greater than neck_nm")
        if flared.shared_nm <= 0:
            found.append(f"{prefix}.shared_nm must be positive")
        elif flared.neck_nm > 0 and flared.shared_nm <= 2 * flared.neck_nm:
            found.append(f"{prefix}.shared_nm must be greater than 2 * neck_nm")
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
        problems.extend(_flared_source_drain_problems(message, source))
        problems.extend(_layout_problems(message, source))
    return problems


def _read_binpb[M: Message](rlocation: str, message: M) -> M:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    message.ParseFromString(Path(located).read_bytes())
    return message


def _check_configs() -> list[tuple[str, str, str]]:
    """Each check tool's configuration that BUILD.bazel gives
    (`CHECK_CONFIGS`): its PDK, its kind and its path in the runfiles."""
    found = []
    for item in os.environ.get("CHECK_CONFIGS", "").split():
        pdk, kind, rlocation = item.split("|", 2)
        found.append((pdk, kind, rlocation))
    assert found, "CHECK_CONFIGS environment variable must list the configurations"
    return found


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

    def test_check_configurations_are_valid(self) -> None:
        for pdk in _pdks():
            with self.subTest(pdk=pdk):
                tool = _read_binpb(
                    own_path(f"pdks/{pdk}/signoff_tool_config_own.binpb"),
                    signoff_tool_pb2.SignoffToolConfig(),
                )
                self.assertEqual(
                    validate(tool, f"pdks/{pdk}/{pdk}_signoff_tool.txtpb"), []
                )
                matching = _read_binpb(
                    own_path(f"pdks/{pdk}/matching_config.binpb"),
                    matching_config_pb2.MatchingConfig(),
                )
                self.assertEqual(
                    validate(matching, f"pdks/{pdk}/{pdk}_matching.txtpb"), []
                )
        # Each check tool's configuration, of every kind that each PDK has.
        given = _check_configs()
        self.assertEqual(sorted({pdk for pdk, _, _ in given}), sorted(_pdks()))
        for pdk, kind, rlocation in given:
            with self.subTest(pdk=pdk, config=kind):
                self.assertIn(kind, _CHECK_CONFIGS)
                config = _read_binpb(rlocation, _CHECK_CONFIGS[kind]())
                self.assertEqual(validate(config, rlocation), [])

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

    def test_the_simulators_sets_are_ordinary_then_mismatch(self) -> None:
        """Each PDK's manifest lists the ngspice simulator's sets of models in
        the simulator's order, `ordinary` and then `mismatch`, which a
        reader's list of a pool's results follows, so that a `Stored`
        reading's position names the directory that it named before step 6
        (proposals/done/pdk_packages.md, "The map of model sets"): not in their
        names' order, which a formatter's sorting of a dict would give."""
        for pdk in _pdks():
            with self.subTest(pdk=pdk):
                manifest = pdk_lib.manifest_of(pdk_testing.load(pdk))
                self.assertEqual(
                    [found.name for found in manifest.model_sets],
                    ["ordinary", "mismatch"],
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

    def test_a_check_configuration_s_figures_are_checked(self) -> None:
        """A check tool's configuration is held to its fields' dimensions, as
        the sign-off file was: a resistor's current per µm of width in mA, a
        current, fails, naming the field."""
        source = "pdks/toy/toy_resistor_currents.txtpb"
        figure = 'limits { resistors { device_class: "poly" at_most { %s } } }'
        valid = text_format.Parse(
            figure % 'value: 1 unit: "mA/um"', signoff_pb2.ResistorCurrents()
        )
        self.assertEqual(validate(valid, source), [])
        wrong = text_format.Parse(
            figure % 'value: 1 unit: "mA"', signoff_pb2.ResistorCurrents()
        )
        problems = validate(wrong, source)
        self.assertEqual(len(problems), 1, problems)
        self.assertTrue(
            problems[0].startswith(f"{source}: limits.resistors[0].at_most"),
            problems[0],
        )
        self.assertIn('"mA" is no unit of dimension', problems[0])

    def test_an_estimate_s_hazard_figures_are_checked(self) -> None:
        source = "ledare/pdk/toy_estimate.txtpb"
        bad = text_format.Parse(
            "resistor_currents {\n  limits {\n    resistors {\n"
            '      device_class: "poly"\n'
            '      at_most { value: 1 unit: "mA" }\n'
            "    }\n  }\n}\n",
            signoff_pb2.HazardAnswers(),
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
        source = "ledare/pdk/toy_estimate.txtpb"
        rule = 'high_voltage_wells {\n  limits { well: "nwell" %s}\n}\n'
        missing = text_format.Parse(rule % "", signoff_pb2.HazardAnswers())
        self.assertEqual(
            validate(missing, source),
            [f"{source}: high_voltage_wells.limits.above is required"],
        )
        present = text_format.Parse(
            rule % 'above { value: 1.8 unit: "V" } ', signoff_pb2.HazardAnswers()
        )
        self.assertEqual(validate(present, source), [])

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

    def test_flared_source_drain_is_validated(self) -> None:
        source = "pdks/toy/toy.txtpb"
        for text in (
            'device_classes { name: "core" }\n',
            'device_classes { name: "core" flared_source_drain {} }\n',
            (
                'device_classes {\n  name: "core"\n'
                "  flared_source_drain { width_nm: 360 neck_nm: 110 end_nm: 470 shared_nm: 580 }\n"
                "}\n"
            ),
        ):
            with self.subTest(valid=text):
                self.assertEqual(
                    validate(text_format.Parse(text, pdk_pb2.Pdk()), source), []
                )

        partial = text_format.Parse(
            'device_classes { name: "core" flared_source_drain { width_nm: 360 } }\n',
            pdk_pb2.Pdk(),
        )
        self.assertEqual(
            validate(partial, source),
            [
                f"{source}: device_classes[0].flared_source_drain.neck_nm must be positive",
                f"{source}: device_classes[0].flared_source_drain.end_nm must be positive",
                f"{source}: device_classes[0].flared_source_drain.shared_nm must be positive",
            ],
        )

        negative = text_format.Parse(
            'device_classes {\n  name: "core"\n'
            "  flared_source_drain { width_nm: -1 neck_nm: -10 end_nm: 470 shared_nm: 580 }\n"
            "}\n",
            pdk_pb2.Pdk(),
        )
        self.assertEqual(
            validate(negative, source),
            [
                f"{source}: device_classes[0].flared_source_drain.width_nm must be positive",
                f"{source}: device_classes[0].flared_source_drain.neck_nm must be positive",
            ],
        )

        inconsistent_equal = text_format.Parse(
            'device_classes {\n  name: "core"\n'
            "  flared_source_drain { width_nm: 360 neck_nm: 110 end_nm: 110 shared_nm: 220 }\n"
            "}\n",
            pdk_pb2.Pdk(),
        )
        self.assertEqual(
            validate(inconsistent_equal, source),
            [
                f"{source}: device_classes[0].flared_source_drain.end_nm must be greater than neck_nm",
                f"{source}: device_classes[0].flared_source_drain.shared_nm must be greater than 2 * neck_nm",
            ],
        )

        inconsistent_less = text_format.Parse(
            'device_classes {\n  name: "core"\n'
            "  flared_source_drain { width_nm: 360 neck_nm: 110 end_nm: 100 shared_nm: 200 }\n"
            "}\n",
            pdk_pb2.Pdk(),
        )
        self.assertEqual(
            validate(inconsistent_less, source),
            [
                f"{source}: device_classes[0].flared_source_drain.end_nm must be greater than neck_nm",
                f"{source}: device_classes[0].flared_source_drain.shared_nm must be greater than 2 * neck_nm",
            ],
        )

    def test_mos_markers_and_classes_are_validated(self) -> None:
        source = "pdks/toy/toy.txtpb"
        bad = text_format.Parse(
            'device_classes { name: "core" }\n'
            'device_classes { name: "hv" }\n'
            "layout {\n"
            '  layers { name: "diff" }\n'
            '  layers { name: "dg" }\n'
            "  mos_markers {\n"
            '    layer: "missing"\n'
            "    diffusion_enclosure_nm: -1\n"
            "    poly_enclosure_nm: -2\n"
            "    uncontacted_nm: -3\n"
            '    outside { layer: "nope" space_nm: 0 }\n'
            '    layers { name: "nope" min_width_nm: -1 min_space_nm: -1 }\n'
            '    rules { layer: "diff" other: "nope" space_nm: 10 }\n'
            '    cites: [ " " ]\n'
            "  }\n"
            '  mos_markers { layer: "dg" }\n'
            '  mos_markers { layer: "dg" }\n'
            '  mos_classes { device_class: "core" }\n'
            '  mos_classes { device_class: "core" markers: [ "dg", "dg", "unknown" ] }\n'
            '  mos_classes { device_class: "nope" }\n'
            "}\n",
            pdk_pb2.Pdk(),
        )
        self.assertEqual(
            validate(bad, source),
            [
                f"{source}: layout.mos_markers[0].layer names unknown layer 'missing'",
                f"{source}: layout.mos_markers[0].diffusion_enclosure_nm must be non-negative",
                f"{source}: layout.mos_markers[0].poly_enclosure_nm must be non-negative",
                f"{source}: layout.mos_markers[0].uncontacted_nm must be non-negative",
                f"{source}: layout.mos_markers[0].outside[0].layer names unknown layer 'nope'",
                f"{source}: layout.mos_markers[0].outside[0].space_nm must be positive",
                f"{source}: layout.mos_markers[0].layers[0].name names unknown layer 'nope'",
                f"{source}: layout.mos_markers[0].layers[0].min_width_nm must be non-negative",
                f"{source}: layout.mos_markers[0].layers[0].min_space_nm must be non-negative",
                f"{source}: layout.mos_markers[0].rules[0].other names unknown layer 'nope'",
                f"{source}: layout.mos_markers[0].cites[0] is blank",
                f"{source}: layout.mos_markers[2].layer duplicates marker 'dg'",
                f"{source}: layout.mos_classes[1].device_class duplicates class 'core'",
                f"{source}: layout.mos_classes[1].markers[1] duplicates marker 'dg'",
                f"{source}: layout.mos_classes[1].markers[2] names unknown marker 'unknown'",
                f"{source}: layout.mos_classes[2].device_class names unknown device class 'nope'",
                f"{source}: layout.mos_classes[2].markers duplicates another class's marker set",
            ],
        )
        valid = text_format.Parse(
            'device_classes { name: "core" }\n'
            'device_classes { name: "hv" }\n'
            "layout {\n"
            '  layers { name: "diff" }\n'
            '  layers { name: "dg" }\n'
            "  mos_markers {\n"
            '    layer: "dg"\n'
            "    diffusion_enclosure_nm: 240\n"
            '    outside { layer: "diff" space_nm: 240 rule: "DV.3" }\n'
            '    layers { name: "diff" min_width_nm: 300 }\n'
            '    cites: [ "DV.6" ]\n'
            "  }\n"
            '  mos_classes { device_class: "core" }\n'
            '  mos_classes { device_class: "hv" markers: [ "dg" ] }\n'
            "}\n",
            pdk_pb2.Pdk(),
        )
        self.assertEqual(validate(valid, source), [])


if __name__ == "__main__":
    unittest.main()
