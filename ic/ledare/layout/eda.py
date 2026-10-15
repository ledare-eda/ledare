"""Runs Magic, netgen and KLayout on layouts, with a PDK's setup files."""

from __future__ import annotations

import datetime
import hashlib
import os
import re
import subprocess
import xml.etree.ElementTree as ElementTree
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path

import gdstk
from python.runfiles import runfiles

from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk.pdk import Pdk

# Lines the Tcl scripts below print for this module to parse.
_MARK = "LEDARE"

# The time written into the GDS files made here, rather than the time they
# are made: Magic writes a cell's time into its .ext file, which would then
# differ from one extraction to the next.
_GDS_TIMESTAMP = datetime.datetime(2000, 1, 1)

# The first line of an extracted netlist, which says which GDS it is of.
_EXTRACTED_FROM = "* ledare: extracted from the GDS with sha256 "


class ToolError(RuntimeError):
    """Magic, netgen or KLayout failed, or didn't print what was expected."""


def _environment(pdk: Pdk) -> dict[str, str]:
    environment = dict(os.environ)
    # The tools' wrappers (Magic's, netgen's and KLayout's) find their files
    # in the runfiles. Tests set RUNFILES_DIR, but `bazel run` doesn't pass it
    # on to subprocesses.
    files = runfiles.Create()
    if files is not None:
        environment.update(files.EnvVars())
    environment["PDK_ROOT"] = str(pdk_lib.root(pdk))
    # Magic reads a GDS cell's date in the local time zone and writes it into
    # the cell's .ext file, which would then differ from machine to machine.
    environment["TZ"] = "UTC"
    return environment


def gds_sha256(gds: Path) -> str:
    """The SHA-256 of the file `gds`, in hex, which ties an LVS report and an
    extracted netlist to the layout they are of."""
    return hashlib.sha256(gds.read_bytes()).hexdigest()


def extracted_from(spice: str) -> str | None:
    """The `gds_sha256` of the GDS that the netlist `spice` was extracted from
    by `extract_parasitics`, or None if it doesn't say."""
    first = spice.split("\n", 1)[0]
    return (
        first.removeprefix(_EXTRACTED_FROM)
        if first.startswith(_EXTRACTED_FROM)
        else None
    )


def _tcl_string(value: str) -> str:
    """`value` as a Tcl word in braces, which Tcl takes literally."""
    if any(c in value for c in "{}\\\n"):
        raise ValueError(f"cannot quote {value!r} for Tcl")
    return "{" + value + "}"


def run_magic(magic: Path, pdk: Pdk, script: str, workdir: Path) -> list[str]:
    """Runs a Tcl script in batch Magic, in `workdir`.

    Returns the lines the script printed starting with "LEDARE ", without that
    prefix. Magic writes its full output to `magic.log` in `workdir`.
    """
    workdir.mkdir(parents=True, exist_ok=True)
    (workdir / "script.tcl").write_text(script + "\nquit -noprompt\n")
    rcfile = pdk_lib.root(pdk) / pdk.descriptor.verification.magicrc
    command = [str(magic), "-dnull", "-noconsole", "-rcfile", str(rcfile), "script.tcl"]
    result = subprocess.run(
        command,
        cwd=workdir,
        env=_environment(pdk),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        check=False,
    )
    (workdir / "magic.log").write_text(result.stdout + result.stderr)
    if result.returncode != 0:
        raise ToolError(f"magic failed; see {workdir / 'magic.log'}")
    prefix = _MARK + " "
    return [
        line[len(prefix) :]
        for line in result.stdout.splitlines()
        if line.startswith(prefix)
    ]


