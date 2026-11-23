"""Validation, item-form checks, and extraction for block exceptions files.

A block's exceptions file (`ledare.Exceptions` in `ledare/exceptions.proto`)
holds accepted rule shortfalls (`known_violation`), declined guideline findings
(`guideline_decline`), and check opt-outs (`unchecked`) for one or more targets
in a package (docs/proposals/done/exceptions_file.md).

Every syntax and semantic error carries `<path>:<line>: ...` with the exact
1-based line number from the source textproto. Check flags, known PDKs, and
guideline classifications are passed in as data so this module names no PDK.
"""

from __future__ import annotations

import math
import re
from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass, field

from google.protobuf import text_format

from ledare import exceptions_pb2

ItemValidator = Callable[[str], str | None]


class ExceptionsError(ValueError):
    """One or more syntax or semantic problems in an exceptions file."""

    def __init__(self, problems: Sequence[str]) -> None:
        self.problems: tuple[str, ...] = tuple(problems)
        super().__init__("\n".join(self.problems))


@dataclass(frozen=True)
class TargetSpec:
    """Build-level facts about one target that reads an exceptions file."""

    processes: tuple[str, ...]
    layout: bool = True
    spec: bool = True


@dataclass(frozen=True)
class CheckSpec:
    """Flags for one check key from CHECKS in ledare/listing.bzl."""

    figure: bool
    layout: bool
    opt_out: bool
    spec: bool
    unfinished: bool


@dataclass(frozen=True)
class Extracted:
    """Validated, deterministically ordered binary outputs for one target."""

    checks: dict[tuple[str, str], exceptions_pb2.CheckExceptions]
    guidelines: dict[str, exceptions_pb2.GuidelineDeclines]


# The rules of matched groups that the symmetry test checks, which the matching
# test doesn't: the drops, a check of their own, and the coupling, the symmetry
# check's.
_DROPS = "same drops"
_COUPLING = "same coupling"

# How the symmetry test names a parasitic that it compares with its mirror
# image's.
_PARASITICS = ("capacitance between ", "resistance on ")

# Why a placed block's group can't be listed under `symmetry` or `drops`.
_PLACED = (
    "is a placed block's group, which the symmetry test compares in its own "
    "block, whose own test lists it"
)

# The quantities that the voltage check holds a device or a class to.
_VOLTAGE_QUANTITIES = (
    "V_GS",
    "V_GD",
    "V_GB",
    "V_DS",
    "forward V_SB",
    "forward V_DB",
    "reverse V_SB",
    "reverse V_DB",
    "V_AB",
    "supply",
)

# What puts a voltage check's item over its figure at a node, by which a node's
# entry bounds it.
VOLTAGE_CAUSES: tuple[str, ...] = (
    "NMOS forward bias",
    "PMOS forward bias",
    "overshoot",
)

# What the guard rings' check finds short of a ring's side.
_RING_SIDES = ("top", "bottom", "left", "right")
_RING_FINDINGS = ("contacts", "room", "width")

# The hot carrier check's findings of a device.
_HOT_CARRIER_FINDINGS = ("V_DS", "bidirectional", "aging-critical")

# The checks of a rule whose entries pin as `at_most` the exact count of what
# their item names, by what that is. Counted checks require an exact decimal
# integer spelling representable without loss in `double` (e.g. `4`, not `4.0`
# or >53-bit lossy integers).
COUNTED: dict[str, str] = {
    "redundant_cuts": "stated single cuts",
    "u_shaped_diffusion": "Us",
}

_EXACT_COUNT_RE = re.compile(r"\+?[0-9]+")
_MAX_EXACT_DOUBLE_INT = 1 << 53


def _net_and_layer(item: str) -> str | None:
    """What is wrong with `item` as a net's layer, "vdd: m3", or None."""
    net, separator, layer = item.rpartition(": ")
    if not separator or not net or net != net.strip() or not layer or " " in layer:
        return 'isn\'t a net and a layer, as the check names them: "vdd: m3"'
    return None


def _group_problem(group: str) -> str | None:
    """What is wrong with `group` as a matched group's name, or None."""
    members = group.rpartition(":")[2]
    if not members or " " in group or "/" not in members or "" in members.split("/"):
        return 'isn\'t a matched group, its members joined by "/"'
    return None


def _group_and_rule(item: str, check: str, example: str) -> str | None:
    """What is wrong with `item` as a group and a rule of `check`, or None."""
    group, separator, rule = item.rpartition(": ")
    if not separator or _group_problem(group) or not rule or rule != rule.strip():
        return (
            f'isn\'t a matched group and a rule, as the check names them: "{example}"'
        )
    if rule == _DROPS:
        return (
            f"lists the same drops, a check of their own: list the group, "
            f"{group}, under drops"
        )
    if rule == _COUPLING and check == "matching":
        return (
            "lists the same coupling, which the symmetry check compares: "
            "list it under symmetry"
        )
    return None


def _matching_item(item: str) -> str | None:
    """What is wrong with `item` as a matching test's shortfall, or None."""
    return _group_and_rule(item, "matching", "M1/M2: dummies")


def _symmetry_item(item: str) -> str | None:
    """What is wrong with `item` as a symmetry test's shortfall, or None."""
    if item.startswith(_PARASITICS):
        return None
    problem = _group_and_rule(item, "symmetry", "M1/M2: same coupling")
    if problem and problem.startswith("isn't"):
        return (
            "isn't a parasitic as the report names it, \"capacitance between "
            'M1.d and vss", nor a matched group and a rule, "M1/M2: same coupling"'
        )
    if not problem and ":" in item.rpartition(": ")[0]:
        return _PLACED
    return problem


def _rule_item(item: str) -> str | None:
    """What is wrong with `item` as a rule of DRC's decks, or None."""
    if not item or item != item.strip():
        return (
            'isn\'t a rule as the DRC test prints it, its name ("M1.1") or '
            "Magic's description, without spaces at its ends"
        )
    return None


def _expectation_item(item: str) -> str | None:
    """What is wrong with `item` as an expectation of the spec, or None."""
    test, separator, label = item.partition(": ")
    if (
        not separator
        or not test
        or " " in test
        or ":" in test
        or not label
        or label != label.strip()
    ):
        return (
            "isn't a test of the spec and an expectation, as the qualification "
            'table names its rows: "delay: energy"'
        )
    return None


def _drops_item(item: str) -> str | None:
    """What is wrong with `item` as a group whose drops fall short, or None."""
    if _group_problem(item):
        return 'isn\'t a matched group, as the check names them: "M1/M2"'
    if ":" in item:
        return _PLACED
    return None


def _device_problem(device: str) -> str | None:
    """What is wrong with `device` as a check names a device, or None."""
    path, colon, name = device.rpartition(":")
    if (
        " " in device
        or "." in device
        or not name
        or "/" in name
        or (colon and ("" in path.split("/") or ":" in path))
    ):
        return (
            "isn't a device as the check names it: a placed block's device by "
            'the path of its instances and ":", "X1:M3" or "X1/X3:M3", as the '
            "matching test names a placed block's group, not by the flat "
            'netlist\'s name ("XX1.M3") or a cell\'s path ("X1/M3")'
        )
    return None


