"""Tests for ledare.exceptions and ledare.exceptions_extract."""

from __future__ import annotations

import ast
import io
import re
import tempfile
import unittest
from collections.abc import Collection, Mapping, Sequence
from contextlib import redirect_stderr
from pathlib import Path

from python.runfiles import runfiles

from ledare import exceptions, exceptions_extract, exceptions_pb2

_WHY = "a test of the exceptions file"
_SOURCE = "blocks/example/example_exceptions.txtpb"


def _read_runfile(path: str) -> str:
    files = runfiles.Create()
    located = files.Rlocation(f"_main/{path}") if files is not None else None
    if located is None:
        raise FileNotFoundError(path)
    return Path(located).read_text(encoding="utf-8")


def _load_listing_bzl() -> tuple[
    dict[str, exceptions.CheckSpec],
    dict[str, list[str]],
    dict[str, list[str]],
]:
    """Parses CHECKS, GUIDELINE_CHECKS, and GUIDELINE_MATCHING_RULES from listing.bzl."""
    source = _read_runfile("ledare/listing.bzl")
    tree = ast.parse(source)
    checks: dict[str, exceptions.CheckSpec] = {}
    guideline_checks: dict[str, list[str]] = {}
    guideline_matching_rules: dict[str, list[str]] = {}

    for node in tree.body:
        if not isinstance(node, ast.Assign) or len(node.targets) != 1:
            continue
        target = node.targets[0]
        if not isinstance(target, ast.Name):
            continue
        if target.id == "CHECKS" and isinstance(node.value, ast.Dict):
            for key_node, val_node in zip(
                node.value.keys, node.value.values, strict=True
            ):
                assert isinstance(key_node, ast.Constant) and isinstance(
                    key_node.value, str
                )
                assert isinstance(val_node, ast.Call)
                kwargs: dict[str, bool] = {}
                for kw in val_node.keywords:
                    if kw.arg in ("figure", "layout", "opt_out", "spec", "unfinished"):
                        assert isinstance(kw.value, ast.Constant) and isinstance(
                            kw.value.value, bool
                        )
                        kwargs[kw.arg] = kw.value.value
                checks[key_node.value] = exceptions.CheckSpec(**kwargs)
        elif target.id == "GUIDELINE_CHECKS":
            value = ast.literal_eval(node.value)
            assert isinstance(value, dict)
            guideline_checks = value
        elif target.id == "GUIDELINE_MATCHING_RULES":
            value = ast.literal_eval(node.value)
            assert isinstance(value, dict)
            guideline_matching_rules = value

    return checks, guideline_checks, guideline_matching_rules


_CHECKS, _GUIDELINE_CHECKS, _GUIDELINE_MATCHING_RULES = _load_listing_bzl()
_KNOWN_PDKS = ("gf180mcuD", "sky130A")


def _problems(
    text: str,
    *,
    target: str = "t",
    processes: Sequence[str] = _KNOWN_PDKS,
    readers: Mapping[str, exceptions.TargetSpec] | None = None,
    checks: Mapping[str, exceptions.CheckSpec] = _CHECKS,
    guideline_checks: Mapping[str, Collection[str]] = _GUIDELINE_CHECKS,
    guideline_matching_rules: Mapping[str, Collection[str]] = _GUIDELINE_MATCHING_RULES,
    known_pdks: Collection[str] | None = _KNOWN_PDKS,
    layout: bool = True,
    spec: bool = True,
    unfinished_pdks: Collection[str] = (),
    item_checks: Mapping[str, exceptions.ItemValidator] | None = None,
) -> list[str]:
    resolved_readers = (
        readers
        if readers is not None
        else {
            target: exceptions.TargetSpec(
                processes=tuple(processes), layout=layout, spec=spec
            )
        }
    )
    return exceptions.parse_problems(
        text,
        source=_SOURCE,
        target=target,
        readers=resolved_readers,
        checks=checks,
        guideline_checks=guideline_checks,
        guideline_matching_rules=guideline_matching_rules,
        known_pdks=known_pdks,
        unfinished_pdks=unfinished_pdks,
        item_checks=item_checks,
    )


def _ab_readers(
    a_processes: Sequence[str] = _KNOWN_PDKS,
    b_processes: Sequence[str] = _KNOWN_PDKS,
    *,
    a_layout: bool = True,
    a_spec: bool = True,
    b_layout: bool = True,
    b_spec: bool = True,
) -> dict[str, exceptions.TargetSpec]:
    return {
        "a": exceptions.TargetSpec(
            processes=tuple(a_processes), layout=a_layout, spec=a_spec
        ),
        "b": exceptions.TargetSpec(
            processes=tuple(b_processes), layout=b_layout, spec=b_spec
        ),
    }


def _entry_text(
    *,
    kind: str = "known_violation",
    check: str = "electromigration",
    pdk: str = "gf180mcuD",
    item: str = "vdd: m3",
    at_most: str | None = "1.3",
    why: str = _WHY,
) -> str:
    at_most_part = f" at_most: {at_most}" if at_most is not None else ""
    return (
        'target: "t"\n'
        f"{kind} {{\n"
        f'  check: "{check}"\n'
        f'  pdk: "{pdk}"\n'
        f'  why: "{why}"\n'
        f'  item {{ name: "{item}"{at_most_part} }}\n'
        "}\n"
    )


class ParityTest(unittest.TestCase):
    def test_item_checks_matches_listing_bzl_exactly(self) -> None:
        self.assertEqual(set(exceptions.ITEM_CHECKS), set(_CHECKS))
        self.assertEqual(len(exceptions.ITEM_CHECKS), 29)


