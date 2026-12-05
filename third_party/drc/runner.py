# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Run decks and tools as the repository pins them; add no package patch.

The GF180MCU deck's third_party/pdk/gf180mcu_klayout_drc.patch guards its version
query without Qt. Magic's third_party/magic/mask_hints_of_the_top_cell.patch keeps
the top cell's mask hints. The optional Magic antenna runner remains
available to configurations that request it.
"""

from __future__ import annotations

import hashlib
import math
import re
import subprocess
import xml.etree.ElementTree as ET
from decimal import ROUND_CEILING, ROUND_FLOOR, ROUND_HALF_EVEN, Decimal
from pathlib import Path

import klayout.db as kdb
from google.protobuf.message import DecodeError
from klayout.rdb import RdbItemValue

from third_party.drc import (
    decks_pb2,
    magic_rules,
    output_kinds_pb2,
    report_pb2,
    rules_pb2,
)
from third_party.drc.resources import Resources, validate

_MARK = "DRC_PACKAGE"


class ToolError(RuntimeError):
    """A tool failed or its output could not be read completely."""


def _tcl(value: str) -> str:
    if any(c in value for c in "{}\\\n\r"):
        raise ValueError(f"cannot quote {value!r} for Tcl")
    return "{" + value + "}"


def _load(gds: Path, cell: str, hints: list[str]) -> str:
    hint = f"gds maskhints {_tcl(','.join(hints))}\n" if hints else ""
    return f"""{hint}gds read {_tcl(str(gds))}
set tops {{}}
foreach name [cellname list top] {{
    if {{$name != "(UNNAMED)"}} {{ lappend tops $name }}
}}
if {{[llength $tops] != 1 || [lindex $tops 0] != {_tcl(cell)}}} {{
    puts "{_MARK} BAD_TOP $tops"
    quit -noprompt
}}
load [lindex $tops 0]
puts "{_MARK} CELL [lindex $tops 0]"
"""


def _magic(
    resources: Resources,
    setup: decks_pb2.MagicSetup,
    script: str,
    work: Path,
) -> tuple[subprocess.CompletedProcess[str], list[str]]:
    work.mkdir(parents=True, exist_ok=True)
    (work / "script.tcl").write_text(
        f'puts "{_MARK} TECH [tech filename]"\n' + script + "\nquit -noprompt\n"
    )
    result = subprocess.run(
        [
            str(resources.magic),
            "-dnull",
            "-noconsole",
            "-rcfile",
            str(resources.pdk_path(setup.magicrc)),
            "script.tcl",
        ],
        cwd=work,
        env=resources.environment(work),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        check=False,
    )
    (work / "magic.log").write_text(result.stdout + result.stderr)
    lines = [
        line[len(_MARK) + 1 :]
        for line in result.stdout.splitlines()
        if line.startswith(_MARK + " ")
    ]
    if result.returncode or any(line.startswith("BAD_TOP") for line in lines):
        raise ToolError(f"Magic failed; see {work / 'magic.log'}")
    loaded = [line[5:] for line in lines if line.startswith("TECH ")]
    if len(loaded) != 1:
        raise ToolError("Magic did not identify its loaded technology file")
    actual = (work / loaded[0]).resolve()
    expected = resources.pdk_path(setup.tech).resolve()
    if actual != expected:
        try:
            same = (
                hashlib.sha256(actual.read_bytes()).digest()
                == hashlib.sha256(expected.read_bytes()).digest()
            )
        except OSError:
            same = False
        if not same:
            raise ToolError(f"Magic loaded technology {actual}, expected {expected}")
    return result, [line for line in lines if not line.startswith("TECH ")]


def _rect(values: list[float], scale: float) -> report_pb2.Rect:
    if len(values) != 4:
        raise ToolError(f"expected a rectangle, got {values}")
    x0, y0, x1, y1 = (round(v * scale) for v in values)
    return report_pb2.Rect(x0=x0, y0=y0, x1=x1, y1=y1)


def _magic_drc(
    resources: Resources,
    config: decks_pb2.MagicDrc,
    gds: Path,
    cell: str,
    work: Path,
) -> list[report_pb2.Rule]:
    script = (
        _load(gds, cell, list(config.mask_hints))
        + f"""