def _device_and_quantity(item: str) -> str | None:
    """What is wrong with `item` as a voltage check's shortfall, or None."""
    device, separator, quantity = item.rpartition(": ")
    if (
        not separator
        or not device
        or device != device.strip()
        or " " in device
        or quantity not in _VOLTAGE_QUANTITIES
    ):
        return (
            "isn't a device and a quantity, as the check names them, "
            '"M3: V_GS", nor a class and its supply, "core: supply", nor a '
            'node and a cause, "fn: overshoot"; the quantities are '
            f"{', '.join(_VOLTAGE_QUANTITIES)}, and the causes "
            f"{', '.join(VOLTAGE_CAUSES)}"
        )
    problem = _device_problem(device)
    if problem:
        return f"names {device}, which {problem}"
    return None


def _node_problem(node: str) -> str | None:
    """What is wrong with `node` as the voltage check names a node, or None."""
    path, colon, name = node.rpartition(":")
    if (
        " " in node
        or not name
        or "/" in name
        or (colon and ("" in path.split("/") or ":" in path or "." in path))
    ):
        return (
            "isn't a node as the check names it: a net of the block's own "
            'module by its name, "fn", and one inside a placed block by the '
            'path of its instances and ":", "X1:mid" or "X1/X3:mid", not by a '
            'cell\'s path ("X1/mid")'
        )
    return None


def _voltage_item(item: str) -> str | None:
    """What is wrong with `item` as the voltage check lists a shortfall, or None."""
    node, separator, cause = item.rpartition(": ")
    if separator and cause in VOLTAGE_CAUSES:
        problem = _node_problem(node)
        return f"names {node}, which {problem}" if problem else None
    if not separator:
        return (
            'isn\'t a node and a cause, "fn: overshoot", as the check lists '
            "what a node puts over its figure; the causes are "
            f"{', '.join(VOLTAGE_CAUSES)}"
        )
    return _device_and_quantity(item)


def _device_item(item: str) -> str | None:
    """What is wrong with `item` as a device, or None."""
    return _device_problem(item)


def _undeclinable(_item: str) -> str:
    """Why no block lists an item, a diode that the diode bias check finds."""
    return (
        "is a diode that its rule, the PDK's antenna diode's reverse bias, "
        "has forward-biased, which no block accepts: keep it reverse-biased, "
        "or give Ledare's estimate of the junction's forward bias a figure of "
        "the block's own in estimate_overrides, with why"
    )


def _ring_item(item: str) -> str | None:
    """What is wrong with `item` as the guard rings' check's shortfall, or None."""
    ring, separator, what = item.partition(": ")
    wrong = (
        "isn't a ring and what falls short, as the check names them, "
        '"pair_ring: metal", "pair_ring: left contacts", '
        '"pair_ring: top width" or "pair_ring: top room"'
    )
    if not separator or not ring or " " in ring or ":" in ring:
        return wrong
    if what == "metal":
        return None
    side, space, finding = what.partition(" ")
    if not space or side not in _RING_SIDES or finding not in _RING_FINDINGS:
        return wrong
    return None


def _u_item(item: str) -> str | None:
    """What is wrong with `item` as a U of the U-shaped diffusion's, or None."""
    names = item.split("/")
    if (
        not item
        or "" in names
        or sorted(names) != names
        or len(set(names)) != len(names)
    ):
        return (
            "isn't a U as the check names it: the devices on its floor, "
            'joined by "/" in order of their names, "M7/MD7", or its '
            'diffusion\'s nets, "vss"'
        )
    for name in names:
        if ":" in name or _device_problem(name):
            return (
                f"names {name}, which isn't a device of the block's own cell, "
                '"M3", nor a net'
            )
    return None


def _hot_carrier_item(item: str) -> str | None:
    """What is wrong with `item` as the hot carrier check's shortfall, or None."""
    device, separator, finding = item.rpartition(": ")
    if not separator or finding not in _HOT_CARRIER_FINDINGS:
        return (
            'isn\'t a device and a finding, as the check names them, "M3: V_DS"; '
            f"the findings are {', '.join(_HOT_CARRIER_FINDINGS)}"
        )
    problem = _device_problem(device)
    if problem:
        return f"names {device}, which {problem}"
    return None


def _device_and_cut(item: str) -> str | None:
    """What is wrong with `item` as a matched device's cut layer, or None."""
    device, separator, cut = item.rpartition(": ")
    if not separator or not device or device != device.strip() or not cut or " " in cut:
        return (
            "isn't a device and a cut's layer, as the check names them, \"M1: contact\""
        )
    problem = _device_problem(device)
    if problem:
        return f"names {device}, which {problem}"
    return None


def _region_item(item: str) -> str | None:
    """What is wrong with `item` as a tap contacts' region, or None."""
    if item == "substrate":
        return None
    if not item.startswith("n-well of ") or _device_problem(item[len("n-well of ") :]):
        return (
            'isn\'t a region as the check names it, "substrate" or an n-well '
            'by the first of its devices, "n-well of M7", a placed block\'s '
            'device by the path of its instances and ":", "n-well of X1:M3"'
        )
    return None


def _mos_capacitors_item(item: str) -> str | None:
    """What is wrong with `item` as the MOS capacitors' item, or None."""
    if item != "MOS capacitors":
        return (
            'isn\'t the item as the check names it, "MOS capacitors", a '
            "block's MOSFETs wired as capacitors together"
        )
    return None


def _net(item: str) -> str | None:
    """What is wrong with `item` as a net, or None."""
    if not item or " " in item or ":" in item or "" in item.split("/"):
        return (
            "isn't a net as the check names it, \"vdd\", a placed block's "
            'other nets by its path, "X1/mid"'
        )
    return None


# Item-form validators for every check key in CHECKS (ledare/listing.bzl).
ITEM_CHECKS: dict[str, ItemValidator] = {
    "antenna": _rule_item,
    "butted_taps": _device_item,
    "contact_coverage": _net_and_layer,
    "device_sizes": _device_item,
    "diode_bias": _undeclinable,
    "drc": _rule_item,
    "drops": _drops_item,
    "electromigration": _net_and_layer,
    "guard_rings": _ring_item,
    "high_voltage_wells": _net,
    "hot_carriers": _hot_carrier_item,
    "matched_cuts": _device_and_cut,
    "matching": _matching_item,
    "mos_capacitor_area": _mos_capacitors_item,
    "narrow_poly": _net,
    "poly_currents": _net,
    "postlayout": _expectation_item,
    "preferred_resistor_currents": _device_item,
    "redundant_cuts": _net_and_layer,
    "resistor_currents": _device_item,
    "routing_over_resistors": _device_item,
    "source_tap_distance": _device_item,
    "speed_critical_fanout": _net,
    "symmetry": _symmetry_item,
    "tap_contacts": _region_item,
    "tap_distance": _device_item,
    "u_shaped_diffusion": _u_item,
    "voltages": _voltage_item,
    "well_bias": _device_item,
}