def _load_top_cell(gds: Path, mask_hints: Sequence[str] = ()) -> str:
    """Tcl that reads `gds` and loads its single top cell as `cell`, keeping
    the GDS layers `mask_hints` as drawn (see MagicDrc in pdk.proto)."""
    hints = f"gds maskhints {_tcl_string(','.join(mask_hints))}\n" if mask_hints else ""
    return f"""
{hints}gds read {_tcl_string(str(gds))}
set tops {{}}
foreach name [cellname list top] {{
    if {{$name != "(UNNAMED)"}} {{ lappend tops $name }}
}}
if {{[llength $tops] != 1}} {{
    puts "{_MARK} TOPS $tops"
    quit -noprompt
}}
set cell [lindex $tops 0]
load $cell
puts "{_MARK} CELL $cell"
"""


def _cell(lines: list[str], gds: Path) -> str:
    for line in lines:
        if line.startswith("TOPS "):
            raise ToolError(f"{gds} must have one top cell, not {line[5:]!r}")
        if line.startswith("CELL "):
            return line[5:]
    raise ToolError(f"magic did not read {gds}")


@dataclass
class Drc:
    cell: str
    violations: int
    # Violations by rule description.
    rules: dict[str, int]


def drc(
    magic: Path,
    pdk: Pdk,
    gds: Path,
    workdir: Path,
    style: str,
    mask_hints: Sequence[str] = (),
) -> Drc:
    """Runs Magic's DRC with rule deck `style` on the top cell of `gds`,
    keeping the GDS layers `mask_hints` as drawn."""
    script = (
        _load_top_cell(gds, mask_hints)
        + f"""
drc style {style}
if {{[drc list style] != {_tcl_string(style)}}} {{
    puts "{_MARK} STYLE [drc list style]"
    quit -noprompt
}}
drc euclidean on
select top cell
# Error areas can extend past the cell's bounding box, and errors are only
# listed inside the box.
box grow c 10um
drc check
drc catchup
puts "{_MARK} COUNT [drc listall count total]"
foreach {{why boxes}} [drc listall why] {{
    puts "{_MARK} RULE [llength $boxes] $why"
}}
"""
    )
    lines = run_magic(magic, pdk, script, workdir)
    cell = _cell(lines, gds)
    rules: dict[str, int] = {}
    count = None
    for line in lines:
        if line.startswith("STYLE "):
            raise ToolError(f"magic has no DRC style {style!r}, but {line[6:]!r}")
        if line.startswith("COUNT "):
            count = int(line.split()[1] or 0)
        match = re.fullmatch(r"RULE (\d+) (.*)", line)
        if match:
            rules[match[2]] = rules.get(match[2], 0) + int(match[1])
    if count is None:
        raise ToolError(f"magic did not check {gds}; see {workdir / 'magic.log'}")
    # The count is per cell, so an error in a subcell counts once in it and
    # again in each cell that uses it; the listed error areas are the errors
    # of the layout as a whole.
    violations = sum(rules.values())
    if count and not violations:
        raise ToolError(f"magic counted {count} errors in {gds} but listed none")
    return Drc(cell, violations, rules)


# Threads for a KLayout DRC run's operations. Tests run in parallel, and a
# block's layout takes seconds on one thread.
_KLAYOUT_THREADS = 1

# Deck variables that klayout_drc sets itself.
_KLAYOUT_VARIABLES = ("input", "report", "topcell", "threads")


def _top_cell(gds: Path) -> str:
    """The name of the single top cell of `gds`."""
    tops = [cell.name for cell in gdstk.read_gds(str(gds)).top_level()]
    if len(tops) != 1:
        raise ToolError(f"{gds} must have one top cell, not {' '.join(tops)!r}")
    return tops[0]


def _report_categories(
    categories: ElementTree.Element | None, path: str = ""
) -> dict[str, str]:
    """The descriptions of a KLayout report's categories, by path ("a.b")."""
    found: dict[str, str] = {}
    for category in [] if categories is None else categories.findall("category"):
        name = path + (category.findtext("name") or "")
        found[name] = " ".join((category.findtext("description") or name).split())
        found |= _report_categories(category.find("categories"), name + ".")
    return found