drc style {_tcl(config.style)}
if {{[drc list style] != {_tcl(config.style)}}} {{
    puts "{_MARK} BAD_STYLE"
    quit -noprompt
}}
drc euclidean {"on" if config.euclidean else "off"}
select top cell
box grow c 10um
drc check
drc catchup
puts "{_MARK} COUNT [drc listall count total]"
puts "{_MARK} SCALE [cif scale out]"
foreach {{why boxes}} [drc listall why] {{
    puts "{_MARK} RULE [llength $boxes] $why"
    foreach rect $boxes {{ puts "{_MARK} RECT $rect" }}
}}
"""
    )
    _, lines = _magic(resources, config.setup, script, work)
    if "BAD_STYLE" in lines:
        raise ToolError(f"Magic has no DRC style {config.style!r}")
    scales = [float(line[6:]) for line in lines if line.startswith("SCALE ")]
    if len(scales) != 1 or not math.isfinite(scales[0]) or scales[0] <= 0:
        raise ToolError("Magic did not finish DRC with one positive scale")
    rules = {
        why: report_pb2.Rule(description=why)
        for why in magic_rules.drc_rules(
            resources.pdk_path(config.setup.tech), config.style, scales[0]
        )
    }
    current: report_pb2.Rule | None = None
    scale: float | None = None
    count: int | None = None
    expected = 0
    saw_cell = False
    for line in lines:
        if line == "BAD_STYLE":
            raise ToolError(f"Magic has no DRC style {config.style!r}")
        if line == "CELL " + cell and not saw_cell:
            saw_cell = True
        elif line.startswith("COUNT ") and count is None:
            count = int(line[6:])
        elif line.startswith("SCALE ") and scale is None:
            scale = float(line[6:]) * 1000
        elif match := re.fullmatch(r"RULE (\d+) (.*)", line):
            if expected:
                raise ToolError("Magic omitted error rectangles")
            expected = int(match[1])
            if match[2] not in rules:
                raise ToolError(f"unknown Magic rule: {match[2]!r}")
            current = rules[match[2]]
        elif line.startswith("RECT "):
            if current is None or scale is None or expected <= 0:
                raise ToolError(f"unexpected Magic rectangle: {line}")
            rect = _rect([float(v) for v in line[5:].split()], scale)
            current.violations.add().places.add(cell=cell, rect=rect, role="error area")
            expected -= 1
        else:
            raise ToolError(f"unexpected Magic output: {line!r}")
    violations = sum(len(rule.violations) for rule in rules.values())
    if (
        not saw_cell
        or count is None
        or count < 0
        or scale is None
        or not math.isfinite(scale)
        or scale <= 0
        or expected
        or bool(count) != bool(violations)
    ):
        raise ToolError(f"Magic did not finish DRC; see {work / 'magic.log'}")
    return [rules[why] for why in sorted(rules)]


def _categories(categories: ET.Element | None, prefix: str = "") -> dict[str, str]:
    found: dict[str, str] = {}
    for category in [] if categories is None else categories.findall("category"):
        name = prefix + (category.findtext("name") or "")
        found[name] = " ".join((category.findtext("description") or name).split())
        found.update(_categories(category.find("categories"), name + "."))
    return found


def _unquote(value: str) -> str:
    escapes = {"n": b"\n", "r": b"\r", "t": b"\t"}
    raw = re.sub(
        rb"\\([0-7]{3}|.)",
        lambda m: (
            bytes([int(m[1], 8)])
            if len(m[1]) == 3
            else escapes.get(m[1].decode("latin-1"), m[1])
        ),
        value.encode(),
    )
    return raw.decode()


def _category_path(value: str) -> str:
    return ".".join(
        _unquote(quoted) if quoted else plain
        for quoted, plain in re.findall(r"'((?:[^'\\]|\\.)*)'|([^.']+)", value)
    )


def _marker_bounds(value: str, dbu_um: Decimal) -> report_pb2.Rect | None:
    """A native marker's bounds in nm, rounded outward without losing area,
    of a layout whose database unit is `dbu_um`, in um."""
    # GF's antenna deck labels scalar annotations in its report. Keep the
    # complete value in Place.value, and parse its typed payload for bounds.
    payload = re.sub(r"^\[#[A-Za-z][A-Za-z0-9_]*\] ", "", value)
    try:
        marker = RdbItemValue.from_s(payload)
    except RuntimeError as error:
        raise ToolError(f"invalid KLayout marker: {value!r}") from error
    box: kdb.DBox
    if marker.is_box():
        box = marker.box()
    elif marker.is_polygon():
        box = marker.polygon().bbox()
    elif marker.is_edge():
        box = marker.edge().bbox()
    elif marker.is_edge_pair():
        box = marker.edge_pair().bbox()
    elif marker.is_path():
        box = marker.path().bbox()
    else:
        return None
    return report_pb2.Rect(
        x0=_nm(box.left, dbu_um, ROUND_FLOOR),
        y0=_nm(box.bottom, dbu_um, ROUND_FLOOR),
        x1=_nm(box.right, dbu_um, ROUND_CEILING),
        y1=_nm(box.top, dbu_um, ROUND_CEILING),
    )


def _nm(um: float, dbu_um: Decimal, rounding: str) -> int:
    """`um`, a marker's coordinate as KLayout parses it, in nm, rounded by
    `rounding`, outward: first to the nearest multiple of the layout's
    database unit, `dbu_um`, which every coordinate of a marker is, as a
    parsed double carries noise that rounding outward would turn into a
    nanometre (KLayout reads -0.82 back as -0.8200000000000001, which
    floored is -821 nm); then outward to the nanometre, where the unit is
    finer than it."""
    units = (Decimal(repr(um)) / dbu_um).to_integral_value(rounding=ROUND_HALF_EVEN)
    return int((units * dbu_um * 1000).to_integral_value(rounding=rounding))


def database_unit(gds: Path) -> Decimal:
    """The database unit of the layout in `gds`, in um, as KLayout reads it,
    the grid of every coordinate of a marker that a deck reports of it."""
    return layout_metadata(gds)[0]


_NUMBER = r"[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?"

# A reference's transformation as KLayout's report writes it: mirrored or not
# and the angle, the magnification, the displacement in um.
_TRANSFORMATION = re.compile(
    rf"[rm]{_NUMBER} \*{_NUMBER} (?P<dx>{_NUMBER}),(?P<dy>{_NUMBER})"
)


def _placement(trans: str) -> report_pb2.Placement:
    """`trans`, a reference's transformation as KLayout's report writes it,
    "m45 *1 20,20", its displacement in um, as a placement in nm. It is
    one transformation and nothing after it, which KLayout's own parser,
    that reads its angle, mirror and magnification, doesn't hold: it reads
    the first of "r90 *1 2,3; r0 *1 9,9" and leaves the rest. The
    displacement is the text's, to the nearest nanometre, and not snapped
    to the layout's database unit: a cell inside a magnified one is placed
    off that grid in the top (one unit of 5 nm, magnified 1.5, is 7.5 nm)."""
    written = _TRANSFORMATION.fullmatch(trans)
    try:
        if written is None:
            raise RuntimeError("not one transformation")
        parsed = kdb.DCplxTrans.from_s(trans)
    except RuntimeError as error:
        raise ToolError(f"invalid KLayout transformation: {trans!r}") from error

    def nm(um: str) -> int:
        return int((Decimal(um) * 1000).to_integral_value(rounding=ROUND_HALF_EVEN))

    return report_pb2.Placement(
        angle_degrees=parsed.angle,
        mirror=parsed.is_mirror(),
        magnification=parsed.mag,
        dx_nm=nm(written["dx"]),
        dy_nm=nm(written["dy"]),
    )


def _cells(
    root: ET.Element, top: str
) -> dict[str, tuple[str, str, report_pb2.Placement | None]]:
    """The cells that KLayout's report lists (`<cells>`), by the name that
    an item's `<cell>` names each by, as KLayout writes it: the cell's
    `<name>`, and `:` and its `<variant>` where it has one, "CHILD:r90";
    each with its name, its variant and the one placement that the report
    lists of it, the transformation to the top cell. Refuses two entries of
    one name, and a placement in a cell other than the top."""
    found: dict[str, tuple[str, str, report_pb2.Placement | None]] = {}
    for entry in root.iterfind("cells/cell"):
        name = entry.findtext("name") or ""
        variant = entry.findtext("variant") or ""
        qualified = f"{name}:{variant}" if variant else name
        if qualified in found:
            raise ToolError(f"KLayout's report lists the cell {qualified!r} twice")
        references = entry.findall("references/ref")
        if len(references) > 1:
            raise ToolError(
                f"KLayout's report lists {len(references)} placements of "
                f"{qualified!r}, where it lists one at most"
            )
        placement = None
        for reference in references:
            parent = reference.findtext("parent")
            if parent != top:
                raise ToolError(
                    f"KLayout's report places {qualified!r} in {parent!r}, "
                    f"not in the top cell {top!r}"
                )
            placement = _placement(reference.findtext("trans") or "")
        found[qualified] = (name, variant, placement)
    return found


def read_klayout(report: Path, cell: str, dbu_um: Decimal) -> list[report_pb2.Rule]:
    """The rules of KLayout's `report`, of the top cell `cell` and a layout
    whose database unit is `dbu_um`, in um. Each place names the GDS cell
    of its marker's frame and, where a deep run reported the marker in a
    variant of it, the variant, with the one placement that the report
    lists: the item's `<cell>` is looked up among the report's `<cells>`,
    never split at a colon, which a GDS cell's own name may hold. Refuses
    an item whose cell the report doesn't list."""
    try:
        root = ET.parse(report).getroot()
    except ET.ParseError as error:
        raise ToolError(f"invalid KLayout report {report}: {error}") from error
    if root.findtext("top-cell") != cell:
        raise ToolError(f"{report} is not of top cell {cell!r}")
    rules = {
        name: report_pb2.Rule(name=name, description=description)
        for name, description in _categories(root.find("categories")).items()
    }
    if not rules:
        raise ToolError(f"{report} has no rules: the deck checked nothing")
    cells = _cells(root, cell)
    for item in root.iterfind("items/item"):
        name = _category_path(item.findtext("category") or "")
        if name not in rules:
            raise ToolError(f"unknown KLayout category: {name!r}")
        qualified = item.findtext("cell") or ""
        if qualified not in cells:
            raise ToolError(
                f"KLayout item of {name!r} is in the cell {qualified!r}, "
                "which the report doesn't list"
            )
        base, variant, placement = cells[qualified]
        violation = rules[name].violations.add()
        for value in item.iterfind("values/value"):
            place = violation.places.add(
                cell=base, variant=variant, value=value.text or ""
            )
            if placement is not None:
                place.first_placement.CopyFrom(placement)
            bounds = _marker_bounds(place.value, dbu_um)
            if bounds is not None:
                place.bounds_nm.CopyFrom(bounds)
        if not violation.places:
            raise ToolError(f"KLayout item has no places: {name!r}")
    return [rules[name] for name in sorted(rules)]