def is_guideline_item(
    pdk: str,
    check: str,
    item: str,
    guideline_checks: Mapping[str, Collection[str]],
    guideline_matching_rules: Mapping[str, Collection[str]],
) -> bool:
    """Whether a listed check item belongs in `guideline_decline`."""
    if check == "matching":
        rule = item.rpartition(": ")[2]
        return rule == "non-minimum size" or rule in guideline_matching_rules.get(
            pdk, ()
        )
    return check in guideline_checks.get(pdk, ())


# --- Textproto source location tracking ---


@dataclass
class _ItemLocations:
    line: int
    name_line: int | None = None
    at_most_line: int | None = None
    at_most_raw: str | None = None
    target_lines: list[int] = field(default_factory=list)


@dataclass
class _OutputLocations:
    line: int
    name_line: int | None = None
    count_line: int | None = None


@dataclass
class _EntryLocations:
    line: int
    check_line: int | None = None
    guideline_line: int | None = None
    why_line: int | None = None
    pdk_lines: list[int] = field(default_factory=list)
    target_lines: list[int] = field(default_factory=list)
    items: list[_ItemLocations] = field(default_factory=list)
    outputs: list[_OutputLocations] = field(default_factory=list)


@dataclass
class _UncheckedLocations:
    line: int
    check_line: int | None = None
    why_line: int | None = None
    target_lines: list[int] = field(default_factory=list)


@dataclass
class _FileLocations:
    target_lines: list[int] = field(default_factory=list)
    known_violations: list[_EntryLocations] = field(default_factory=list)
    guideline_declines: list[_EntryLocations] = field(default_factory=list)
    unchecked: list[_UncheckedLocations] = field(default_factory=list)


@dataclass(frozen=True)
class _Token:
    kind: str  # "IDENT", "STRING", "SCALAR", "PUNCT"
    value: str
    line: int


def _tokenize_textproto(text: str) -> list[_Token]:
    """Tokenizes a valid textproto string into tokens with 1-based lines."""
    tokens: list[_Token] = []
    i = 0
    n = len(text)
    line = 1
    while i < n:
        ch = text[i]
        if ch == "\n":
            line += 1
            i += 1
            continue
        if ch in " \t\r\v\f":
            i += 1
            continue
        if ch == "#":
            while i < n and text[i] != "\n":
                i += 1
            continue
        if ch in "\"'":
            quote = ch
            start_line = line
            start = i
            i += 1
            while i < n:
                c = text[i]
                if c == "\\":
                    i += 2
                    continue
                if c == quote:
                    i += 1
                    break
                if c == "\n":
                    line += 1
                i += 1
            tokens.append(_Token("STRING", text[start:i], start_line))
            continue
        if ch in ":{}<>[],;":
            tokens.append(_Token("PUNCT", ch, line))
            i += 1
            continue
        if ch.isalpha() or ch == "_":
            start = i
            i += 1
            while i < n and (text[i].isalnum() or text[i] == "_"):
                i += 1
            tokens.append(_Token("IDENT", text[start:i], line))
            continue
        if ch in "+-" or ch.isdigit() or ch == ".":
            start = i
            start_line = line
            if ch in "+-":
                i += 1
                # Allow whitespace between unary sign and number/ident (e.g. `- inf`).
                while i < n and text[i] in " \t\r\v\f":
                    i += 1
            while i < n and (text[i].isalnum() or text[i] in "_."):
                prev = text[i]
                i += 1
                if prev in "eE" and i < n and text[i] in "+-":
                    i += 1
            raw = re.sub(r"\s+", "", text[start:i])
            tokens.append(_Token("SCALAR", raw, start_line))
            continue
        # Valid textproto parsed by google.protobuf.text_format has no other tokens.
        i += 1
    return tokens