def _unquote(quoted: str) -> str:
    """Undoes KLayout's tl::to_quoted_string, without the quotes: backslash
    escapes, with bytes other than printable ASCII as octal (of UTF-8)."""
    escapes = {"n": b"\n", "r": b"\r", "t": b"\t"}
    raw = re.sub(
        rb"\\([0-7]{3}|.)",
        lambda m: (
            bytes([int(m[1], 8)])
            if len(m[1]) == 3
            else escapes.get(m[1].decode("latin-1"), m[1])
        ),
        quoted.encode(),
    )
    return raw.decode()


def _category_path(reference: str) -> str:
    """An item's category (e.g. "'M1.1'", or "a.'b.c'") as a path of names."""
    names = re.findall(r"'((?:[^'\\]|\\.)*)'|([^.']+)", reference)
    return ".".join(_unquote(quoted) if quoted else plain for quoted, plain in names)


def read_klayout_report(report: Path, cell: str) -> dict[str, int]:
    """The violations in a KLayout DRC report of `cell`, by the description of
    their rule. A violation in a subcell counts once, not once per instance.
    """
    root = ElementTree.parse(report).getroot()
    if root.findtext("top-cell") != cell:
        raise ToolError(f"{report} is of {root.findtext('top-cell')!r}, not {cell!r}")
    descriptions = _report_categories(root.find("categories"))
    # KLayout makes a category for every rule the deck checks, violated or
    # not. A deck whose options select no rules still exits successfully.
    if not descriptions:
        raise ToolError(f"{report} has no rules: the deck checked nothing")
    rules: dict[str, int] = {}
    for item in root.iterfind("items/item"):
        path = _category_path(item.findtext("category") or "")
        rule = descriptions.get(path, path)
        rules[rule] = rules.get(rule, 0) + 1
    return rules


def klayout_drc(strmrun: Path, pdk: Pdk, gds: Path, workdir: Path) -> Drc:
    """Runs the PDK's KLayout DRC deck on the top cell of `gds`.

    Violations are the items of the report the deck writes; see
    `read_klayout_report`.
    """
    config = pdk.descriptor.verification.klayout_drc
    if not config.deck:
        raise ToolError(f"{pdk.name} has no KLayout DRC deck")
    reserved = [v.name for v in config.variables if v.name in _KLAYOUT_VARIABLES]
    if reserved:
        raise ToolError(
            f"{pdk.name}'s KLayout DRC sets {', '.join(reserved)}, which Ledare sets"
        )
    cell = _top_cell(gds)
    workdir.mkdir(parents=True, exist_ok=True)
    report = workdir / "drc.lyrdb"
    # The deck can exit successfully without writing a report.
    report.unlink(missing_ok=True)
    variables = {v.name: v.value for v in config.variables} | {
        "input": str(gds),
        "report": str(report),
        "topcell": cell,
        "threads": str(_KLAYOUT_THREADS),
    }
    command = [str(strmrun)]
    for name, value in variables.items():
        command += ["-v", f"{name}={value}"]
    command.append(str(pdk_lib.root(pdk) / config.deck))
    environment = _environment(pdk)
    # Set by `bazel run`; the launcher would change to it.
    environment.pop("BUILD_WORKING_DIRECTORY", None)
    result = subprocess.run(
        command,
        cwd=workdir,
        env=environment,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        check=False,
    )
    log = workdir / "klayout.log"
    log.write_text(result.stdout + result.stderr)
    # The deck exits successfully whether or not it finds violations, but not
    # when it fails.
    if result.returncode != 0:
        raise ToolError(f"klayout failed; see {log}")
    if not report.exists():
        raise ToolError(f"klayout wrote no report; see {log}")
    rules = read_klayout_report(report, cell)
    return Drc(cell, sum(rules.values()), rules)