class ItemFormsTest(unittest.TestCase):
    def _assert_one(self, problems: Sequence[str], *parts: str) -> None:
        self.assertEqual(len(problems), 1, f"expected 1 problem, got {problems!r}")
        self.assertRegex(
            problems[0],
            rf"^{re.escape(_SOURCE)}:[1-9][0-9]*: ",
            f"missing <path>:<line>: prefix in {problems[0]!r}",
        )
        for part in parts:
            self.assertIn(part, problems[0])

    def test_well_formed_entries(self) -> None:
        text = """\
target: "t"
known_violation {
  check: "electromigration"
  pdk: "gf180mcuD"
  why: "a test of the exceptions file"
  item { name: "X1/mid: via1" at_most: 2 }
  item { name: "vdd: m3" at_most: 1.3 }
}
known_violation {
  check: "drops"
  pdk: "sky130A"
  why: "a test of the exceptions file"
  item { name: "M10/M9" }
}
known_violation {
  check: "matching"
  pdk: "sky130A"
  why: "a test of the exceptions file"
  item { name: "M2/M1: same diffusion lengths" }
  item { name: "X1/X3:M1/M2: no unrelated conductors" }
}
known_violation {
  check: "symmetry"
  pdk: "sky130A"
  why: "a test of the exceptions file"
  item { name: "M1/M2: same coupling" }
  item { name: "capacitance between M1.d and vss" }
  item { name: "resistance on vss between M1.s and the pin (2 paths)" }
}
"""
        self.assertEqual(_problems(text), [])

    def test_unfinished_checks_well_formed_and_mismatches(self) -> None:
        text = """\
target: "t"
known_violation {
  check: "antenna"
  pdk: "gf180mcuD"
  why: "w"
  item { name: "ANT.16_i_ANT.2" }
}
known_violation {
  check: "drc"
  pdk: "gf180mcuD"
  why: "w"
  item { name: "M1.1" }
}
known_violation {
  check: "postlayout"
  pdk: "gf180mcuD"
  why: "w"
  item { name: "delay: energy" }
}
known_violation {
  check: "antenna"
  pdk: "sky130A"
  why: "w"
  item { name: "Antenna violation detected at plane metal1" }
}
known_violation {
  check: "drc"
  pdk: "sky130A"
  why: "w"
  item { name: "Metal1 width < 0.14um (met1.1)" }
}
known_violation {
  check: "postlayout"
  pdk: "sky130A"
  why: "w"
  item { name: "offset: offset_3sigma" }
  item { name: "slewing: slew rate: rising" }
}
"""
        self.assertEqual(_problems(text, unfinished_pdks=("gf180mcuD", "sky130A")), [])
        # Undeclared unfinished PDK cites the line of the offending item.
        self._assert_one(
            _problems(text, unfinished_pdks=("sky130A",)),
            f"{_SOURCE}:6:",
            "gf180mcuD",
            "unfinished",
        )
        # Declared unfinished PDK without any unfinished check listed fails.
        self._assert_one(
            _problems(
                _entry_text(check="electromigration", item="vdd: m3", at_most="1.3"),
                unfinished_pdks=("gf180mcuD",),
            ),
            f"{_SOURCE}:1:",
            "declares unfinished on gf180mcuD",
        )

    def test_unfinished_narrowed_to_other_target_does_not_mark_this_target(
        self,
    ) -> None:
        text = """\
target: "a"
target: "b"
known_violation {
  check: "drc"
  pdk: "gf180mcuD"
  target: "b"
  why: "w"
  item { name: "M1.1" }
}
"""
        self.assertEqual(
            _problems(text, target="a", readers=_ab_readers(), unfinished_pdks=()), []
        )
        self.assertEqual(
            _problems(
                text,
                target="b",
                readers=_ab_readers(),
                unfinished_pdks=("gf180mcuD",),
            ),
            [],
        )
        self._assert_one(
            _problems(text, target="b", readers=_ab_readers(), unfinished_pdks=()),
            f"{_SOURCE}:8:",
            "unfinished",
        )

    def test_unknown_and_opt_out_checks(self) -> None:
        self._assert_one(
            _problems(
                _entry_text(
                    check="mismatches",
                    pdk="sky130A",
                    item="M1/M2: dummies",
                    at_most=None,
                )
            ),
            f"{_SOURCE}:3:",
            "'mismatches' is no check",
            "antenna, butted_taps",
        )
        self._assert_one(
            _problems('target: "t"\nunchecked { check: "lvs" why: "w" }\n'),
            f"{_SOURCE}:2:",
            "'lvs' is no check",
        )
        for check in (
            "matching",
            "symmetry",
            "antenna",
            "drc",
            "postlayout",
            "tap_distance",
            "well_bias",
            "device_sizes",
        ):
            self._assert_one(
                _problems(f'target: "t"\nunchecked {{ check: "{check}" why: "w" }}\n'),
                f"{_SOURCE}:2:",
                f"{check} can't be unchecked",
            )
        self._assert_one(
            _problems(
                _entry_text(
                    check="aging", pdk="sky130A", item="vdd: via1", at_most=None
                )
            ),
            "'aging' is no check",
        )

    def test_tap_contacts_and_contact_coverage(self) -> None:
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="tap_contacts",
                    pdk="gf180mcuD",
                    item="M1",
                    at_most="1.2",
                )
            ),
            "the tap_contacts item 'M1' isn't a region as the check names it",
        )
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="tap_contacts",
                    pdk="gf180mcuD",
                    item="n-well of X1.M1",
                    at_most="1.2",
                )
            ),
            "isn't a region as the check names it",
        )
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="contact_coverage",
                    pdk="sky130A",
                    item="vdd",
                    at_most="1.2",
                )
            ),
            "isn't a net and a layer",
        )
        for check, item in (
            ("tap_contacts", "substrate"),
            ("tap_contacts", "n-well of X1:M7"),
            ("contact_coverage", "vdd: diff"),
        ):
            self.assertEqual(
                _problems(
                    _entry_text(
                        kind="guideline_decline",
                        check=check,
                        pdk="sky130A",
                        item=item,
                        at_most="1.2",
                    )
                ),
                [],
            )

    def test_mos_capacitor_area_and_speed_critical_fanout(self) -> None:
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="mos_capacitor_area",
                    pdk="gf180mcuD",
                    item="M1",
                    at_most="1.2",
                )
            ),
            "the mos_capacitor_area item 'M1' isn't the item as the check names it",
        )
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="mos_capacitor_area",
                    pdk="gf180mcuD",
                    item="MOS capacitors",
                    at_most=None,
                )
            ),
            "has no at_most",
        )
        self.assertEqual(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="mos_capacitor_area",
                    pdk="gf180mcuD",
                    item="MOS capacitors",
                    at_most="1.2",
                )
            ),
            [],
        )
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="speed_critical_fanout",
                    pdk="gf180mcuD",
                    item="X1:clk",
                    at_most="1.2",
                )
            ),
            "the speed_critical_fanout item 'X1:clk' isn't a net as the check names it",
        )
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="speed_critical_fanout",
                    pdk="gf180mcuD",
                    item="clk",
                    at_most=None,
                )
            ),
            "has no at_most",
        )
        for item in ("clk", "X1/clk"):
            self.assertEqual(
                _problems(
                    _entry_text(
                        kind="guideline_decline",
                        check="speed_critical_fanout",
                        pdk="gf180mcuD",
                        item=item,
                        at_most="1.2",
                    )
                ),
                [],
            )

    def test_routing_over_resistors_butted_and_source_taps(self) -> None:
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="routing_over_resistors",
                    pdk="sky130A",
                    item="XX1.R1",
                    at_most=None,
                )
            ),
            "isn't a device as the check names it",
        )
        self.assertEqual(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="routing_over_resistors",
                    pdk="sky130A",
                    item="X1:R1",
                    at_most=None,
                )
            ),
            [],
        )
        for check in ("butted_taps", "source_tap_distance"):
            self.assertEqual(
                _problems(
                    _entry_text(
                        kind="guideline_decline",
                        check=check,
                        pdk="gf180mcuD",
                        item="M3",
                        at_most=None,
                    )
                ),
                [],
            )
            self._assert_one(
                _problems(
                    _entry_text(
                        kind="guideline_decline",
                        check=check,
                        pdk="gf180mcuD",
                        item="X1/M3",
                        at_most=None,
                    )
                ),
                "isn't a device as the check names it",
            )

    def test_guard_rings(self) -> None:
        for item in (
            "pair_ring: metal",
            "pair_ring: left contacts",
            "pair_ring: top width",
            "pair_ring: bottom room",
            "pair_ring: right contacts",
        ):
            self.assertEqual(
                _problems(
                    _entry_text(
                        kind="guideline_decline",
                        check="guard_rings",
                        pdk="gf180mcuD",
                        item=item,
                        at_most=None,
                    )
                ),
                [],
            )
        for item in (
            "pair_ring",
            "pair_ring: north contacts",
            "pair_ring: top spacing",
            "pair ring: metal",
            "X1:pair_ring: metal",
        ):
            self._assert_one(
                _problems(
                    _entry_text(
                        kind="guideline_decline",
                        check="guard_rings",
                        pdk="gf180mcuD",
                        item=item,
                        at_most=None,
                    )
                ),
                "isn't a ring and what falls short",
            )

    def test_counted_checks_redundant_cuts_and_u_shaped_diffusion(self) -> None:
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="redundant_cuts",
                    pdk="sky130A",
                    item="vdd",
                    at_most="2",
                )
            ),
            "isn't a net and a layer",
        )
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="redundant_cuts",
                    pdk="sky130A",
                    item="vdd: mcon",
                    at_most=None,
                )
            ),
            "needs at_most as the positive exact count of its stated single cuts",
        )
        for bad_count in (
            "0",
            "-2",
            "1.5",
            "1.0",
            "2.0",
            "1e1",
            "inf",
            "nan",
            "9007199254740993",
        ):
            self._assert_one(
                _problems(
                    _entry_text(
                        kind="guideline_decline",
                        check="redundant_cuts",
                        pdk="sky130A",
                        item="vdd: mcon",
                        at_most=bad_count,
                    )
                ),
                f"{_SOURCE}:6:",
                "needs at_most as the positive exact count of its stated single cuts",
            )
        # 2^53 is the largest consecutive exact integer in IEEE 754 double.
        self.assertEqual(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="redundant_cuts",
                    pdk="sky130A",
                    item="vdd: mcon",
                    at_most="9007199254740992",
                )
            ),
            [],
        )
        self.assertEqual(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="redundant_cuts",
                    pdk="sky130A",
                    item="vdd: mcon",
                    at_most="2",
                )
            ),
            [],
        )

        # u_shaped_diffusion
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="u_shaped_diffusion",
                    pdk="gf180mcuD",
                    item="M7/MD7",
                    at_most=None,
                )
            ),
            "needs at_most as the positive exact count of its Us",
        )
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="u_shaped_diffusion",
                    pdk="gf180mcuD",
                    item="MD7/M7",
                    at_most="1",
                )
            ),
            "in order of their names",
        )
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="u_shaped_diffusion",
                    pdk="gf180mcuD",
                    item="M7/M7",
                    at_most="1",
                )
            ),
            "in order of their names",
        )
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="u_shaped_diffusion",
                    pdk="gf180mcuD",
                    item="X1:M7",
                    at_most="1",
                )
            ),
            "isn't a device of the block's own cell",
        )
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="u_shaped_diffusion",
                    pdk="gf180mcuD",
                    item="M7/MD7",
                    at_most="2.0",
                )
            ),
            "needs at_most as the positive exact count of its Us",
        )
        for item in ("M7/MD7", "vss"):
            self.assertEqual(
                _problems(
                    _entry_text(
                        kind="guideline_decline",
                        check="u_shaped_diffusion",
                        pdk="gf180mcuD",
                        item=item,
                        at_most="2",
                    )
                ),
                [],
            )

    def test_matched_cuts(self) -> None:
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="matched_cuts",
                    pdk="sky130A",
                    item="M1",
                    at_most="2.0",
                )
            ),
            "isn't a device and a cut's layer",
        )
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="matched_cuts",
                    pdk="sky130A",
                    item="X1/M3: contact",
                    at_most="2.0",
                )
            ),
            "isn't a device as the check names it",
        )
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="matched_cuts",
                    pdk="sky130A",
                    item="M1: contact",
                    at_most=None,
                )
            ),
            "at_most",
        )
        for item in ("M1: contact", "X1:M3: via1", "X1/X3:R2: contact"):
            self.assertEqual(
                _problems(
                    _entry_text(
                        kind="guideline_decline",
                        check="matched_cuts",
                        pdk="sky130A",
                        item=item,
                        at_most="6.0",
                    )
                ),
                [],
            )

    def test_figure_at_most_and_custom_rules(self) -> None:
        self._assert_one(
            _problems(_entry_text(at_most=None)),
            "has no at_most",
            "which electromigration holds",
        )
        for bad in ("1", "1.0", "0.5", "-1.2", "inf", "-inf", "nan"):
            self._assert_one(
                _problems(_entry_text(at_most=bad)),
                f"{_SOURCE}:6:",
                "not a finite number above 1",
            )

        custom_checks = {
            "circuit": exceptions.CheckSpec(
                figure=False, layout=False, opt_out=True, spec=False, unfinished=False
            ),
            "rules": exceptions.CheckSpec(
                figure=False, layout=True, opt_out=False, spec=False, unfinished=False
            ),
        }
        custom_validators: dict[str, exceptions.ItemValidator] = {
            "circuit": lambda _item: None,
            "rules": lambda item: None if ": " in item else "isn't a group and a rule",
        }
        self.assertEqual(
            _problems(
                _entry_text(check="rules", item="M1/M2: dummies", at_most=None),
                checks=custom_checks,
                item_checks=custom_validators,
            ),
            [],
        )
        self._assert_one(
            _problems(
                _entry_text(check="rules", item="M1/M2: dummies", at_most="1.3"),
                checks=custom_checks,
                item_checks=custom_validators,
            ),
            "has at_most, but rules holds no PDK's figure",
        )
        self._assert_one(
            _problems(
                _entry_text(check="rules", item="M1/M2", at_most=None),
                checks=custom_checks,
                item_checks=custom_validators,
            ),
            "'M1/M2' isn't a group and a rule",
        )
        self._assert_one(
            _problems(
                'target: "t"\nunchecked { check: "rules" why: "w" }\n',
                checks=custom_checks,
                item_checks=custom_validators,
            ),
            "rules can't be unchecked: the check always has something to read",
        )
        # Non-layout check works when layout=False.
        self.assertEqual(
            _problems(
                _entry_text(check="circuit", item="M1: V_GS", at_most=None),
                checks=custom_checks,
                item_checks=custom_validators,
                layout=False,
            ),
            [],
        )
        self.assertEqual(
            _problems(
                'target: "t"\nunchecked { check: "circuit" why: "w" }\n',
                checks=custom_checks,
                item_checks=custom_validators,
                layout=False,
            ),
            [],
        )

    def test_net_and_layer_forms_and_pipe_allowed(self) -> None:
        for item in (
            "vdd",
            "vdd m3",
            "vdd:m3",
            ": m3",
            "vdd: ",
            "vdd : m3",
            "vdd:  m3",
            "vdd: m 3",
        ):
            self._assert_one(
                _problems(_entry_text(item=item)),
                "isn't a net and a layer",
                '"vdd: m3"',
            )
        # `|` in item and `\n` / `|` in why are allowed in the textproto format.
        self.assertEqual(
            _problems(_entry_text(item="v|dd: m3", why="line1 | ok\\nline2")), []
        )

    def test_whitespace_parity_with_listing_bzl_and_multiline_drc_item(self) -> None:
        # listing.bzl checks literal `" " in ...` (not arbitrary Unicode/ASCII
        # whitespace), so internal tabs match Starlark's behavior while literal
        # spaces are refused.
        for check, item, at_most, unfinished in (
            ("electromigration", "vdd: m\\t3", "1.3", ()),
            ("high_voltage_wells", "v\\tdd", None, ()),
            ("device_sizes", "M1\\tA", None, ("gf180mcuD",)),
            ("matching", "M1\\tA/M2: dummies", None, ()),
            ("postlayout", "delay\\t1: energy", None, ("gf180mcuD",)),
        ):
            self.assertEqual(
                _problems(
                    _entry_text(check=check, item=item, at_most=at_most),
                    unfinished_pdks=unfinished,
                ),
                [],
                f"expected internal tab parity for {check} item {item!r}",
            )
        # Free-form DRC rule item with an internal newline survives extraction.
        multiline_drc = (
            'target: "t"\n'
            "known_violation {\n"
            '  check: "drc"\n'
            '  pdk: "sky130A"\n'
            '  why: "multiline deck description"\n'
            '  item { name: "Metal1 width\\nrule (met1.1)" }\n'
            "}\n"
        )
        extracted = exceptions.parse_and_extract(
            multiline_drc,
            source=_SOURCE,
            target="t",
            readers={"t": exceptions.TargetSpec(processes=_KNOWN_PDKS)},
            checks=_CHECKS,
            guideline_checks=_GUIDELINE_CHECKS,
            guideline_matching_rules=_GUIDELINE_MATCHING_RULES,
            known_pdks=_KNOWN_PDKS,
            unfinished_pdks=("sky130A",),
        )
        drc_items = extracted.checks[("sky130A", "drc")].items
        self.assertEqual([it.name for it in drc_items], ["Metal1 width\nrule (met1.1)"])

    def test_voltages(self) -> None:
        for item in (
            "fn: overshoot",
            "M1.d: PMOS forward bias",
            "X1:mid: overshoot",
            "X1/X3:mid: NMOS forward bias",
            "M3: V_GS",
            "X1:M3: reverse V_DB",
            "X1/X3:M3: V_DS",
            "R1: V_AB",
            "core: supply",
        ):
            self.assertEqual(
                _problems(
                    _entry_text(
                        check="voltages", pdk="sky130A", item=item, at_most="1.02"
                    )
                ),
                [],
            )
        for item in (
            "M3: V_BS",
            "M3: v_gs",
            "M 3: V_GS",
            ": V_GS",
            "M3: reverse",
            "fn: forward",
        ):
            self._assert_one(
                _problems(
                    _entry_text(
                        check="voltages", pdk="sky130A", item=item, at_most="1.02"
                    )
                ),
                "isn't a device and a quantity",
                '"M3: V_GS"',
                '"core: supply"',
                '"fn: overshoot"',
            )
        for item in ("fn: forward bias", "fn: pmos forward bias"):
            self._assert_one(
                _problems(
                    _entry_text(
                        check="voltages", pdk="sky130A", item=item, at_most="1.02"
                    )
                ),
                "the causes NMOS forward bias, PMOS forward bias, overshoot",
            )
        for item in (
            "XX1.M3: V_GS",
            "X1/M3: V_GS",
            "X1:: V_GS",
            "/X1:M3: V_GS",
            "X1//X3:M3: V_GS",
            "X1:X3:M3: V_GS",
        ):
            self._assert_one(
                _problems(
                    _entry_text(
                        check="voltages", pdk="sky130A", item=item, at_most="1.02"
                    )
                ),
                "which isn't a device as the check names it",
                '"X1:M3"',
            )
        for item in (
            "X1/mid: overshoot",
            "X1:: overshoot",
            "/X1:mid: overshoot",
            "X1//X3:mid: overshoot",
            "X1:X3:mid: overshoot",
            "XX1.X3:mid: PMOS forward bias",
            "f n: overshoot",
        ):
            self._assert_one(
                _problems(
                    _entry_text(
                        check="voltages", pdk="sky130A", item=item, at_most="1.02"
                    )
                ),
                "isn't a node as the check names it",
                '"X1:mid"',
            )
        for item in ("fn", "M3", "X1:mid"):
            self._assert_one(
                _problems(
                    _entry_text(
                        check="voltages", pdk="sky130A", item=item, at_most="1.02"
                    )
                ),
                "isn't a node and a cause",
                '"fn: overshoot"',
                "NMOS forward bias, PMOS forward bias, overshoot",
            )
        self._assert_one(
            _problems(
                _entry_text(
                    check="voltages", pdk="sky130A", item="M3: V_GS", at_most=None
                )
            ),
            "has no at_most",
            "which voltages holds",
        )
        self.assertEqual(
            _problems('target: "t"\nunchecked { check: "voltages" why: "w" }\n'), []
        )
        self._assert_one(
            _problems(
                'target: "t"\nunchecked { check: "voltages" why: "w" }\n',
                layout=False,
            ),
            "t's voltages can't be unchecked: t has no layout",
        )

    def test_resistor_and_poly_and_high_voltage_and_hot_carriers(self) -> None:
        for check, kind in (
            ("resistor_currents", "known_violation"),
            ("preferred_resistor_currents", "guideline_decline"),
        ):
            for item in ("R1", "X1:R1", "X1/X3:R1"):
                self.assertEqual(
                    _problems(
                        _entry_text(
                            kind=kind,
                            check=check,
                            pdk="sky130A",
                            item=item,
                            at_most="1.2",
                        )
                    ),
                    [],
                )
            for item in (
                "R1: V_AB",
                "R 1",
                "XX1.R1",
                "X1/R1",
                "X1:",
                "/X1:R1",
                "X1//X3:R1",
                "X1:X3:R1",
            ):
                self._assert_one(
                    _problems(
                        _entry_text(
                            kind=kind,
                            check=check,
                            pdk="sky130A",
                            item=item,
                            at_most="1.2",
                        )
                    ),
                    "isn't a device as the check names it",
                    '"X1:M3"',
                )
            self._assert_one(
                _problems(
                    _entry_text(
                        kind=kind,
                        check=check,
                        pdk="sky130A",
                        item="R1",
                        at_most=None,
                    )
                ),
                "has no at_most",
                f"which {check} holds",
            )
            self.assertEqual(
                _problems(f'target: "t"\nunchecked {{ check: "{check}" why: "w" }}\n'),
                [],
            )
            self._assert_one(
                _problems(
                    f'target: "t"\nunchecked {{ check: "{check}" why: "w" }}\n',
                    layout=False,
                ),
                f"t's {check} can't be unchecked: t has no layout",
            )

        for check in ("poly_currents", "narrow_poly"):
            for item in ("vdd", "X1/mid", "X1/X3/mid"):
                self.assertEqual(
                    _problems(
                        _entry_text(
                            check=check, pdk="gf180mcuD", item=item, at_most="1.2"
                        )
                    ),
                    [],
                )
            for item in ("vdd: poly", "X1:mid", "v dd", "/vdd"):
                self._assert_one(
                    _problems(
                        _entry_text(
                            check=check, pdk="gf180mcuD", item=item, at_most="1.2"
                        )
                    ),
                    "isn't a net as the check names it",
                    '"X1/mid"',
                )
            self._assert_one(
                _problems(
                    _entry_text(check=check, pdk="gf180mcuD", item="vdd", at_most=None)
                ),
                "has no at_most",
                f"which {check} holds",
            )
            self.assertEqual(
                _problems(f'target: "t"\nunchecked {{ check: "{check}" why: "w" }}\n'),
                [],
            )

        # high_voltage_wells
        for item in ("vdd", "X1/mid", "X1/X3/mid"):
            self.assertEqual(
                _problems(
                    _entry_text(
                        check="high_voltage_wells",
                        pdk="sky130A",
                        item=item,
                        at_most=None,
                    )
                ),
                [],
            )
        for item in ("vdd: nwell", "X1:mid", "v dd", "/vdd", "X1//mid"):
            self._assert_one(
                _problems(
                    _entry_text(
                        check="high_voltage_wells",
                        pdk="sky130A",
                        item=item,
                        at_most=None,
                    )
                ),
                "isn't a net as the check names it",
            )
        self._assert_one(
            _problems(
                _entry_text(
                    check="high_voltage_wells",
                    pdk="sky130A",
                    item="vdd",
                    at_most="1.2",
                )
            ),
            "has at_most, but high_voltage_wells holds no PDK's figure",
        )
        self.assertEqual(
            _problems(
                'target: "t"\nunchecked { check: "high_voltage_wells" why: "w" }\n'
            ),
            [],
        )

        # hot_carriers
        for item in (
            "M3: V_DS",
            "X1:M3: bidirectional",
            "X1/X3:M3: V_DS",
            "M3: aging-critical",
        ):
            self.assertEqual(
                _problems(
                    _entry_text(
                        kind="guideline_decline",
                        check="hot_carriers",
                        pdk="gf180mcuD",
                        item=item,
                        at_most="2.1",
                    )
                ),
                [],
            )
        for item in ("M3", "M3: V_GS", "M3: forward"):
            self._assert_one(
                _problems(
                    _entry_text(
                        kind="guideline_decline",
                        check="hot_carriers",
                        pdk="gf180mcuD",
                        item=item,
                        at_most="2.1",
                    )
                ),
                "isn't a device and a finding",
                "the findings are V_DS, bidirectional, aging-critical",
            )
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="hot_carriers",
                    pdk="gf180mcuD",
                    item="XX1.M3: V_DS",
                    at_most="2.1",
                )
            ),
            "names XX1.M3, which isn't a device as the check names it",
        )
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="hot_carriers",
                    pdk="gf180mcuD",
                    item="M3: V_DS",
                    at_most=None,
                )
            ),
            "has no at_most",
            "which hot_carriers holds",
        )
        self.assertEqual(
            _problems('target: "t"\nunchecked { check: "hot_carriers" why: "w" }\n'),
            [],
        )

    def test_diode_bias_undeclinable(self) -> None:
        for item in ("D1", "X1:D1"):
            self._assert_one(
                _problems(
                    _entry_text(
                        check="diode_bias", pdk="gf180mcuD", item=item, at_most=None
                    )
                ),
                "is a diode that its rule",
                "which no block accepts",
                "estimate_overrides",
            )
        self.assertFalse(
            exceptions.is_guideline_item(
                "gf180mcuD",
                "diode_bias",
                "D1",
                _GUIDELINE_CHECKS,
                _GUIDELINE_MATCHING_RULES,
            )
        )
        self.assertFalse(
            exceptions.is_guideline_item(
                "sky130A",
                "diode_bias",
                "D1",
                _GUIDELINE_CHECKS,
                _GUIDELINE_MATCHING_RULES,
            )
        )
        self.assertEqual(
            _problems('target: "t"\nunchecked { check: "diode_bias" why: "w" }\n'),
            [],
        )
        self._assert_one(
            _problems(
                'target: "t"\nunchecked { check: "diode_bias" why: "w" }\n',
                layout=False,
            ),
            "t's diode_bias can't be unchecked: t has no layout",
        )

    def test_matching_symmetry_and_drops(self) -> None:
        for item in (
            "M1/M2",
            "M1/M2 dummies",
            "M1/M2:dummies",
            "M1: dummies",
            "M1/M2: ",
            "M1 /M2: dummies",
            "M1//M2: dummies",
            "X1:: dummies",
        ):
            self._assert_one(
                _problems(_entry_text(check="matching", item=item, at_most=None)),
                f"the matching item {item!r} isn't a matched group and a rule",
                '"M1/M2: dummies"',
            )
        self._assert_one(
            _problems(
                _entry_text(check="matching", item="M1/M2: same coupling", at_most=None)
            ),
            "lists the same coupling, which the symmetry check compares: list it under symmetry",
        )
        self._assert_one(
            _problems(
                _entry_text(check="matching", item="M1/M2: same drops", at_most=None)
            ),
            "lists the same drops, a check of their own: list the group, M1/M2, under drops",
        )
        self._assert_one(
            _problems(
                _entry_text(check="symmetry", item="M1/M2: same drops", at_most=None)
            ),
            "list the group, M1/M2, under drops",
        )
        for item in (
            "M1/M2",
            "coupling between M1.d and vss",
            "M1/M2 same coupling",
        ):
            self._assert_one(
                _problems(_entry_text(check="symmetry", item=item, at_most=None)),
                f"the symmetry item {item!r} isn't a parasitic as the report names it",
                'nor a matched group and a rule, "M1/M2: same coupling"',
            )
        for item in ("M1/M2: same drops", "M1", "M1 / M2", "M1/M2/"):
            self._assert_one(
                _problems(_entry_text(check="drops", item=item, at_most=None)),
                f'the drops item {item!r} isn\'t a matched group, as the check names them: "M1/M2"',
            )
        for check, item in (
            ("drops", "X1:M1/M2"),
            ("symmetry", "X1/X3:M1/M2: same coupling"),
        ):
            self._assert_one(
                _problems(_entry_text(check=check, item=item, at_most=None)),
                f"the {check} item {item!r} is a placed block's group, which the symmetry test compares in its own block",
            )
        self._assert_one(
            _problems(_entry_text(check="drops", item="M1/M2", at_most="1.5")),
            "has at_most, but drops holds no PDK's figure, only rules",
        )

    def test_devices_tap_distance_well_bias_device_sizes(self) -> None:
        for item in ("M3", "X1/X3:M3", "XC:M3", "dummy1"):
            self.assertEqual(
                _problems(
                    _entry_text(
                        check="tap_distance", pdk="sky130A", item=item, at_most="1.4"
                    ),
                    unfinished_pdks=("sky130A",),
                ),
                [],
            )
        for item in (
            "XC/M3",
            "X1/X3/M3",
            "XXC.M3",
            "XC:M3.d",
            "M3 M4",
            ":M3",
            "XC:",
            "XC//X1:M3",
            "XC:X1/M3",
            "A:B:M3",
            "M3: diffusion",
        ):
            self._assert_one(
                _problems(
                    _entry_text(
                        check="tap_distance", pdk="sky130A", item=item, at_most="1.4"
                    ),
                    unfinished_pdks=("sky130A",),
                ),
                f"the tap_distance item {item!r} isn't a device as the check names it",
            )
        self._assert_one(
            _problems(
                _entry_text(
                    check="tap_distance", pdk="sky130A", item="M3", at_most=None
                ),
                unfinished_pdks=("sky130A",),
            ),
            "has no at_most",
        )
        # well_bias (guideline on both PDKs)
        for item in ("M1", "X1/X3:M1"):
            self.assertEqual(
                _problems(
                    _entry_text(
                        kind="guideline_decline",
                        check="well_bias",
                        pdk="gf180mcuD",
                        item=item,
                        at_most=None,
                    )
                ),
                [],
            )
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="well_bias",
                    pdk="gf180mcuD",
                    item="M1",
                    at_most="1.4",
                )
            ),
            "has at_most, but well_bias holds no PDK's figure, only rules",
        )
        # device_sizes (unfinished rule)
        for item in ("C1", "X1/X3:M1"):
            self.assertEqual(
                _problems(
                    _entry_text(
                        check="device_sizes", pdk="sky130A", item=item, at_most=None
                    ),
                    unfinished_pdks=("sky130A",),
                ),
                [],
            )
        self._assert_one(
            _problems(
                _entry_text(
                    check="device_sizes", pdk="sky130A", item="C1", at_most="1.4"
                ),
                unfinished_pdks=("sky130A",),
            ),
            "has at_most, but device_sizes holds no PDK's figure, only rules",
        )

    def test_drc_antenna_postlayout_forms_and_layout_spec_flags(self) -> None:
        for check in ("drc", "antenna"):
            for item in ("", " M1.1", "M1.1 "):
                self._assert_one(
                    _problems(
                        _entry_text(check=check, item=item, at_most=None),
                        unfinished_pdks=("gf180mcuD",),
                    ),
                    f"the {check} item {item!r} isn't a rule as the DRC test prints it",
                )
        for item in (
            "delay",
            "delay:energy",
            "test delay: energy",
            ": energy",
            "delay: ",
            "delay:  energy",
            "delay: energy ",
        ):
            self._assert_one(
                _problems(
                    _entry_text(check="postlayout", item=item, at_most=None),
                    unfinished_pdks=("gf180mcuD",),
                ),
                f"the postlayout item {item!r} isn't a test of the spec and an expectation",
            )
        self._assert_one(
            _problems(
                _entry_text(check="drc", item="M1.1", at_most=None),
                layout=False,
                unfinished_pdks=("gf180mcuD",),
            ),
            "t has no layout, which drc would read",
        )
        self._assert_one(
            _problems(
                _entry_text(check="postlayout", item="delay: energy", at_most=None),
                spec=False,
                unfinished_pdks=("gf180mcuD",),
            ),
            "t has no spec, whose reports postlayout would read",
        )
        self.assertEqual(
            _problems(
                _entry_text(check="drc", item="M1.1", at_most=None),
                spec=False,
                unfinished_pdks=("gf180mcuD",),
            ),
            [],
        )