class _LocationParser:
    """Walks tokens of a validated `ledare.Exceptions` textproto for lines."""

    def __init__(self, tokens: Sequence[_Token]) -> None:
        self._tokens = tokens
        self._pos = 0

    def _eof(self) -> bool:
        return self._pos >= len(self._tokens)

    def _peek(self) -> _Token | None:
        if self._pos < len(self._tokens):
            return self._tokens[self._pos]
        return None

    def _next(self) -> _Token:
        token = self._tokens[self._pos]
        self._pos += 1
        return token

    def _consume_if(self, kind: str, value: str) -> bool:
        tok = self._peek()
        if tok is not None and tok.kind == kind and tok.value == value:
            self._pos += 1
            return True
        return False

    def _consume_separator(self) -> None:
        tok = self._peek()
        if tok is not None and tok.kind == "PUNCT" and tok.value in (",", ";"):
            self._pos += 1

    def _read_scalar(self) -> tuple[int, str]:
        """Reads one scalar value (including concatenated strings)."""
        first = self._next()
        if first.kind == "STRING":
            parts = [first.value]
            while True:
                nxt = self._peek()
                if nxt is not None and nxt.kind == "STRING":
                    parts.append(self._next().value)
                else:
                    break
            return first.line, "".join(parts)
        return first.line, first.value

    def _read_repeated_scalars(self) -> list[tuple[int, str]]:
        """Reads either one scalar value or a `[v1, v2, ...]` list."""
        if self._consume_if("PUNCT", "["):
            values: list[tuple[int, str]] = []
            while not self._eof() and not self._consume_if("PUNCT", "]"):
                values.append(self._read_scalar())
                self._consume_if("PUNCT", ",")
            return values
        return [self._read_scalar()]

    def _parse_message_fields(
        self,
        end_punct: str | None,
        handler: Callable[[str, int], None],
    ) -> None:
        while not self._eof():
            tok = self._peek()
            if tok is None:
                break
            if end_punct is not None and tok.kind == "PUNCT" and tok.value == end_punct:
                self._pos += 1
                break
            field_tok = self._next()
            self._consume_if("PUNCT", ":")
            handler(field_tok.value, field_tok.line)
            self._consume_separator()

    def _open_submessage(self) -> tuple[int, str]:
        tok = self._next()
        if tok.value == "{":
            return tok.line, "}"
        return tok.line, ">"

    def _parse_item(self, start_line: int, end_punct: str) -> _ItemLocations:
        loc = _ItemLocations(line=start_line)

        def handle(name: str, field_line: int) -> None:
            if name == "name":
                loc.name_line = self._read_scalar()[0]
            elif name == "at_most":
                val_line, raw = self._read_scalar()
                loc.at_most_line = val_line
                loc.at_most_raw = raw
            elif name == "target":
                for val_line, _ in self._read_repeated_scalars():
                    loc.target_lines.append(val_line)
            else:
                self._skip_value()

        self._parse_message_fields(end_punct, handle)
        return loc

    def _parse_output(self, start_line: int, end_punct: str) -> _OutputLocations:
        loc = _OutputLocations(line=start_line)

        def handle(name: str, field_line: int) -> None:
            if name == "name":
                loc.name_line = self._read_scalar()[0]
            elif name == "count":
                loc.count_line = self._read_scalar()[0]
            else:
                self._skip_value()

        self._parse_message_fields(end_punct, handle)
        return loc

    def _parse_entry(self, start_line: int, end_punct: str) -> _EntryLocations:
        loc = _EntryLocations(line=start_line)

        def handle(name: str, field_line: int) -> None:
            if name == "check":
                loc.check_line = self._read_scalar()[0]
            elif name == "guideline":
                loc.guideline_line = self._read_scalar()[0]
            elif name == "why":
                self._read_scalar()
                loc.why_line = field_line
            elif name == "pdk":
                for val_line, _ in self._read_repeated_scalars():
                    loc.pdk_lines.append(val_line)
            elif name == "target":
                for val_line, _ in self._read_repeated_scalars():
                    loc.target_lines.append(val_line)
            elif name == "item":
                self._read_repeated_messages(
                    field_line,
                    lambda s_line, end: loc.items.append(self._parse_item(s_line, end)),
                )
            elif name == "output":
                self._read_repeated_messages(
                    field_line,
                    lambda s_line, end: loc.outputs.append(
                        self._parse_output(s_line, end)
                    ),
                )
            else:
                self._skip_value()

        self._parse_message_fields(end_punct, handle)
        return loc

    def _parse_unchecked(self, start_line: int, end_punct: str) -> _UncheckedLocations:
        loc = _UncheckedLocations(line=start_line)

        def handle(name: str, field_line: int) -> None:
            if name == "check":
                loc.check_line = self._read_scalar()[0]
            elif name == "why":
                self._read_scalar()
                loc.why_line = field_line
            elif name == "target":
                for val_line, _ in self._read_repeated_scalars():
                    loc.target_lines.append(val_line)
            else:
                self._skip_value()

        self._parse_message_fields(end_punct, handle)
        return loc

    def _read_repeated_messages(
        self,
        field_line: int,
        parse_one: Callable[[int, str], None],
    ) -> None:
        if self._consume_if("PUNCT", "["):
            while not self._eof() and not self._consume_if("PUNCT", "]"):
                brace_line, end = self._open_submessage()
                parse_one(brace_line, end)
                self._consume_if("PUNCT", ",")
        else:
            _, end = self._open_submessage()
            parse_one(field_line, end)

    def _skip_value(self) -> None:
        tok = self._peek()
        if tok is None:
            return
        if tok.kind == "PUNCT" and tok.value in ("{", "<"):
            _, end = self._open_submessage()
            self._parse_message_fields(end, lambda _name, _line: self._skip_value())
        elif tok.kind == "PUNCT" and tok.value == "[":
            self._next()
            while not self._eof() and not self._consume_if("PUNCT", "]"):
                self._skip_value()
                self._consume_if("PUNCT", ",")
        else:
            self._read_scalar()

    def parse_file(self) -> _FileLocations:
        loc = _FileLocations()

        def handle(name: str, field_line: int) -> None:
            if name == "target":
                for val_line, _ in self._read_repeated_scalars():
                    loc.target_lines.append(val_line)
            elif name == "known_violation":
                self._read_repeated_messages(
                    field_line,
                    lambda s_line, end: loc.known_violations.append(
                        self._parse_entry(s_line, end)
                    ),
                )
            elif name == "guideline_decline":
                self._read_repeated_messages(
                    field_line,
                    lambda s_line, end: loc.guideline_declines.append(
                        self._parse_entry(s_line, end)
                    ),
                )
            elif name == "unchecked":
                self._read_repeated_messages(
                    field_line,
                    lambda s_line, end: loc.unchecked.append(
                        self._parse_unchecked(s_line, end)
                    ),
                )
            else:
                self._skip_value()

        self._parse_message_fields(None, handle)
        return loc


def _locations_of(text: str) -> _FileLocations:
    return _LocationParser(_tokenize_textproto(text)).parse_file()


def _default_locations(message: exceptions_pb2.Exceptions) -> _FileLocations:
    """Fallback line 1 locations when validating an in-memory proto."""
    return _FileLocations(
        target_lines=[1] * len(message.target),
        known_violations=[
            _EntryLocations(
                line=1,
                check_line=1 if e.WhichOneof("subject") == "check" else None,
                guideline_line=1 if e.WhichOneof("subject") == "guideline" else None,
                why_line=1 if e.HasField("why") else None,
                pdk_lines=[1] * len(e.pdk),
                target_lines=[1] * len(e.target),
                items=[
                    _ItemLocations(
                        line=1,
                        name_line=1 if it.HasField("name") else None,
                        at_most_line=1 if it.HasField("at_most") else None,
                        at_most_raw=None,
                        target_lines=[1] * len(it.target),
                    )
                    for it in e.item
                ],
                outputs=[
                    _OutputLocations(
                        line=1,
                        name_line=1 if o.HasField("name") else None,
                        count_line=1 if o.HasField("count") else None,
                    )
                    for o in e.output
                ],
            )
            for e in message.known_violation
        ],
        guideline_declines=[
            _EntryLocations(
                line=1,
                check_line=1 if e.WhichOneof("subject") == "check" else None,
                guideline_line=1 if e.WhichOneof("subject") == "guideline" else None,
                why_line=1 if e.HasField("why") else None,
                pdk_lines=[1] * len(e.pdk),
                target_lines=[1] * len(e.target),
                items=[
                    _ItemLocations(
                        line=1,
                        name_line=1 if it.HasField("name") else None,
                        at_most_line=1 if it.HasField("at_most") else None,
                        at_most_raw=None,
                        target_lines=[1] * len(it.target),
                    )
                    for it in e.item
                ],
                outputs=[
                    _OutputLocations(
                        line=1,
                        name_line=1 if o.HasField("name") else None,
                        count_line=1 if o.HasField("count") else None,
                    )
                    for o in e.output
                ],
            )
            for e in message.guideline_decline
        ],
        unchecked=[
            _UncheckedLocations(
                line=1,
                check_line=1 if u.HasField("check") else None,
                why_line=1 if u.HasField("why") else None,
                target_lines=[1] * len(u.target),
            )
            for u in message.unchecked
        ],
    )


# --- Validation and extraction ---


def _format_error(source: str, line: int, message: str) -> str:
    return f"{source}:{line}: {message}"