def pdk_drc(
    pdk: Pdk, gds: Path, workdir: Path, magic: Path, strmrun: Path
) -> tuple[str, Drc]:
    """Runs the DRC decks the PDK's descriptor names, in Magic and in KLayout
    (`strmrun`, from //tools/klayout), on the top cell of `gds`.

    Returns the tools and decks, e.g. "magic drc(full)", and the result, with
    the violations of every deck.
    """
    verification = pdk.descriptor.verification
    decks: list[str] = []
    results: list[Drc] = []
    if verification.HasField("magic_drc"):
        config = verification.magic_drc
        decks.append(f"magic {config.style}")
        results.append(drc(magic, pdk, gds, workdir, config.style, config.mask_hints))
    if verification.HasField("klayout_drc"):
        variables = " ".join(
            f"{v.name}={v.value}" for v in verification.klayout_drc.variables
        )
        deck = Path(verification.klayout_drc.deck).name
        decks.append(f"klayout {deck} {variables}".strip())
        results.append(klayout_drc(strmrun, pdk, gds, workdir))
    if not results:
        raise ToolError(f"{pdk.name} has no DRC deck")
    rules: dict[str, int] = {}
    for result in results:
        for rule, count in result.rules.items():
            rules[rule] = rules.get(rule, 0) + count
    violations = sum(result.violations for result in results)
    return "; ".join(decks), Drc(results[0].cell, violations, rules)


def extract(magic: Path, pdk: Pdk, gds: Path, workdir: Path) -> tuple[str, Path]:
    """Extracts the top cell of `gds` as a netlist for LVS.

    Returns the cell's name and the netlist.
    """
    netlist = workdir / "extracted.spice"
    script = (
        _load_top_cell(gds)
        + f"""
extract all
ext2spice lvs
ext2spice -o {_tcl_string(str(netlist))}
"""
    )
    cell = _cell(run_magic(magic, pdk, script, workdir), gds)
    if not netlist.exists():
        raise ToolError(f"magic did not extract {gds}; see {workdir / 'magic.log'}")
    return cell, netlist


def _flat(gds: Path, workdir: Path) -> Path:
    """`gds`, or if it has subcells, a copy of it flattened into its top cell
    with only the top cell's labels: the labels of subcells' pins name nets
    of the subcells, which would join nets of the same name."""
    library = gdstk.read_gds(str(gds))
    if len(library.cells) == 1:
        return gds
    tops = library.top_level()
    if len(tops) != 1:
        raise ToolError(f"{gds} must have one top cell, not {len(tops)}")
    (top,) = tops
    if not isinstance(top, gdstk.Cell):
        raise ToolError(f"{gds}: the top cell is not a cell")
    labels = [label.copy() for label in top.labels]
    flat = top.copy(top.name).flatten()
    flat.remove(*flat.labels)
    flat.add(*labels)
    result = gdstk.Library(library.name, library.unit, library.precision)
    result.add(flat)
    workdir.mkdir(parents=True, exist_ok=True)
    path = workdir / "flat.gds"
    result.write_gds(str(path), timestamp=_GDS_TIMESTAMP)
    return path