class ValidationRulesTest(unittest.TestCase):
    def _assert_one(self, problems: Sequence[str], *parts: str) -> None:
        self.assertEqual(len(problems), 1, f"expected 1 problem, got {problems!r}")
        self.assertRegex(problems[0], rf"^{re.escape(_SOURCE)}:[1-9][0-9]*: ")
        for part in parts:
            self.assertIn(part, problems[0])

    def test_top_level_target_rules(self) -> None:
        self._assert_one(
            _problems(""),
            f"{_SOURCE}:1:",
            "no top-level target",
        )
        self._assert_one(
            _problems('target: " "\n', target=" "),
            f"{_SOURCE}:1:",
            "blank or has spaces",
        )
        self._assert_one(
            _problems('target: "t"\ntarget: "t"\n'),
            f"{_SOURCE}:2:",
            "duplicate top-level target 't'",
        )
        # Missing reader in top-level targets.
        self._assert_one(
            _problems('target: "a"\n', target="a", readers=_ab_readers()),
            f"{_SOURCE}:1:",
            "target 'b' is not listed in top-level targets",
        )
        # Stale / deleted target in top-level targets -> rejected at its line.
        self._assert_one(
            _problems('target: "t"\ntarget: "stale"\n', target="t"),
            f"{_SOURCE}:2:",
            "top-level target 'stale' does not read this exceptions file",
        )
        # Both stale target and missing reader reported together.
        both = _problems('target: "other"\n', target="t")
        self.assertEqual(len(both), 2)
        self.assertIn("top-level target 'other' does not read", both[0])
        self.assertIn("target 't' is not listed in top-level targets", both[1])

    def test_entry_and_item_target_narrowing_and_dead_targets(self) -> None:
        # Unknown target on entry.
        text = """\
target: "a"
known_violation {
  check: "matching"
  target: "missing"
  why: "w"
  item { name: "M1/M2: dummies" }
}
"""
        self._assert_one(
            _problems(text, target="a"),
            f"{_SOURCE}:4:",
            "names target 'missing', which is not in top-level targets",
        )

        # Duplicate target on entry.
        text = """\
target: "a"
known_violation {
  check: "matching"
  target: "a"
  target: "a"
  why: "w"
  item { name: "M1/M2: dummies" }
}
"""
        self._assert_one(
            _problems(text, target="a"),
            f"{_SOURCE}:5:",
            "lists target 'a' more than once",
        )

        # Unknown target on item.
        text = """\
target: "a"
known_violation {
  check: "matching"
  why: "w"
  item { name: "M1/M2: dummies" target: "a" }
  item { name: "M3/M4: dummies" target: "nope" }
}
"""
        self._assert_one(
            _problems(text, target="a"),
            f"{_SOURCE}:6:",
            "names target 'nope', which is not in top-level targets",
        )

        # Duplicate target on item.
        text = """\
target: "a"
known_violation {
  check: "matching"
  why: "w"
  item { name: "M1/M2: dummies" target: "a" target: "a" }
}
"""
        self._assert_one(
            _problems(text, target="a"),
            f"{_SOURCE}:5:",
            "lists target 'a' more than once",
        )

        # Item target not a subset of enclosing entry's targets.
        text = """\
target: "a"
target: "b"
known_violation {
  check: "matching"
  target: "a"
  why: "w"
  item { name: "M1/M2: dummies" target: "a" }
  item { name: "M3/M4: dummies" target: "b" }
}
"""
        self._assert_one(
            _problems(text, target="a", readers=_ab_readers()),
            f"{_SOURCE}:8:",
            "not among its entry's targets (a)",
        )

        # Dead entry target: entry covers a and b (implicitly), all items narrowed to a.
        text = """\
target: "a"
target: "b"
known_violation {
  check: "matching"
  why: "w"
  item { name: "M1/M2: dummies" target: "a" }
}
"""
        self._assert_one(
            _problems(text, target="a", readers=_ab_readers()),
            f"{_SOURCE}:3:",
            "applies to target 'b', which receives no items",
        )

        # Dead entry target when entry explicitly names b.
        text = """\
target: "a"
target: "b"
known_violation {
  check: "matching"
  target: "a"
  target: "b"
  why: "w"
  item { name: "M1/M2: dummies" target: "a" }
}
"""
        self._assert_one(
            _problems(text, target="a", readers=_ab_readers()),
            f"{_SOURCE}:6:",
            "applies to target 'b', which receives no items",
        )

    def test_pdk_validation_and_cross_target_pdks(self) -> None:
        # Duplicate pdk.
        text = """\
target: "t"
known_violation {
  check: "matching"
  pdk: "gf180mcuD"
  pdk: "gf180mcuD"
  why: "w"
  item { name: "M1/M2: dummies" }
}
"""
        self._assert_one(
            _problems(text),
            f"{_SOURCE}:5:",
            "lists pdk 'gf180mcuD' more than once",
        )

        # Unknown pdk (not in known_pdks).
        text = """\
target: "t"
known_violation {
  check: "matching"
  pdk: "ihp-sg13g2"
  why: "w"
  item { name: "M1/M2: dummies" }
}
"""
        self._assert_one(
            _problems(text),
            f"{_SOURCE}:4:",
            "unknown pdk 'ihp-sg13g2'",
        )

        # Known PDK not supported by this target.
        text = """\
target: "t"
known_violation {
  check: "matching"
  pdk: "sky130A"
  why: "w"
  item { name: "M1/M2: dummies" }
}
"""
        self._assert_one(
            _problems(text, processes=("gf180mcuD",)),
            f"{_SOURCE}:4:",
            "t has no parameters on sky130A, only on gf180mcuD",
        )

        # Known PDK used only by another target in a shared file is accepted
        # when that target supports it.
        disjoint_readers = _ab_readers(
            a_processes=("gf180mcuD",), b_processes=("sky130A",)
        )
        text = """\
target: "a"
target: "b"
known_violation {
  check: "matching"
  pdk: "sky130A"
  target: "b"
  why: "w"
  item { name: "M1/M2: dummies" }
}
"""
        self.assertEqual(_problems(text, target="a", readers=disjoint_readers), [])

        # Shared entry spanning two targets with disjoint PDKs: succeeds for
        # both targets and each extracts only its own PDK.
        shared_disjoint = """\
target: "a"
target: "b"
known_violation {
  check: "matching"
  pdk: "gf180mcuD"
  pdk: "sky130A"
  why: "shared across disjoint PDKs"
  item { name: "M1/M2: dummies" }
}
"""
        ext_a = exceptions.parse_and_extract(
            shared_disjoint,
            source=_SOURCE,
            target="a",
            readers=disjoint_readers,
            checks=_CHECKS,
            guideline_checks=_GUIDELINE_CHECKS,
            guideline_matching_rules=_GUIDELINE_MATCHING_RULES,
            known_pdks=_KNOWN_PDKS,
        )
        ext_b = exceptions.parse_and_extract(
            shared_disjoint,
            source=_SOURCE,
            target="b",
            readers=disjoint_readers,
            checks=_CHECKS,
            guideline_checks=_GUIDELINE_CHECKS,
            guideline_matching_rules=_GUIDELINE_MATCHING_RULES,
            known_pdks=_KNOWN_PDKS,
        )
        self.assertEqual(
            [it.name for it in ext_a.checks[("gf180mcuD", "matching")].items],
            ["M1/M2: dummies"],
        )
        self.assertNotIn(("sky130A", "matching"), ext_a.checks)
        self.assertEqual(
            [it.name for it in ext_b.checks[("sky130A", "matching")].items],
            ["M1/M2: dummies"],
        )
        self.assertNotIn(("gf180mcuD", "matching"), ext_b.checks)

        # Shared entry listing a PDK that NO target in entry_targets supports ->
        # rejected at that pdk's line.
        neither_supports_sky = _ab_readers(
            a_processes=("gf180mcuD",), b_processes=("gf180mcuD",)
        )
        self._assert_one(
            _problems(shared_disjoint, target="a", readers=neither_supports_sky),
            f"{_SOURCE}:6:",
            "none of targets (a, b) has parameters on sky130A",
        )

        # Shared entry where one target in entry_targets supports NONE of the
        # entry's listed PDKs -> rejected.
        only_gf_entry = """\
target: "a"
target: "b"
known_violation {
  check: "matching"
  pdk: "gf180mcuD"
  why: "w"
  item { name: "M1/M2: dummies" }
}
"""
        self._assert_one(
            _problems(only_gf_entry, target="a", readers=disjoint_readers),
            f"{_SOURCE}:3:",
            "target 'b' supports none of the entry's PDKs (gf180mcuD)",
        )

        # Cross-reader validation catches layout=False / duplicate / unchecked
        # conflicts on another reader even when extracting for `a`.
        self._assert_one(
            _problems(
                """\
target: "a"
target: "b"
known_violation {
  check: "matching"
  target: "b"
  why: "w"
  item { name: "M1/M2: dummies" }
}
""",
                target="a",
                readers=_ab_readers(b_layout=False),
            ),
            f"{_SOURCE}:4:",
            "b has no layout, which matching would read",
        )
        self._assert_one(
            _problems(
                """\
target: "a"
target: "b"
known_violation {
  check: "matching"
  pdk: "gf180mcuD"
  target: "b"
  why: "w1"
  item { name: "M1/M2: dummies" }
}
known_violation {
  check: "matching"
  pdk: "gf180mcuD"
  target: "b"
  why: "w2"
  item { name: "M1/M2: dummies" }
}
""",
                target="a",
                readers=_ab_readers(),
            ),
            f"{_SOURCE}:15:",
            "b on gf180mcuD lists matching's 'M1/M2: dummies' more than once (first at line 8)",
        )

        self._assert_one(
            _problems(
                """\
target: "a"
target: "b"
unchecked {
  check: "drops"
  target: "b"
  why: "no DC"
}
known_violation {
  check: "drops"
  pdk: "gf180mcuD"
  target: "b"
  why: "w"
  item { name: "M1/M2" }
}
""",
                target="a",
                readers=_ab_readers(),
            ),
            f"{_SOURCE}:9:",
            "unchecked says that drops has nothing to read for b",
        )
        self._assert_one(
            _problems(
                """\
target: "a"
target: "b"
guideline_decline {
  guideline: "DFM.2"
  pdk: "gf180mcuD"
  target: "b"
  why: "first"
  output { name: "DFM.2_Metal3" count: 1 }
}
guideline_decline {
  guideline: "DFM.2"
  pdk: "gf180mcuD"
  target: "b"
  why: "second"
  output { name: "DFM.2_Metal2" count: 1 }
}
""",
                target="a",
                readers=_ab_readers(),
            ),
            f"{_SOURCE}:11:",
            "b on gf180mcuD lists guideline 'DFM.2' more than once (first at line 4)",
        )
        with self.assertRaises(ValueError):
            _problems('target: "a"\n', target="missing", readers=_ab_readers())

        # Unknown PDK on another target's entry is still refused.
        text = """\
target: "a"
target: "b"
known_violation {
  check: "matching"
  pdk: "bogusPDK"
  target: "b"
  why: "w"
  item { name: "M1/M2: dummies" }
}
"""
        self._assert_one(
            _problems(text, target="a", readers=disjoint_readers),
            f"{_SOURCE}:5:",
            "unknown pdk 'bogusPDK'",
        )

    def test_rule_vs_guideline_separation(self) -> None:
        # Guideline check in known_violation -> refused.
        self._assert_one(
            _problems(
                _entry_text(
                    kind="known_violation",
                    check="well_bias",
                    pdk="gf180mcuD",
                    item="M1",
                    at_most=None,
                )
            ),
            f"{_SOURCE}:6:",
            "known_violation on gf180mcuD lists guideline well_bias's 'M1'; use guideline_decline",
        )
        # Rule check in guideline_decline -> refused.
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="electromigration",
                    pdk="gf180mcuD",
                    item="vdd: m3",
                    at_most="1.3",
                )
            ),
            f"{_SOURCE}:6:",
            "guideline_decline on gf180mcuD lists rule electromigration's 'vdd: m3'; use known_violation",
        )
        # Matching guideline rule `non-minimum size` in known_violation -> refused.
        self._assert_one(
            _problems(
                _entry_text(
                    kind="known_violation",
                    check="matching",
                    pdk="sky130A",
                    item="M1/M2: non-minimum size",
                    at_most=None,
                )
            ),
            "known_violation on sky130A lists guideline matching's 'M1/M2: non-minimum size'; use guideline_decline",
        )
        # Matching PDK-specific guideline rule: `same well` is guideline on gf180mcuD, rule on sky130A.
        self.assertEqual(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="matching",
                    pdk="gf180mcuD",
                    item="M1/M2: same well",
                    at_most=None,
                )
            ),
            [],
        )
        self.assertEqual(
            _problems(
                _entry_text(
                    kind="known_violation",
                    check="matching",
                    pdk="sky130A",
                    item="M1/M2: same well",
                    at_most=None,
                )
            ),
            [],
        )
        self._assert_one(
            _problems(
                _entry_text(
                    kind="guideline_decline",
                    check="matching",
                    pdk="sky130A",
                    item="M1/M2: same well",
                    at_most=None,
                )
            ),
            "guideline_decline on sky130A lists rule matching's 'M1/M2: same well'; use known_violation",
        )
        # Explicit PDK on another target's entry still catches rule/guideline mix-up.
        text = """\
target: "a"
target: "b"
known_violation {
  check: "well_bias"
  pdk: "gf180mcuD"
  target: "b"
  why: "w"
  item { name: "M1" }
}
"""
        self._assert_one(
            _problems(text, target="a", readers=_ab_readers()),
            f"{_SOURCE}:8:",
            "known_violation on gf180mcuD lists guideline well_bias's 'M1'; use guideline_decline",
        )

    def test_package_deck_guideline_and_output_rules(self) -> None:
        valid = """\
target: "t"
guideline_decline {
  guideline: "DFM.2"
  pdk: "gf180mcuD"
  why: "w"
  output { name: "DFM.2_Metal3" count: 2 }
  output { name: "DFM.2_Metal2" count: 1 }
}
"""
        self.assertEqual(_problems(valid), [])

        # Both check and guideline set (rejected by proto `oneof subject` at line).
        self._assert_one(
            _problems(
                'target: "t"\nguideline_decline {\n  check: "well_bias"\n  guideline: "DFM.2"\n  why: "w"\n}\n'
            ),
            f"{_SOURCE}:4:",
            "subject",
        )
        # Empty `check: ""` together with `guideline: "DFM.2"` is also rejected by `oneof`.
        self._assert_one(
            _problems(
                'target: "t"\nguideline_decline {\n  check: ""\n  guideline: "DFM.2"\n  why: "w"\n  output { name: "DFM.2_Metal3" count: 1 }\n}\n'
            ),
            f"{_SOURCE}:4:",
            "subject",
        )
        # Duplicate scalar assignments (even starting from default 0 / "") are
        # rejected by explicit `optional` presence with exact line numbers.
        self._assert_one(
            _problems(
                'target: "t"\nguideline_decline {\n  guideline: "DFM.2"\n  pdk: "gf180mcuD"\n  why: "w"\n  output {\n    name: "DFM.2_Metal3"\n    count: 0\n    count: 2\n  }\n}\n'
            ),
            f"{_SOURCE}:9:",
            "count",
        )
        self._assert_one(
            _problems(
                'target: "t"\nknown_violation {\n  check: "matching"\n  why: ""\n  why: "real"\n  item { name: "M1/M2: dummies" }\n}\n'
            ),
            f"{_SOURCE}:5:",
            "why",
        )
        # Neither check nor guideline set.
        self._assert_one(
            _problems('target: "t"\nguideline_decline { why: "w" }\n'),
            "must set either check or guideline",
        )
        # known_violation with guideline or output.
        self._assert_one(
            _problems(
                'target: "t"\nknown_violation {\n  guideline: "DFM.2"\n  why: "w"\n}\n'
            ),
            f"{_SOURCE}:3:",
            "known_violation may not set guideline",
        )
        self._assert_one(
            _problems(
                'target: "t"\nknown_violation { check: "matching" why: "w" item { name: "M1/M2: dummies" } output { name: "X_1" count: 1 } }\n'
            ),
            "known_violation may not set output",
        )
        # guideline_decline with check and output.
        self._assert_one(
            _problems(
                'target: "t"\nguideline_decline { check: "well_bias" pdk: "gf180mcuD" why: "w" item { name: "M1" } output { name: "X_1" count: 1 } }\n'
            ),
            "guideline_decline with check may not set output",
        )
        # guideline set to a check key.
        self._assert_one(
            _problems(
                'target: "t"\nguideline_decline { guideline: "well_bias" pdk: "gf180mcuD" why: "w" output { name: "well_bias_1" count: 1 } }\n'
            ),
            "names check 'well_bias' in guideline; use check instead",
        )
        # untrimmed guideline.
        self._assert_one(
            _problems(
                'target: "t"\nguideline_decline { guideline: " DFM.2" pdk: "gf180mcuD" why: "w" output { name: " DFM.2_M3" count: 1 } }\n'
            ),
            "is blank or has spaces at its ends",
        )
        # guideline with item instead of output.
        self._assert_one(
            _problems(
                'target: "t"\nguideline_decline { guideline: "DFM.2" pdk: "gf180mcuD" why: "w" item { name: "M1" } output { name: "DFM.2_M3" count: 1 } }\n'
            ),
            "guideline_decline with guideline may not set item; use output",
        )
        # guideline without output.
        self._assert_one(
            _problems(
                'target: "t"\nguideline_decline { guideline: "DFM.2" pdk: "gf180mcuD" why: "w" }\n'
            ),
            "needs at least one output",
        )
        # output not starting with <guideline>_.
        self._assert_one(
            _problems(
                'target: "t"\nguideline_decline { guideline: "DFM.2" pdk: "gf180mcuD" why: "w" output { name: "DFM.3_M3" count: 1 } }\n'
            ),
            "must start with 'DFM.2_'",
        )
        # duplicate output name.
        self._assert_one(
            _problems(
                'target: "t"\nguideline_decline {\n  guideline: "DFM.2"\n  pdk: "gf180mcuD"\n  why: "w"\n  output { name: "DFM.2_M3" count: 1 }\n  output { name: "DFM.2_M3" count: 2 }\n}\n'
            ),
            f"{_SOURCE}:7:",
            "duplicate output 'DFM.2_M3'",
        )
        # count < 1.
        self._assert_one(
            _problems(
                'target: "t"\nguideline_decline { guideline: "DFM.2" pdk: "gf180mcuD" why: "w" output { name: "DFM.2_M3" count: 0 } }\n'
            ),
            "needs a positive count, got 0",
        )
        # layout=False refuses package-deck guideline.
        self._assert_one(
            _problems(valid, layout=False),
            "t has no layout, which guideline 'DFM.2' would read",
        )
        # Duplicate (pdk, guideline) for same target.
        dup_g = """\
target: "t"
guideline_decline {
  guideline: "DFM.2"
  pdk: "gf180mcuD"
  why: "first"
  output { name: "DFM.2_Metal3" count: 2 }
}
guideline_decline {
  guideline: "DFM.2"
  pdk: "gf180mcuD"
  why: "second"
  output { name: "DFM.2_Metal2" count: 1 }
}
"""
        self._assert_one(
            _problems(dup_g),
            f"{_SOURCE}:9:",
            "lists guideline 'DFM.2' more than once (first at line 3)",
        )

    def test_duplicates_unchecked_conflicts_and_blank_why(self) -> None:
        # Check both listed and unchecked.
        both = """\
target: "t"
unchecked {
  check: "drops"
  why: "no DC"
}
known_violation {
  check: "drops"
  pdk: "gf180mcuD"
  why: "w"
  item { name: "M1/M2" }
}
"""
        self._assert_one(
            _problems(both),
            f"{_SOURCE}:7:",
            "unchecked says that drops has nothing to read",
        )

        # Duplicate unchecked for same target.
        dup_u = """\
target: "t"
unchecked { check: "drops" why: "a" }
unchecked { check: "drops" why: "b" }
"""
        self._assert_one(
            _problems(dup_u),
            f"{_SOURCE}:3:",
            "lists drops more than once (first at line 2)",
        )

        # Duplicate (pdk, check, item) across two entries.
        dup_i = """\
target: "t"
known_violation {
  check: "matching"
  pdk: "gf180mcuD"
  why: "a"
  item { name: "M1/M2: dummies" }
}
known_violation {
  check: "matching"
  why: "b"
  item { name: "M1/M2: dummies" }
}
"""
        self._assert_one(
            _problems(dup_i),
            f"{_SOURCE}:11:",
            "t on gf180mcuD lists matching's 'M1/M2: dummies' more than once (first at line 6)",
        )

        # Duplicate item across known_violation and guideline_decline.
        dup_cross_kind = """\
target: "t"
known_violation {
  check: "matching"
  pdk: "gf180mcuD"
  why: "a"
  item { name: "M1/M2: dummies" }
}
guideline_decline {
  check: "matching"
  pdk: "gf180mcuD"
  why: "b"
  item { name: "M1/M2: dummies" }
}
"""
        cross_problems = _problems(dup_cross_kind)
        self.assertTrue(
            any(
                f"{_SOURCE}:12:" in p
                and "lists matching's 'M1/M2: dummies' more than once (first at line 6)"
                in p
                for p in cross_problems
            ),
            f"expected duplicate error across known_violation and guideline_decline, got {cross_problems!r}",
        )

        # Blank why on known_violation, guideline_decline, unchecked.
        self._assert_one(
            _problems(_entry_text(why="   ")),
            f"{_SOURCE}:5:",
            "why that is blank",
        )
        self._assert_one(
            _problems('target: "t"\nunchecked {\n  check: "drops"\n  why: ""\n}\n'),
            f"{_SOURCE}:4:",
            "why that is blank",
        )
        # Missing item list.
        self._assert_one(
            _problems(
                'target: "t"\nknown_violation {\n  check: "matching"\n  why: "w"\n}\n'
            ),
            f"{_SOURCE}:2:",
            "lists no items",
        )

    def test_syntax_errors_and_textproto_shorthand_line_numbers(self) -> None:
        # Unknown field syntax error reports exact line.
        bad_syntax = 'target: "t"\nknown_violation {\n  unknown_field: "x"\n}\n'
        self._assert_one(
            _problems(bad_syntax),
            f"{_SOURCE}:3:",
        )

        # Bracket list shorthand `[...]` and `<...>` delimiters track exact lines.
        shorthand = """\
target: [
  "a",
  "b"
]
known_violation <
  check: "electromigration"
  pdk: [
    "gf180mcuD",
    "sky130A"
  ]
  why:
    "multi-line reason\\n"
    "with | pipe"
  item: [
    < name: "vdd: m3" at_most: 1.5 >,
    < name: "bad_net" at_most: 1.5 >
  ]
>
"""
        self._assert_one(
            _problems(shorthand, target="a", readers=_ab_readers()),
            f"{_SOURCE}:16:",
            "isn't a net and a layer",
        )

        # Single-quoted string fragments with escaped quotes (\') and `#`
        # comments (both inside and outside strings) preserve exact line numbers.
        single_quoted = """\
# leading comment
target: 't' # inline comment
known_violation {
  check: 'electromigration'
  pdk: 'gf180mcuD'
  why:
    'first \\'quoted\\' fragment # not a comment ' # real trailing comment
    'second \\'fragment\\' '
    # comment between string fragments
    "third fragment"
  item { name: 'vdd: m3' at_most: 1.5 }
  item { name: 'not_a_layer' at_most: 1.5 }
}
"""
        self._assert_one(
            _problems(single_quoted),
            f"{_SOURCE}:12:",
            "isn't a net and a layer",
        )

    def test_validate_message_in_memory(self) -> None:
        msg = exceptions_pb2.Exceptions(
            target=["t"],
            known_violation=[
                exceptions_pb2.ExceptionEntry(
                    check="electromigration",
                    pdk=["gf180mcuD"],
                    why="in memory",
                    item=[
                        exceptions_pb2.ExceptionItem(name="vdd: m3", at_most=1.4),
                    ],
                )
            ],
        )
        self.assertEqual(
            exceptions.validate_message(
                msg,
                source=_SOURCE,
                target="t",
                readers={"t": exceptions.TargetSpec(processes=_KNOWN_PDKS)},
                checks=_CHECKS,
                guideline_checks=_GUIDELINE_CHECKS,
                guideline_matching_rules=_GUIDELINE_MATCHING_RULES,
                known_pdks=_KNOWN_PDKS,
            ),
            [],
        )