def _check_at_most(
    check: str,
    rules: CheckSpec,
    item: exceptions_pb2.ExceptionItem,
    loc: _ItemLocations,
) -> tuple[int, str] | None:
    """Checks `at_most` against `rules` and `COUNTED`; returns `(line, msg)`.

    Counted checks (`COUNTED`) require an exact decimal integer spelling
    representable without loss in IEEE 754 `double` (e.g. `4`, not `4.0` or
    >53-bit lossy integers).
    """
    has_at_most = item.HasField("at_most")
    at_most_line = loc.at_most_line or loc.line
    if rules.figure:
        if not has_at_most:
            return (
                loc.line,
                f"has no at_most, the worst ratio to the PDK's figure that it "
                f"accepts, which {check} holds",
            )
        value = item.at_most
        if not math.isfinite(value) or value <= 1:
            shown = loc.at_most_raw if loc.at_most_raw is not None else repr(value)
            return (
                at_most_line,
                f"has at_most {shown}, not a finite number above 1, the worst "
                f"ratio to the PDK's figure that it accepts",
            )
        return None
    if check in COUNTED:
        if not has_at_most:
            return (
                loc.line,
                f"needs at_most as the positive exact count of its {COUNTED[check]}",
            )
        value = item.at_most
        if (
            not math.isfinite(value)
            or value < 1
            or value > _MAX_EXACT_DOUBLE_INT
            or not value.is_integer()
        ):
            return (
                at_most_line,
                f"needs at_most as the positive exact count of its {COUNTED[check]}",
            )
        if loc.at_most_raw is not None:
            if _EXACT_COUNT_RE.fullmatch(loc.at_most_raw) is None:
                return (
                    at_most_line,
                    f"needs at_most as the positive exact count of its {COUNTED[check]}",
                )
            try:
                raw_int = int(loc.at_most_raw)
            except ValueError:
                return (
                    at_most_line,
                    f"needs at_most as the positive exact count of its {COUNTED[check]}",
                )
            if (
                raw_int > _MAX_EXACT_DOUBLE_INT
                or raw_int != value
                or int(value) != raw_int
            ):
                return (
                    at_most_line,
                    f"needs at_most as the positive exact count of its {COUNTED[check]}",
                )
        return None
    if has_at_most:
        return (
            at_most_line,
            f"has at_most, but {check} holds no PDK's figure, only rules",
        )
    return None