def _klayout(
    resources: Resources,
    config: decks_pb2.KlayoutDrc,
    gds: Path,
    cell: str,
    work: Path,
    *,
    dbu_um: Decimal | None = None,
) -> list[report_pb2.Rule]:
    """Run one deck; a caller checking the same immutable GDS can pass its
    already-read database unit to avoid reading the file again."""
    work.mkdir(parents=True, exist_ok=True)
    report = work / "drc.lyrdb"
    report.unlink(missing_ok=True)
    variables = {v.name: v.value for v in config.variables} | {
        "input": str(gds),
        "report": str(report),
        "topcell": cell,
        "threads": "1",
    }
    command = [str(resources.klayout)]
    for name, value in variables.items():
        command += ["-v", f"{name}={value}"]
    deck = resources.deck_path(config)
    command.append(str(deck))
    result = subprocess.run(
        command,
        cwd=work,
        env=resources.environment(work),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        check=False,
    )
    (work / "klayout.log").write_text(result.stdout + result.stderr)
    if result.returncode or not report.exists():
        raise ToolError(
            f"KLayout failed or wrote no report; see {work / 'klayout.log'}: "
            + (result.stdout + result.stderr)[-1200:]
        )
    # Native reports remain useful without paths specific to this run.
    content = report.read_text()
    portable_deck = config.package_deck or config.deck
    for path, portable in ((gds, gds.name), (deck, portable_deck)):
        for absolute in sorted({str(path), str(path.resolve())}, key=len, reverse=True):
            content = content.replace(absolute, portable)
    return publish(
        report, content, cell, database_unit(gds) if dbu_um is None else dbu_um
    )