class FixtureAndCliTest(unittest.TestCase):
    def _fixture_readers(self) -> dict[str, exceptions.TargetSpec]:
        return {
            "sample_block": exceptions.TargetSpec(processes=_KNOWN_PDKS),
            "sample_block_alt": exceptions.TargetSpec(processes=_KNOWN_PDKS),
        }

    def test_fixture_validates_and_extracts_for_both_targets(self) -> None:
        fixture_text = _read_runfile("ledare/exceptions_test_fixture.txtpb")
        readers = self._fixture_readers()

        primary = exceptions.parse_and_extract(
            fixture_text,
            source="ledare/exceptions_test_fixture.txtpb",
            target="sample_block",
            readers=readers,
            checks=_CHECKS,
            guideline_checks=_GUIDELINE_CHECKS,
            guideline_matching_rules=_GUIDELINE_MATCHING_RULES,
            known_pdks=_KNOWN_PDKS,
        )
        alt = exceptions.parse_and_extract(
            fixture_text,
            source="ledare/exceptions_test_fixture.txtpb",
            target="sample_block_alt",
            readers=readers,
            checks=_CHECKS,
            guideline_checks=_GUIDELINE_CHECKS,
            guideline_matching_rules=_GUIDELINE_MATCHING_RULES,
            known_pdks=_KNOWN_PDKS,
        )

        # redundant_cuts on gf180mcuD differs in via2 counts between targets.
        pri_rc = primary.checks[("gf180mcuD", "redundant_cuts")]
        self.assertEqual(pri_rc.check, "redundant_cuts")
        self.assertFalse(pri_rc.HasField("unchecked_why"))
        self.assertEqual(
            [(it.name, it.at_most) for it in pri_rc.items],
            [
                ("q_a: contact", 2.0),
                ("q_a: via1", 3.0),
                ("q_a: via2", 3.0),
                ("q_b: contact", 2.0),
                ("q_b: via1", 3.0),
                ("q_b: via2", 3.0),
            ],
        )
        alt_rc = alt.checks[("gf180mcuD", "redundant_cuts")]
        self.assertEqual(
            [(it.name, it.at_most) for it in alt_rc.items],
            [
                ("q_a: contact", 2.0),
                ("q_a: via1", 3.0),
                ("q_a: via2", 5.0),
                ("q_b: contact", 2.0),
                ("q_b: via1", 3.0),
                ("q_b: via2", 5.0),
            ],
        )
        # sky130A has no redundant_cuts items.
        self.assertEqual(list(primary.checks[("sky130A", "redundant_cuts")].items), [])

        # matching applies to both PDKs and both targets, with no at_most.
        for pdk in _KNOWN_PDKS:
            m = primary.checks[(pdk, "matching")]
            self.assertEqual(
                [it.name for it in m.items],
                ["M1/M2: interdigitation", "M7/M8: interdigitation"],
            )
            self.assertTrue(all(not it.HasField("at_most") for it in m.items))

        # voltages on sky130A applies only to sample_block, preserving `|` and `\n` in why.
        pri_v = primary.checks[("sky130A", "voltages")]
        self.assertEqual(len(pri_v.items), 1)
        self.assertEqual(pri_v.items[0].name, "mid_node: overshoot")
        self.assertAlmostEqual(pri_v.items[0].at_most, 1.12)
        self.assertIn("|V_GD|", pri_v.items[0].why)
        self.assertIn("\n", pri_v.items[0].why)
        self.assertEqual(list(alt.checks[("sky130A", "voltages")].items), [])

        # unchecked drops applies to both PDKs and both targets.
        for extracted in (primary, alt):
            for pdk in _KNOWN_PDKS:
                d = extracted.checks[(pdk, "drops")]
                self.assertTrue(d.HasField("unchecked_why"))
                self.assertIn("no DC operating point", d.unchecked_why)

        # Package-deck guideline SAMPLE.1 on gf180mcuD alone.
        gf_g = primary.guidelines["gf180mcuD"]
        self.assertEqual(len(gf_g.declines), 1)
        self.assertEqual(gf_g.declines[0].guideline, "SAMPLE.1")
        self.assertEqual(
            [(o.name, o.count) for o in gf_g.declines[0].outputs],
            [("SAMPLE.1_Metal2", 3)],
        )
        self.assertEqual(list(primary.guidelines["sky130A"].declines), [])

    def test_editing_one_why_only_changes_that_checks_extracted_bytes(self) -> None:
        fixture_text = _read_runfile("ledare/exceptions_test_fixture.txtpb")
        readers = self._fixture_readers()
        edited_text = fixture_text.replace(
            "each pair has one finger per side of the axis",
            "each pair has a single finger on each side of the axis",
        )
        self.assertNotEqual(fixture_text, edited_text)

        before = exceptions.parse_and_extract(
            fixture_text,
            source="ledare/exceptions_test_fixture.txtpb",
            target="sample_block",
            readers=readers,
            checks=_CHECKS,
            guideline_checks=_GUIDELINE_CHECKS,
            guideline_matching_rules=_GUIDELINE_MATCHING_RULES,
            known_pdks=_KNOWN_PDKS,
        )
        after = exceptions.parse_and_extract(
            edited_text,
            source="ledare/exceptions_test_fixture.txtpb",
            target="sample_block",
            readers=readers,
            checks=_CHECKS,
            guideline_checks=_GUIDELINE_CHECKS,
            guideline_matching_rules=_GUIDELINE_MATCHING_RULES,
            known_pdks=_KNOWN_PDKS,
        )

        changed_checks: set[str] = set()
        for key, before_msg in before.checks.items():
            before_bytes = before_msg.SerializeToString(deterministic=True)
            after_bytes = after.checks[key].SerializeToString(deterministic=True)
            if before_bytes != after_bytes:
                changed_checks.add(key[1])
        self.assertEqual(changed_checks, {"matching"})

        for pdk, before_g in before.guidelines.items():
            self.assertEqual(
                before_g.SerializeToString(deterministic=True),
                after.guidelines[pdk].SerializeToString(deterministic=True),
            )

    def _cli_metadata_args(self) -> list[str]:
        args: list[str] = []
        for pdk in _KNOWN_PDKS:
            args.append(f"--known-pdk={pdk}")
        for name, spec in sorted(_CHECKS.items()):
            args.append(
                f"--check={name}|{spec.figure}|{spec.layout}|{spec.opt_out}|"
                f"{spec.spec}|{spec.unfinished}"
            )
        for pdk, names in sorted(_GUIDELINE_CHECKS.items()):
            for name in sorted(names):
                args.append(f"--guideline-check={pdk}|{name}")
        for pdk, rules in sorted(_GUIDELINE_MATCHING_RULES.items()):
            for rule in sorted(rules):
                args.append(f"--guideline-matching-rule={pdk}|{rule}")
        return args

    def test_cli_end_to_end_with_argfile_empty_outputs_and_error_exits(self) -> None:
        fixture_text = _read_runfile("ledare/exceptions_test_fixture.txtpb")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            src = root / "sample_block_exceptions.txtpb"
            src.write_text(fixture_text, encoding="utf-8")

            out_rc = root / "out" / "gf180mcuD" / "redundant_cuts.binpb"
            out_drops = root / "out" / "sky130A" / "drops.binpb"
            out_empty_check = root / "out" / "sky130A" / "electromigration.binpb"
            out_guidelines = root / "out" / "gf180mcuD" / "guidelines.binpb"
            out_empty_guidelines = root / "out" / "sky130A" / "guidelines.binpb"

            argfile = root / "extract.args"
            arg_lines = [
                f"--file={src}",
                "--target=sample_block",
                "--reader=sample_block|gf180mcuD,sky130A|1|1",
                "--reader=sample_block_alt|gf180mcuD,sky130A|1|1",
                *self._cli_metadata_args(),
                f"--out-check=gf180mcuD|redundant_cuts|{out_rc}",
                f"--out-check=sky130A|drops|{out_drops}",
                f"--out-check=sky130A|electromigration|{out_empty_check}",
                f"--out-guidelines=gf180mcuD|{out_guidelines}",
                f"--out-guidelines=sky130A|{out_empty_guidelines}",
            ]
            argfile.write_text("\n".join(arg_lines) + "\n", encoding="utf-8")

            stderr = io.StringIO()
            with redirect_stderr(stderr):
                code = exceptions_extract.main([f"@{argfile}"])
            self.assertEqual(code, 0, stderr.getvalue())
            self.assertEqual(stderr.getvalue(), "")

            rc_proto = exceptions_pb2.CheckExceptions.FromString(out_rc.read_bytes())
            self.assertEqual(rc_proto.check, "redundant_cuts")
            self.assertEqual(len(rc_proto.items), 6)

            drops_proto = exceptions_pb2.CheckExceptions.FromString(
                out_drops.read_bytes()
            )
            self.assertTrue(drops_proto.HasField("unchecked_why"))

            # Empty check and empty guideline binaries are still written cleanly.
            self.assertTrue(out_empty_check.exists())
            empty_check_proto = exceptions_pb2.CheckExceptions.FromString(
                out_empty_check.read_bytes()
            )
            self.assertEqual(empty_check_proto.check, "electromigration")
            self.assertEqual(list(empty_check_proto.items), [])
            self.assertFalse(empty_check_proto.HasField("unchecked_why"))

            g_proto = exceptions_pb2.GuidelineDeclines.FromString(
                out_guidelines.read_bytes()
            )
            self.assertEqual(len(g_proto.declines), 1)
            self.assertEqual(g_proto.declines[0].guideline, "SAMPLE.1")

            self.assertTrue(out_empty_guidelines.exists())
            empty_g_proto = exceptions_pb2.GuidelineDeclines.FromString(
                out_empty_guidelines.read_bytes()
            )
            self.assertEqual(list(empty_g_proto.declines), [])

            # Deterministic output bytes on repeated invocation.
            first_bytes = out_rc.read_bytes()
            code2 = exceptions_extract.main(arg_lines)
            self.assertEqual(code2, 0)
            self.assertEqual(out_rc.read_bytes(), first_bytes)

            # Invalid file exits non-zero with <path>:<line>: on stderr and writes no output.
            bad_src = root / "bad_exceptions.txtpb"
            bad_src.write_text(
                'target: "sample_block"\nknown_violation {\n  check: "drc"\n  pdk: "gf180mcuD"\n  why: "w"\n  item { name: "M1.1" }\n}\n',
                encoding="utf-8",
            )
            bad_out = root / "should_not_exist" / "drc.binpb"
            bad_stderr = io.StringIO()
            with redirect_stderr(bad_stderr):
                bad_code = exceptions_extract.main(
                    [
                        f"--file={bad_src}",
                        "--target=sample_block",
                        "--reader=sample_block|gf180mcuD|1|1",
                        *self._cli_metadata_args(),
                        f"--out-check=gf180mcuD|drc|{bad_out}",
                    ]
                )
            self.assertEqual(bad_code, 1)
            self.assertIn(f"{bad_src}:6:", bad_stderr.getvalue())
            self.assertFalse(bad_out.exists())

    def test_cli_reader_and_io_error_handling(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            valid_src = root / "valid.txtpb"
            valid_src.write_text('target: "t"\n', encoding="utf-8")

            # Missing @argfile -> exit code 2.
            stderr = io.StringIO()
            with redirect_stderr(stderr):
                code = exceptions_extract.main([f"@{root / 'does_not_exist.args'}"])
            self.assertEqual(code, 2)
            self.assertIn("does_not_exist.args", stderr.getvalue())

            # Invalid UTF-8 source file -> exit code 1, names path.
            bad_utf8 = root / "invalid_utf8.txtpb"
            bad_utf8.write_bytes(b'\xff\xfe\xfdtarget: "t"\n')
            stderr = io.StringIO()
            with redirect_stderr(stderr):
                code = exceptions_extract.main(
                    [
                        f"--file={bad_utf8}",
                        "--target=t",
                        "--reader=t|gf180mcuD|1|1",
                        *self._cli_metadata_args(),
                    ]
                )
            self.assertEqual(code, 1)
            self.assertIn(str(bad_utf8), stderr.getvalue())

            # Unwritable output path (parent is a regular file) -> exit code 1, names path.
            blocker = root / "not_a_dir"
            blocker.write_text("file", encoding="utf-8")
            unwritable = blocker / "drc.binpb"
            stderr = io.StringIO()
            with redirect_stderr(stderr):
                code = exceptions_extract.main(
                    [
                        f"--file={valid_src}",
                        "--target=t",
                        "--reader=t|gf180mcuD|1|1",
                        *self._cli_metadata_args(),
                        f"--out-check=gf180mcuD|drc|{unwritable}",
                    ]
                )
            self.assertEqual(code, 1)
            self.assertIn(str(unwritable), stderr.getvalue())

            # Malformed / duplicate / missing --reader -> exit code 2.
            for bad_reader_args in (
                [],
                ["--reader=other|gf180mcuD|1|1"],
                ["--reader=t|gf180mcuD|1|1", "--reader=t|sky130A|1|1"],
                ["--reader=t|gf180mcuD|yes|1"],
                ["--reader=t|gf180mcuD|1"],
                ["--reader=t|gf180mcuD,|1|1"],
            ):
                stderr = io.StringIO()
                with redirect_stderr(stderr):
                    code = exceptions_extract.main(
                        [
                            f"--file={valid_src}",
                            "--target=t",
                            *bad_reader_args,
                            *self._cli_metadata_args(),
                        ]
                    )
                self.assertEqual(
                    code,
                    2,
                    f"expected exit code 2 for {bad_reader_args!r}, got {code}",
                )
                self.assertTrue(stderr.getvalue())

    def test_cli_out_opt_out_isolation(self) -> None:
        """`--out-opt-out` records only opt-out status, ignoring items and wording."""
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            src = root / "ex.txtpb"
            out = root / "em_opt_out.binpb"

            def run(text: str) -> bytes:
                src.write_text(text, encoding="utf-8")
                stderr = io.StringIO()
                with redirect_stderr(stderr):
                    code = exceptions_extract.main(
                        [
                            f"--file={src}",
                            "--target=t",
                            "--reader=t|gf180mcuD|1|1",
                            *self._cli_metadata_args(),
                            f"--out-opt-out=electromigration|{out}",
                        ]
                    )
                self.assertEqual(code, 0, stderr.getvalue())
                return out.read_bytes()

            plain = run('target: "t"\n')
            with_item_1 = run(
                'target: "t"\n'
                "known_violation {\n"
                '  check: "electromigration"\n'
                '  pdk: "gf180mcuD"\n'
                '  why: "reason one"\n'
                '  item { name: "vdd: m1" at_most: 1.5 }\n'
                "}\n"
            )
            with_item_2 = run(
                'target: "t"\n'
                "known_violation {\n"
                '  check: "electromigration"\n'
                '  pdk: "gf180mcuD"\n'
                '  why: "reason two"\n'
                '  item { name: "vdd: m1" at_most: 2.0 }\n'
                "}\n"
            )
            self.assertEqual(plain, with_item_1)
            self.assertEqual(plain, with_item_2)
            plain_msg = exceptions_pb2.CheckExceptions.FromString(plain)
            self.assertEqual(plain_msg.check, "electromigration")
            self.assertFalse(plain_msg.HasField("unchecked_why"))
            self.assertEqual(list(plain_msg.items), [])

            opted_1 = run(
                'target: "t"\n'
                "unchecked {\n"
                '  check: "electromigration"\n'
                '  why: "first reason"\n'
                "}\n"
            )
            opted_2 = run(
                'target: "t"\n'
                "unchecked {\n"
                '  check: "electromigration"\n'
                '  why: "second reason"\n'
                "}\n"
            )
            self.assertNotEqual(plain, opted_1)
            self.assertEqual(opted_1, opted_2)
            opted_msg = exceptions_pb2.CheckExceptions.FromString(opted_1)
            self.assertEqual(opted_msg.check, "electromigration")
            self.assertTrue(opted_msg.HasField("unchecked_why"))
            self.assertEqual(list(opted_msg.items), [])

            # Non-opt-out check rejected with exit code 2.
            stderr = io.StringIO()
            with redirect_stderr(stderr):
                bad = exceptions_extract.main(
                    [
                        f"--file={src}",
                        "--target=t",
                        "--reader=t|gf180mcuD|1|1",
                        *self._cli_metadata_args(),
                        f"--out-opt-out=drc|{out}",
                    ]
                )
            self.assertEqual(bad, 2)
            self.assertIn("opt-out check", stderr.getvalue())


if __name__ == "__main__":
    unittest.main()
