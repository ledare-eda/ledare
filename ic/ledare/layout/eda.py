"""Runs Magic and netgen on layouts, with a PDK's setup files."""

from __future__ import annotations

import os
import re
import subprocess
from dataclasses import dataclass
from pathlib import Path

from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk.pdk import Pdk

# Lines the Tcl scripts below print for this module to parse.
_MARK = "LEDARE"


class ToolError(RuntimeError):
    """Magic or netgen failed, or didn't print what was expected."""


def _environment(pdk: Pdk) -> dict[str, str]:
    environment = dict(os.environ)
    environment["PDK_ROOT"] = str(pdk_lib.root(pdk))
    return environment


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


def _load_top_cell(gds: Path) -> str:
    """Tcl that reads `gds` and loads its single top cell as `cell`."""
    return f"""
gds read {_tcl_string(str(gds))}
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


def drc(magic: Path, pdk: Pdk, gds: Path, workdir: Path, style: str) -> Drc:
    """Runs Magic's DRC with rule deck `style` on the top cell of `gds`."""
    script = (
        _load_top_cell(gds)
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


def extract_parasitics(magic: Path, pdk: Pdk, gds: Path, workdir: Path) -> Path:
    """Extracts the top cell of `gds` with its parasitic capacitances, for
    simulation. Returns the netlist: one subcircuit, named after the cell.

    Capacitances include coupling between nets; wire resistance is not
    extracted. Devices get their source and drain geometry (ad, as, pd, ps).
    """
    netlist = workdir / "extracted.spice"
    script = (
        _load_top_cell(gds)
        + f"""
extract do capacitance
extract do coupling
extract all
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
    return netlist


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