def publish(
    report: Path, content: str, cell: str, unit: Decimal
) -> list[report_pb2.Rule]:
    """Writes `content`, a KLayout report of `cell`, a layout of database
    unit `unit`, to `report` in order (`in_order`), and reads it. It is read
    as KLayout wrote it first, so that of several bad markers the one
    refused is the first that KLayout wrote."""
    report.write_text(content)
    rules = read_klayout(report, cell, unit)
    ordered = in_order(content)
    if ordered == content:
        return rules
    report.write_text(ordered)
    return read_klayout(report, cell, unit)


# The report's list of tags and an item's list of values, each element's
# opening and closing line as KLayout indents them.
_CONTAINER = re.compile(r"^ (</?tags>)$|^   (</?values>)$", re.MULTILINE)
# A tag's element, its lines up to its closing one.
_TAG = re.compile(r"^  <tag>\n(?:(?!^  </?tag>$)[\s\S])*^  </tag>$", re.MULTILINE)
# A value's element, which may span lines: its text holds no "<", which XML
# escapes.
_VALUE = re.compile(r"^    <value>([^<]*)</value>$", re.MULTILINE)
# A value's tag, "[#GATE_AREA] float: 0.1008"'s, as KLayout writes a value of
# a marker's property: "#" for a user's tag, and its name a word or quoted.
_VALUE_TAG = re.compile(r"\s*\[(#?)('(?:[^'\\]|\\.)*'|[^\]\s]+)\]\s")