def extract_parasitics(magic: Path, pdk: Pdk, gds: Path, workdir: Path) -> Path:
    """Extracts the top cell of `gds` with its parasitic capacitances, for
    simulation. Returns the netlist: one subcircuit, named after the cell,
    after a comment that records the GDS's hash (see `extracted_from`).

    A layout with subcells is extracted flat, so that the capacitance and
    resistance of wires is the same wherever in the hierarchy they are.

    Capacitances include coupling between nets. Every net with wire
    resistance becomes a network of resistors, whose nodes are named after
    the net (e.g. `outp.n3`), with the net's capacitance to substrate spread
    over them; if the network replaces the net's node, its coupling
    capacitances are on the network's largest node. (Magic is patched for
    this; see tools/magic.) Devices get their source and drain geometry (ad,
    as, pd, ps).
    """
    gds_hash = gds_sha256(gds)
    netlist = workdir / "extracted.spice"
    script = (
        _load_top_cell(_flat(gds, workdir))
        + f"""
extract do capacitance
extract do coupling
extract do resistance
# By default, Magic leaves out nets whose resistance it estimates at under
# 10 ohms, or whose RC delay at under 1 ps. But resistance also matters at DC,
# e.g. in the sources of a current mirror, and the estimate leaves out
# contacts and vias: a GF180MCU transistor's drain wiring estimated under 10
# ohms has 15.
extresist threshold 0
extresist mindelay 0
# Magic drops resistors below `minres` (default 1 ohm) where it can, and in
# doing so can merge a port's node into another, which then has the other's
# name, leaving the port unconnected. 1 milliohm keeps them.
extresist minres 1
extract all
ext2spice extresist on
ext2spice format ngspice
# Physical units: Magic would otherwise write GF180MCU sizes in its internal
# units with a global ".option scale", which rescales every other device.
ext2spice scale off
ext2spice subcircuit top on
ext2spice cthresh 0
ext2spice -o {_tcl_string(str(netlist))}
"""
    )
    _cell(run_magic(magic, pdk, script, workdir), gds)
    if not netlist.exists():
        raise ToolError(f"magic did not extract {gds}; see {workdir / 'magic.log'}")
    netlist.write_text(f"{_EXTRACTED_FROM}{gds_hash}\n" + netlist.read_text())
    unconnected = _unconnected_pins(netlist.read_text())
    if unconnected:
        raise ToolError(
            f"pins {', '.join(unconnected)} of {gds} are connected to nothing in "
            f"the extracted netlist {netlist}"
        )
    return netlist


def _unconnected_pins(spice: str) -> list[str]:
    """The pins of the subcircuits in `spice` that no element uses."""
    unconnected: list[str] = []
    pins: list[str] = []
    used: set[str] = set()
    header = False
    for line in spice.splitlines():
        words = line.split()
        if not words or words[0].startswith("*"):
            continue
        keyword = words[0].lower()
        if keyword == ".subckt":
            pins, used, header = [w for w in words[2:] if "=" not in w], set(), True
            continue
        if keyword.startswith("+") and header:
            pins += [w for w in words[1:] if "=" not in w]
            continue
        header = False
        if keyword == ".ends":
            unconnected += [pin for pin in pins if pin not in used]
            pins = []
        else:
            used.update(words[1:])
    return unconnected


@dataclass
class Lvs:
    netlists_match: bool
    properties_match: bool
    result: str


def lvs(
    netgen: Path,
    pdk: Pdk,
    layout: tuple[Path, str],
    schematic: tuple[Path, str],
    workdir: Path,
) -> Lvs:
    """Compares subcircuit `layout` with subcircuit `schematic` in netgen.

    Each is a netlist file and the name of the subcircuit in it. netgen's
    report is `lvs.report` in `workdir`.
    """
    workdir.mkdir(parents=True, exist_ok=True)
    setup = pdk_lib.root(pdk) / pdk.descriptor.verification.netgen_setup
    report = workdir / "lvs.report"
    command = [
        str(netgen),
        "-batch",
        "lvs",
        f"{layout[0]} {layout[1]}",
        f"{schematic[0]} {schematic[1]}",
        str(setup),
        str(report),
    ]
    result = subprocess.run(
        command,
        cwd=workdir,
        env=_environment(pdk),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        check=False,
    )
    (workdir / "netgen.log").write_text(result.stdout + result.stderr)
    # netgen exits with 0 even if the netlists differ, so only the report
    # tells.
    if result.returncode != 0 or not report.exists():
        raise ToolError(f"netgen failed; see {workdir / 'netgen.log'}")
    text = report.read_text()
    final = re.findall(r"^Final result: (.*)$", text, re.MULTILINE)
    if not final:
        raise ToolError(f"netgen gave no result; see {report}")
    return Lvs(
        netlists_match=final[-1].strip() == "Circuits match uniquely.",
        properties_match="Property errors were found" not in text,
        result=final[-1].strip(),
    )