def _validate_and_extract_message(
    message: exceptions_pb2.Exceptions,
    locations: _FileLocations,
    *,
    source: str,
    target: str,
    readers: Mapping[str, TargetSpec],
    checks: Mapping[str, CheckSpec],
    guideline_checks: Mapping[str, Collection[str]],
    guideline_matching_rules: Mapping[str, Collection[str]],
    known_pdks: Collection[str] | None = None,
    unfinished_pdks: Collection[str] = (),
    item_checks: Mapping[str, ItemValidator] | None = None,
) -> tuple[list[str], Extracted]:
    if target not in readers:
        raise ValueError(
            f"target {target!r} is not in readers ({', '.join(sorted(readers))})"
        )

    problems: list[str] = []
    validators = ITEM_CHECKS if item_checks is None else item_checks
    check_names = ", ".join(sorted(checks))
    target_processes = list(readers[target].processes)
    reader_process_sets: dict[str, set[str]] = {
        name: set(spec.processes) for name, spec in readers.items()
    }
    known_pdk_set = set(known_pdks) if known_pdks is not None else None

    def err(line: int, msg: str) -> None:
        problems.append(_format_error(source, line, msg))

    # 1. Top-level targets validated against all actual `readers`.
    declared_top_targets: list[str] = []
    declared_top_target_set: set[str] = set()
    valid_top_targets: list[str] = []
    if not message.target:
        err(1, "exceptions file lists no top-level target")
    for idx, t in enumerate(message.target):
        t_line = locations.target_lines[idx] if idx < len(locations.target_lines) else 1
        if not t.strip() or t != t.strip():
            err(t_line, f"top-level target {t!r} is blank or has spaces at its ends")
            continue
        if t in declared_top_target_set:
            err(t_line, f"duplicate top-level target {t!r}")
            continue
        declared_top_targets.append(t)
        declared_top_target_set.add(t)
        if t not in readers:
            err(
                t_line,
                f"top-level target {t!r} does not read this exceptions file "
                f"(readers: {', '.join(sorted(readers))})",
            )
            continue
        valid_top_targets.append(t)

    if declared_top_targets:
        for reader in sorted(readers):
            if reader not in declared_top_target_set:
                err(
                    1,
                    f"target {reader!r} is not listed in top-level targets "
                    f"({', '.join(declared_top_targets)})",
                )

    def resolve_entry_targets(
        raw_targets: Sequence[str],
        t_lines: Sequence[int],
        kind: str,
    ) -> tuple[list[str], list[str], dict[str, int]]:
        """Validates an entry's `target` list.

        Returns `(effective_readers, declared_targets, target_lines)` where
        `effective_readers` is filtered to targets present in `readers`.
        """
        if not raw_targets:
            return list(valid_top_targets), list(declared_top_targets), {}
        effective: list[str] = []
        declared: list[str] = []
        seen: dict[str, int] = {}
        for idx, t in enumerate(raw_targets):
            t_line = t_lines[idx] if idx < len(t_lines) else 1
            if declared_top_target_set and t not in declared_top_target_set:
                err(
                    t_line,
                    f"{kind} names target {t!r}, which is not in top-level "
                    f"targets ({', '.join(declared_top_targets)})",
                )
                continue
            if t in seen:
                err(t_line, f"{kind} lists target {t!r} more than once")
                continue
            seen[t] = t_line
            declared.append(t)
            if t in readers:
                effective.append(t)
        return effective, declared, seen

    # 2. `unchecked` entries (validated across all readers so listed entries
    # can detect conflicts on every reader).
    unchecked_by_target: dict[str, dict[str, tuple[str, int]]] = {
        name: {} for name in readers
    }
    for entry_idx, u_entry in enumerate(message.unchecked):
        u_loc = (
            locations.unchecked[entry_idx]
            if entry_idx < len(locations.unchecked)
            else _UncheckedLocations(line=1)
        )
        entry_targets, _, _ = resolve_entry_targets(
            u_entry.target, u_loc.target_lines, "unchecked"
        )
        check = u_entry.check if u_entry.HasField("check") else ""
        check_line = u_loc.check_line or u_loc.line
        rules = checks.get(check)
        if not check or rules is None:
            err(
                check_line,
                f"unchecked: {check!r} is no check that Ledare's blocks list; "
                f"those are {check_names}",
            )
        elif not rules.opt_out:
            err(
                check_line,
                f"unchecked: {check} can't be unchecked: the check always has "
                "something to read in a block",
            )
        else:
            for t in entry_targets:
                t_spec = readers[t]
                if rules.layout and not t_spec.layout:
                    err(
                        check_line,
                        f"unchecked: {t}'s {check} can't be unchecked: "
                        f"{t} has no layout, which the check would read",
                    )
                elif rules.spec and not t_spec.spec:
                    err(
                        check_line,
                        f"unchecked: {t}'s {check} can't be unchecked: "
                        f"{t} has no spec, whose reports the check would read",
                    )
                elif check in unchecked_by_target[t]:
                    first_line = unchecked_by_target[t][check][1]
                    err(
                        u_loc.line,
                        f"unchecked: {t} lists {check} more than once "
                        f"(first at line {first_line})",
                    )
                else:
                    unchecked_by_target[t][check] = (u_entry.why, u_loc.line)
        if not u_entry.HasField("why") or not u_entry.why.strip():
            err(
                u_loc.why_line or u_loc.line,
                f"unchecked: {check or '<missing check>'} has a why that is blank",
            )

    # Accumulators for extracted outputs (for `target`) and cross-reader
    # duplicate tracking.
    items_by_pdk_check: dict[
        tuple[str, str], dict[str, exceptions_pb2.ExtractedItem]
    ] = {(pdk, check): {} for pdk in target_processes for check in checks}
    seen_items: dict[tuple[str, str, str, str], int] = {}
    declines_by_pdk: dict[str, dict[str, exceptions_pb2.ExtractedGuideline]] = {
        pdk: {} for pdk in target_processes
    }
    seen_guidelines: dict[tuple[str, str, str], int] = {}
    actual_unfinished: dict[str, list[tuple[int, str, str]]] = {}

    def validate_pdks(
        entry: exceptions_pb2.ExceptionEntry,
        e_loc: _EntryLocations,
        kind: str,
        entry_targets: Sequence[str],
        entry_target_lines: Mapping[str, int],
    ) -> dict[str, list[str]]:
        """Validates `entry.pdk` across `entry_targets` and returns `{t: [pdks]}`."""
        if not entry.pdk:
            pdks_by_target: dict[str, list[str]] = {}
            for t in entry_targets:
                procs = list(readers[t].processes)
                if not procs:
                    err(
                        entry_target_lines.get(t, e_loc.line),
                        f"{kind} applies to {t}, which has no supported processes",
                    )
                    pdks_by_target[t] = []
                else:
                    pdks_by_target[t] = procs
            return pdks_by_target

        seen_pdk: set[str] = set()
        valid_explicit: list[tuple[str, int]] = []
        for idx, pdk in enumerate(entry.pdk):
            p_line = e_loc.pdk_lines[idx] if idx < len(e_loc.pdk_lines) else e_loc.line
            if not pdk.strip() or pdk != pdk.strip():
                err(p_line, f"{kind} has a blank or untrimmed pdk {pdk!r}")
                continue
            if pdk in seen_pdk:
                err(p_line, f"{kind} lists pdk {pdk!r} more than once")
                continue
            seen_pdk.add(pdk)
            if known_pdk_set is not None and pdk not in known_pdk_set:
                err(
                    p_line,
                    f"{kind} names unknown pdk {pdk!r}; known PDKs are "
                    f"{', '.join(sorted(known_pdk_set))}",
                )
                continue
            valid_explicit.append((pdk, p_line))

        pdks_by_target = {t: [] for t in entry_targets}
        if not entry_targets:
            return pdks_by_target

        supported_explicit: list[str] = []
        for pdk, p_line in valid_explicit:
            supporting = [t for t in entry_targets if pdk in reader_process_sets[t]]
            if not supporting:
                if len(entry_targets) == 1:
                    only_t = entry_targets[0]
                    procs = readers[only_t].processes
                    suffix = (
                        f", only on {', '.join(procs)}"
                        if procs
                        else " (target has no supported processes)"
                    )
                    err(
                        p_line,
                        f"{kind}: {only_t} has no parameters on {pdk}{suffix}",
                    )
                else:
                    err(
                        p_line,
                        f"{kind}: none of targets ({', '.join(entry_targets)}) "
                        f"has parameters on {pdk}",
                    )
            else:
                supported_explicit.append(pdk)

        if supported_explicit:
            for t in entry_targets:
                t_pdks = [p for p in supported_explicit if p in reader_process_sets[t]]
                if not t_pdks:
                    procs = readers[t].processes
                    err(
                        entry_target_lines.get(t, e_loc.line),
                        f"{kind}: target {t!r} supports none of the entry's PDKs "
                        f"({', '.join(supported_explicit)}); {t} supports "
                        f"{', '.join(procs) if procs else '<none>'}",
                    )
                pdks_by_target[t] = t_pdks

        return pdks_by_target

    def validate_check_items(
        kind: str,
        entry: exceptions_pb2.ExceptionEntry,
        e_loc: _EntryLocations,
        entry_targets: list[str],
        declared_entry_targets: list[str],
        entry_target_lines: Mapping[str, int],
        entry_pdks_by_target: Mapping[str, list[str]],
        *,
        expect_guideline: bool,
    ) -> None:
        check = entry.check
        check_line = e_loc.check_line or e_loc.line
        rules = checks.get(check)
        if not check or rules is None:
            err(
                check_line,
                f"{kind}: {check!r} is no check that Ledare's blocks list; "
                f"those are {check_names}",
            )
            return

        for t in entry_targets:
            t_spec = readers[t]
            if rules.layout and not t_spec.layout:
                err(
                    check_line,
                    f"{kind}: {t} has no layout, which {check} would read",
                )
            if rules.spec and not t_spec.spec:
                err(
                    check_line,
                    f"{kind}: {t} has no spec, whose reports {check} would read",
                )
            if check in unchecked_by_target[t]:
                err(
                    check_line,
                    f"{kind}: unchecked says that {check} has nothing to read "
                    f"for {t}, so it finds no shortfall",
                )

        if not entry.item:
            err(e_loc.line, f"{kind} for {check} lists no items")
            return

        declared_entry_target_set = set(declared_entry_targets)
        covered_targets: set[str] = set()
        validator = validators.get(check)

        for idx, item in enumerate(entry.item):
            i_loc = (
                e_loc.items[idx]
                if idx < len(e_loc.items)
                else _ItemLocations(line=e_loc.line)
            )
            name_line = i_loc.name_line or i_loc.line
            item_name = item.name if item.HasField("name") else ""

            # Item target narrowing.
            item_targets: list[str]
            if not item.target:
                item_targets = list(entry_targets)
            else:
                item_targets = []
                seen_it: set[str] = set()
                for t_idx, t in enumerate(item.target):
                    t_line = (
                        i_loc.target_lines[t_idx]
                        if t_idx < len(i_loc.target_lines)
                        else i_loc.line
                    )
                    if declared_top_target_set and t not in declared_top_target_set:
                        err(
                            t_line,
                            f"{kind} item {item_name!r} names target {t!r}, "
                            f"which is not in top-level targets "
                            f"({', '.join(declared_top_targets)})",
                        )
                        continue
                    if t in seen_it:
                        err(
                            t_line,
                            f"{kind} item {item_name!r} lists target {t!r} "
                            "more than once",
                        )
                        continue
                    seen_it.add(t)
                    if declared_entry_target_set and t not in declared_entry_target_set:
                        err(
                            t_line,
                            f"{kind} item {item_name!r} names target {t!r}, "
                            f"which is not among its entry's targets "
                            f"({', '.join(declared_entry_targets)})",
                        )
                        continue
                    if t in readers:
                        item_targets.append(t)
            covered_targets.update(item_targets)

            # Item form check.
            form_problem = validator(item_name) if validator is not None else None
            if form_problem is not None:
                err(
                    name_line,
                    f"{kind}: the {check} item {item_name!r} {form_problem}",
                )
            else:
                # Rule vs guideline separation across all active PDKs of all
                # readers that this item applies to.
                item_pdks: list[str] = []
                seen_item_pdks: set[str] = set()
                for t in item_targets:
                    for pdk in entry_pdks_by_target.get(t, ()):
                        if pdk not in seen_item_pdks:
                            seen_item_pdks.add(pdk)
                            item_pdks.append(pdk)
                for pdk in item_pdks:
                    guideline = is_guideline_item(
                        pdk,
                        check,
                        item_name,
                        guideline_checks,
                        guideline_matching_rules,
                    )
                    if not expect_guideline and guideline:
                        err(
                            name_line,
                            f"known_violation on {pdk} lists guideline "
                            f"{check}'s {item_name!r}; use guideline_decline",
                        )
                    elif expect_guideline and not guideline:
                        err(
                            name_line,
                            f"guideline_decline on {pdk} lists rule "
                            f"{check}'s {item_name!r}; use known_violation",
                        )

            # `at_most` check.
            at_most_err = _check_at_most(check, rules, item, i_loc)
            if at_most_err is not None:
                err(
                    at_most_err[0],
                    f"{kind}: the {check} item {item_name!r} {at_most_err[1]}",
                )

            # Duplicate tracking across all readers, plus extraction and
            # unfinished tracking for `target`.
            for t in item_targets:
                for pdk in entry_pdks_by_target.get(t, ()):
                    key = (t, pdk, check, item_name)
                    if key in seen_items:
                        err(
                            name_line,
                            f"{t} on {pdk} lists {check}'s {item_name!r} "
                            f"more than once (first at line {seen_items[key]})",
                        )
                        continue
                    seen_items[key] = name_line
                    if t == target:
                        extracted_item = exceptions_pb2.ExtractedItem(
                            name=item_name,
                            why=entry.why,
                        )
                        if item.HasField("at_most"):
                            extracted_item.at_most = item.at_most
                        items_by_pdk_check[(pdk, check)][item_name] = extracted_item
                        if rules.unfinished:
                            actual_unfinished.setdefault(pdk, []).append(
                                (name_line, check, item_name)
                            )

        # Refuse an entry where some effective target receives zero items.
        for t in entry_targets:
            if t not in covered_targets:
                err(
                    entry_target_lines.get(t, e_loc.line),
                    f"{kind} for {check} applies to target {t!r}, which "
                    "receives no items",
                )

    # 3. `known_violation` entries.
    for entry_idx, entry in enumerate(message.known_violation):
        e_loc = (
            locations.known_violations[entry_idx]
            if entry_idx < len(locations.known_violations)
            else _EntryLocations(line=1)
        )
        entry_targets, declared_entry_targets, entry_target_lines = (
            resolve_entry_targets(entry.target, e_loc.target_lines, "known_violation")
        )
        entry_pdks_by_target = validate_pdks(
            entry, e_loc, "known_violation", entry_targets, entry_target_lines
        )
        if not entry.HasField("why") or not entry.why.strip():
            err(
                e_loc.why_line or e_loc.line,
                "known_violation has a why that is blank",
            )
        subject = entry.WhichOneof("subject")
        if entry.output:
            out_line = e_loc.outputs[0].line if e_loc.outputs else e_loc.line
            err(
                out_line,
                "known_violation may not set output; use guideline_decline",
            )
        if subject == "guideline":
            err(
                e_loc.guideline_line or e_loc.line,
                "known_violation may not set guideline; use guideline_decline",
            )
            continue
        if subject is None:
            err(
                e_loc.line,
                "known_violation must set check",
            )
            continue
        validate_check_items(
            "known_violation",
            entry,
            e_loc,
            entry_targets,
            declared_entry_targets,
            entry_target_lines,
            entry_pdks_by_target,
            expect_guideline=False,
        )

    # 4. `guideline_decline` entries.
    for entry_idx, entry in enumerate(message.guideline_decline):
        e_loc = (
            locations.guideline_declines[entry_idx]
            if entry_idx < len(locations.guideline_declines)
            else _EntryLocations(line=1)
        )
        entry_targets, declared_entry_targets, entry_target_lines = (
            resolve_entry_targets(entry.target, e_loc.target_lines, "guideline_decline")
        )
        entry_pdks_by_target = validate_pdks(
            entry, e_loc, "guideline_decline", entry_targets, entry_target_lines
        )
        if not entry.HasField("why") or not entry.why.strip():
            err(
                e_loc.why_line or e_loc.line,
                "guideline_decline has a why that is blank",
            )
        subject = entry.WhichOneof("subject")
        if subject is None:
            err(
                e_loc.line,
                "guideline_decline must set either check or guideline",
            )
            continue
        if subject == "check":
            if entry.output:
                out_line = e_loc.outputs[0].line if e_loc.outputs else e_loc.line
                err(
                    out_line,
                    "guideline_decline with check may not set output",
                )
            validate_check_items(
                "guideline_decline",
                entry,
                e_loc,
                entry_targets,
                declared_entry_targets,
                entry_target_lines,
                entry_pdks_by_target,
                expect_guideline=True,
            )
            continue

        # Package-deck `guideline` form.
        guideline_id = entry.guideline
        g_line = e_loc.guideline_line or e_loc.line
        if not guideline_id.strip() or guideline_id != guideline_id.strip():
            err(
                g_line,
                f"guideline_decline guideline {guideline_id!r} is blank or "
                "has spaces at its ends",
            )
            continue
        if guideline_id in checks:
            err(
                g_line,
                f"guideline_decline names check {guideline_id!r} in guideline; "
                "use check instead",
            )
            continue
        if entry.item:
            it_line = e_loc.items[0].line if e_loc.items else e_loc.line
            err(
                it_line,
                "guideline_decline with guideline may not set item; use output",
            )
        for t in entry_targets:
            if not readers[t].layout:
                err(
                    g_line,
                    f"guideline_decline: {t} has no layout, which guideline "
                    f"{guideline_id!r} would read",
                )
        if not entry.output:
            err(
                e_loc.line,
                f"guideline_decline for {guideline_id!r} needs at least one output",
            )
            continue

        seen_outputs: set[str] = set()
        valid_outputs: list[exceptions_pb2.GuidelineOutput] = []
        prefix = f"{guideline_id}_"
        for o_idx, out in enumerate(entry.output):
            o_loc = (
                e_loc.outputs[o_idx]
                if o_idx < len(e_loc.outputs)
                else _OutputLocations(line=e_loc.line)
            )
            o_name_line = o_loc.name_line or o_loc.line
            o_count_line = o_loc.count_line or o_loc.line
            out_name = out.name if out.HasField("name") else ""
            if (
                not out_name.startswith(prefix)
                or len(out_name) == len(prefix)
                or out_name != out_name.strip()
            ):
                err(
                    o_name_line,
                    f"guideline_decline for {guideline_id!r}: output "
                    f"{out_name!r} must start with {prefix!r}",
                )
            elif out_name in seen_outputs:
                err(
                    o_name_line,
                    f"guideline_decline for {guideline_id!r}: duplicate "
                    f"output {out_name!r}",
                )
            else:
                seen_outputs.add(out_name)
            if not out.HasField("count"):
                err(
                    o_count_line,
                    f"guideline_decline for {guideline_id!r}: output "
                    f"{out_name!r} has no count",
                )
            elif out.count < 1:
                err(
                    o_count_line,
                    f"guideline_decline for {guideline_id!r}: output "
                    f"{out_name!r} needs a positive count, got {out.count}",
                )
            else:
                valid_outputs.append(
                    exceptions_pb2.GuidelineOutput(name=out_name, count=out.count)
                )

        for t in entry_targets:
            for pdk in entry_pdks_by_target.get(t, ()):
                g_key = (t, pdk, guideline_id)
                if g_key in seen_guidelines:
                    err(
                        g_line,
                        f"guideline_decline: {t} on {pdk} lists guideline "
                        f"{guideline_id!r} more than once (first at line "
                        f"{seen_guidelines[g_key]})",
                    )
                    continue
                seen_guidelines[g_key] = g_line
                if t == target:
                    sorted_outputs = sorted(valid_outputs, key=lambda out: out.name)
                    declines_by_pdk[pdk][guideline_id] = (
                        exceptions_pb2.ExtractedGuideline(
                            guideline=guideline_id,
                            why=entry.why,
                            outputs=sorted_outputs,
                        )
                    )

    # 5. `unfinished` verification (both directions) for `target`.
    declared_unfinished = set(unfinished_pdks)
    actual_unfinished_set = set(actual_unfinished)
    for pdk in sorted(actual_unfinished_set - declared_unfinished):
        first_line, check, item_name = actual_unfinished[pdk][0]
        err(
            first_line,
            f"{target} on {pdk} lists {check}'s {item_name!r}, which marks it "
            f"unfinished, but {pdk} is not declared in unfinished",
        )
    for pdk in sorted(declared_unfinished - actual_unfinished_set):
        err(
            1,
            f"{target} declares unfinished on {pdk}, but lists no unfinished "
            "check there",
        )

    # Build deterministic extracted protos for `target`.
    unchecked_for_target = unchecked_by_target[target]
    extracted_checks: dict[tuple[str, str], exceptions_pb2.CheckExceptions] = {}
    for pdk in target_processes:
        for check in checks:
            msg = exceptions_pb2.CheckExceptions(
                check=check,
                items=[
                    items_by_pdk_check[(pdk, check)][name]
                    for name in sorted(items_by_pdk_check[(pdk, check)])
                ],
            )
            if check in unchecked_for_target:
                msg.unchecked_why = unchecked_for_target[check][0]
            extracted_checks[(pdk, check)] = msg

    extracted_guidelines: dict[str, exceptions_pb2.GuidelineDeclines] = {
        pdk: exceptions_pb2.GuidelineDeclines(
            declines=[declines_by_pdk[pdk][gid] for gid in sorted(declines_by_pdk[pdk])]
        )
        for pdk in target_processes
    }

    return problems, Extracted(
        checks=extracted_checks,
        guidelines=extracted_guidelines,
    )