def _tag_order(element: re.Match[str]) -> str:
    """A tag's element's place in the list: its name's, as XML decodes it."""
    return ET.fromstring(element[0]).findtext("name") or ""


def _value_order(element: re.Match[str]) -> tuple[bool, str, bool]:
    """A value's element's place among its item's: an untagged value, a
    marker's geometry, first, then the tagged by their tags' names, as XML
    and KLayout's quoting decode them, a system's tag before a user's."""
    if not element[1].lstrip().startswith("["):
        return False, "", False
    tag = _VALUE_TAG.match(ET.fromstring(element[0]).text or "")
    if tag is None:
        return False, "", False
    quoted = tag[2].startswith("'")
    return True, _unquote(tag[2][1:-1]) if quoted else tag[2], bool(tag[1])


def in_order(content: str) -> str:
    """`content`, a KLayout report as KLayout writes it, with its tags'
    elements in their names' order and each item's values' elements, its
    untagged ones first as KLayout wrote them, then its tagged ones in their
    tags' order: a deck's properties' order, as GF180MCU's antenna deck
    puts them, is that of KLayout's ids of their names, which a run numbers
    as it first meets them, so that two runs of one deck wrote them in
    different orders. Each element keeps its bytes, and a list that isn't
    whole elements as KLayout indents them, or one that doesn't decode,
    stays as KLayout wrote it, as does every other byte, so that a report
    that holds no tags is the same bytes. Each list's lines are scanned
    once."""
    found: list[str] = []
    copied = 0
    opening: re.Match[str] | None = None
    for boundary in _CONTAINER.finditer(content):
        kind = boundary[1] or boundary[2]
        if not kind.startswith("</"):
            opening = boundary
            continue
        if opening is None or (opening[1] or opening[2]) != kind.replace("/", ""):
            continue
        start, end = opening.end() + 1, boundary.start() - 1
        opening = None
        listed = content[start:end]
        tags = kind == "</tags>"
        elements = list((_TAG if tags else _VALUE).finditer(listed))
        if not elements or listed != "\n".join(e[0] for e in elements):
            continue
        try:
            elements.sort(key=_tag_order if tags else _value_order)
        except (ET.ParseError, UnicodeError):
            continue
        found += [content[copied:start], "\n".join(e[0] for e in elements)]
        copied = end
    return "".join([*found, content[copied:]])


_ANTENNA = re.compile(
    r"^Cell: (?P<cell>.*)\n"
    r"Antenna violation detected at plane (?P<plane>.*)\n"
    r"Effective antenna ratio (?P<ratio>\S+) > limit (?P<limit>\S+)\n"
    r"Gate rect \((?P<g0>-?\d+) (?P<g1>-?\d+)\) to \((?P<g2>-?\d+) (?P<g3>-?\d+)\)\n"
    r"Antenna rect \((?P<a0>-?\d+) (?P<a1>-?\d+)\) to \((?P<a2>-?\d+) (?P<a3>-?\d+)\)$",
    re.MULTILINE,
)


def read_antennacheck(errors: str, um_per_unit: float) -> list[report_pb2.Antenna]:
    found: list[report_pb2.Antenna] = []
    for match in _ANTENNA.finditer(errors):
        ratio, limit = float(match["ratio"]), float(match["limit"])
        if limit <= 0:
            raise ToolError("Magic printed a nonpositive antenna limit")
        found.append(
            report_pb2.Antenna(
                cell=match["cell"],
                plane=match["plane"],
                ratio=ratio,
                limit=limit,
                figure=ratio / limit,
                gate=_rect(
                    [float(match[f"g{i}"]) for i in range(4)], um_per_unit * 1000
                ),
                antenna=_rect(
                    [float(match[f"a{i}"]) for i in range(4)], um_per_unit * 1000
                ),
            )
        )
    begun = sum(
        line.startswith("Antenna violation detected") for line in errors.splitlines()
    )
    if begun != len(found):
        raise ToolError(f"Magic printed {begun} antenna violations; read {len(found)}")
    return sorted(
        found,
        key=lambda a: (
            -a.figure,
            a.cell,
            a.plane,
            a.gate.x0,
            a.gate.y0,
            a.antenna.x0,
            a.antenna.y0,
        ),
    )


def _antenna(
    resources: Resources,
    config: decks_pb2.MagicAntenna,
    gds: Path,
    cell: str,
    work: Path,
) -> list[report_pb2.Rule]:
    script = (
        _load(gds, cell, [])
        + f"""
if {{[extract list style] != {_tcl(config.style)}}} {{
    extract style {_tcl(config.style)}
}}
if {{[extract list style] != {_tcl(config.style)}}} {{
    puts "{_MARK} BAD_STYLE"
    quit -noprompt
}}
select top cell
expand
extract do local
extract no all
extract all
puts "{_MARK} SCALE [cif scale out]"
puts "{_MARK} BEFORE [feedback count]"
antennacheck debug
antennacheck
puts "{_MARK} AFTER [feedback count]"
"""
    )
    result, lines = _magic(resources, config.setup, script, work)
    if "BAD_STYLE" in lines:
        raise ToolError(f"Magic has no extraction style {config.style!r}")
    rules = {
        why: report_pb2.Rule(description=why)
        for why in magic_rules.antenna_rules(
            resources.pdk_path(config.setup.tech), config.style
        )
    }
    figures: dict[str, float] = {}
    saw_cell = False
    for line in lines:
        key, _, value = line.partition(" ")
        if key == "CELL" and value == cell and not saw_cell:
            saw_cell = True
        elif key in ("SCALE", "BEFORE", "AFTER") and key not in figures:
            figure = float(value)
            if not math.isfinite(figure) or figure < 0:
                raise ToolError(f"invalid Magic figure: {line!r}")
            figures[key] = figure
        else:
            raise ToolError(f"unexpected Magic output: {line!r}")
    # Without conductors, Magic has no gates to check and prints this
    # terminal result instead of its usual completion line.
    nothing_to_extract = "There is nothing here to extract." in result.stderr
    if (
        not saw_cell
        or ("antennacheck finished." not in result.stdout and not nothing_to_extract)
        or len(figures) != 3
        or figures["SCALE"] <= 0
    ):
        raise ToolError(f"Magic did not check antennas; see {work / 'magic.log'}")
    found = read_antennacheck(result.stderr, figures["SCALE"])
    if nothing_to_extract and found:
        raise ToolError("Magic reported antenna violations with nothing to extract")
    if bool(figures["AFTER"] - figures["BEFORE"]) != bool(found):
        raise ToolError(
            "Magic's antenna feedback disagrees with its printed violations"
        )
    for antenna in found:
        why = f"Antenna violation detected at plane {antenna.plane}"
        if why not in rules:
            raise ToolError(f"unknown Magic antenna rule: {why!r}")
        rule = rules[why]
        violation = rule.violations.add(antenna=antenna)
        violation.places.add(cell=cell, rect=antenna.gate, role="gate")
        violation.places.add(cell=cell, rect=antenna.antenna, role="antenna")
    return [rules[why] for why in sorted(rules)]