def parse_problems(
    text: str,
    *,
    source: str,
    target: str,
    readers: Mapping[str, TargetSpec],
    checks: Mapping[str, CheckSpec],
    guideline_checks: Mapping[str, Collection[str]],
    guideline_matching_rules: Mapping[str, Collection[str]],
    known_pdks: Collection[str] | None = None,
    unfinished_pdks: Collection[str] = (),
    item_checks: Mapping[str, ItemValidator] | None = None,
) -> list[str]:
    """Returns all syntax or semantic problems in `text`, each with `<source>:<line>:`."""
    message = exceptions_pb2.Exceptions()
    try:
        text_format.Parse(text, message)
    except text_format.ParseError as error:
        line = error.GetLine()
        line_no = line if line is not None and line > 0 else 1
        return [_format_error(source, line_no, str(error))]
    locations = _locations_of(text)
    found, _ = _validate_and_extract_message(
        message,
        locations,
        source=source,
        target=target,
        readers=readers,
        checks=checks,
        guideline_checks=guideline_checks,
        guideline_matching_rules=guideline_matching_rules,
        known_pdks=known_pdks,
        unfinished_pdks=unfinished_pdks,
        item_checks=item_checks,
    )
    return found


def parse_and_extract(
    text: str,
    *,
    source: str,
    target: str,
    readers: Mapping[str, TargetSpec],
    checks: Mapping[str, CheckSpec],
    guideline_checks: Mapping[str, Collection[str]],
    guideline_matching_rules: Mapping[str, Collection[str]],
    known_pdks: Collection[str] | None = None,
    unfinished_pdks: Collection[str] = (),
    item_checks: Mapping[str, ItemValidator] | None = None,
) -> Extracted:
    """Parses, validates, and extracts `text`; raises ExceptionsError on any problem."""
    message = exceptions_pb2.Exceptions()
    try:
        text_format.Parse(text, message)
    except text_format.ParseError as error:
        line = error.GetLine()
        line_no = line if line is not None and line > 0 else 1
        raise ExceptionsError([_format_error(source, line_no, str(error))]) from error
    locations = _locations_of(text)
    found, extracted = _validate_and_extract_message(
        message,
        locations,
        source=source,
        target=target,
        readers=readers,
        checks=checks,
        guideline_checks=guideline_checks,
        guideline_matching_rules=guideline_matching_rules,
        known_pdks=known_pdks,
        unfinished_pdks=unfinished_pdks,
        item_checks=item_checks,
    )
    if found:
        raise ExceptionsError(found)
    return extracted