def _output_kinds(
    path: Path | None,
) -> dict[
    tuple[str, str],
    tuple[rules_pb2.RuleKind, tuple[rules_pb2.GuidelinePurpose, ...], str, str],
]:
    """Classify configured outputs from the pinned source reading.

    The table is compiled from the PDK's ledger at build time
    (output_kinds.py), so that a run parses no ledger text, and an edit of
    the ledger that changes no output's classification reruns no check.
    Without a table, every output is a mandatory rule.
    """
    if path is None:
        return {}
    try:
        table = output_kinds_pb2.OutputKinds.FromString(path.read_bytes())
    except DecodeError as error:
        raise ValueError(f"cannot decode output kinds {path}: {error}") from error
    return {
        (output.deck, output.name): (
            output.kind,
            tuple(output.purposes),
            output.title,
            output.guideline,
        )
        for output in table.outputs
    }


def layout_metadata(gds: Path) -> tuple[Decimal, list[str]]:
    """Read the database unit in um and top-cell names without their shapes.

    Read afresh each time: callers may rewrite a fixture at the same path.
    A caller checking several decks or tops of an unchanged GDS can pass this
    unit to `_klayout` for each report's coordinate rounding.
    """
    options = kdb.LoadLayoutOptions()
    options.layer_map = kdb.LayerMap()
    options.create_other_layers = False
    layout = kdb.Layout()
    try:
        layout.read(str(gds), options)
    except RuntimeError as error:
        raise ValueError(f"cannot read {gds}: {error}") from error
    return Decimal(repr(layout.dbu)), [cell.name for cell in layout.top_cells()]


def top_cells(gds: Path) -> list[str]:
    """The names of the top cells of `gds`, which reads its cells and
    references alone, none of their shapes."""
    return layout_metadata(gds)[1]


def check(
    config: decks_pb2.Decks,
    gds: Path,
    cell: str,
    work: Path,
    resources: Resources,
) -> report_pb2.Report:
    """Run all configured decks, writing native files below work.

    Violations are data, not a tool failure. No report is returned if a tool
    fails. GDS and tool paths must exist; work may be a new directory.
    """
    validate(config)
    gds, work = gds.resolve(), work.absolute()
    dbu_um, tops = layout_metadata(gds)
    if tops != [cell]:
        raise ValueError(f"GDS must have the single top cell {cell!r}, got {tops}")
    report = report_pb2.Report(
        cell=cell,
        pdk=config.pdk,
        gds_sha256=hashlib.sha256(gds.read_bytes()).hexdigest(),
    )
    classifications = _output_kinds(resources.output_kinds)
    for deck in config.decks:
        directory = work / deck.id
        kind = deck.WhichOneof("runner")
        if kind == "magic_drc":
            rules = _magic_drc(resources, deck.magic_drc, gds, cell, directory)
        elif kind == "klayout_drc":
            rules = _klayout(
                resources, deck.klayout_drc, gds, cell, directory, dbu_um=dbu_um
            )
        else:
            rules = _antenna(resources, deck.magic_antenna, gds, cell, directory)
        for rule in rules:
            rule.kind, purposes, rule.title, rule.guideline = classifications.get(
                (deck.id, rule.name or rule.description), (rules_pb2.rule, (), "", "")
            )
            rule.purposes.extend(purposes)
        rule_count = sum(
            len(rule.violations) for rule in rules if rule.kind == rules_pb2.rule
        )
        guide_count = sum(
            len(rule.violations) for rule in rules if rule.kind == rules_pb2.guideline
        )
        report.decks.add(
            configuration=deck,
            violations=rule_count,
            guideline_findings=guide_count,
            rules=rules,
        )
        report.violations += rule_count
        report.guideline_findings += guide_count
    return report