def validate_message(
    message: exceptions_pb2.Exceptions,
    *,
    source: str,
    target: str,
    readers: Mapping[str, TargetSpec],
    checks: Mapping[str, CheckSpec],
    guideline_checks: Mapping[str, Collection[str]],
    guideline_matching_rules: Mapping[str, Collection[str]],
    known_pdks: Collection[str] | None = None,
    unfinished_pdks: Collection[str] = (),
    item_checks: Mapping[str, ItemValidator] | None = None,
) -> list[str]:
    """Validates an in-memory `ledare.Exceptions` proto (lines default to 1)."""
    found, _ = _validate_and_extract_message(
        message,
        _default_locations(message),
        source=source,
        target=target,
        readers=readers,
        checks=checks,
        guideline_checks=guideline_checks,
        guideline_matching_rules=guideline_matching_rules,
        known_pdks=known_pdks,
        unfinished_pdks=unfinished_pdks,
        item_checks=item_checks,
    )
    return found


def opt_out_message(extracted: Extracted, check: str) -> exceptions_pb2.CheckExceptions:
    """Returns a `CheckExceptions` holding only whether `check` opts out.

    Omits all items and replaces any opt-out reason with a fixed marker so
    edits to shortfall reasons or opt-out wording keep the output bytes
    identical for consumers that only test opt-out status.
    """
    opted_out = any(
        msg.HasField("unchecked_why")
        for (_, msg_check), msg in extracted.checks.items()
        if msg_check == check
    )
    msg = exceptions_pb2.CheckExceptions(check=check)
    if opted_out:
        msg.unchecked_why = "unchecked"
    return msg
