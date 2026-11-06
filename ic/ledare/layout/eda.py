"""Runs Magic and netgen: Magic's extraction for LVS (`extract`), netgen's
comparison (`lvs`), and batch Magic (`run_magic`), which the extraction with
parasitics (extraction.py) runs too. It imports neither gdstk nor numpy,
with which that extraction reads and writes GDS, nor the check of the net
names, so that LVS's program (lvs.py) carries none of them."""

from __future__ import annotations

import hashlib
import math
import os
import re
import subprocess
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2
from ic.ledare.pdk.pdk import Pdk

# Lines the Tcl scripts print for this module and extraction.py to parse.
MARK = "LEDARE"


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


def tcl_string(value: str) -> str:
    """`value` as a Tcl word in braces, which Tcl takes literally."""
    if any(c in value for c in "{}\\\n"):
        raise ValueError(f"cannot quote {value!r} for Tcl")
    return "{" + value + "}"


def _magic(
    magic: Path, pdk: Pdk, script: str, workdir: Path
) -> subprocess.CompletedProcess[str]:
    """Runs a Tcl script in batch Magic, in `workdir`, which fails unless
    Magic exits successfully. Magic writes its full output to `magic.log` in
    `workdir`, what it prints and then its errors, which it prints apart."""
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
    return result


def _marked(printed: str) -> list[str]:
    """The lines of `printed` starting with "LEDARE ", without that
    prefix."""
    prefix = MARK + " "
    return [
        line[len(prefix) :] for line in printed.splitlines() if line.startswith(prefix)
    ]


def run_magic(magic: Path, pdk: Pdk, script: str, workdir: Path) -> list[str]:
    """Runs a Tcl script in batch Magic, in `workdir`.

    Returns the lines the script printed starting with "LEDARE ", without that
    prefix. Magic writes its full output to `magic.log` in `workdir`.
    """
    return _marked(_magic(magic, pdk, script, workdir).stdout)


def load_top_cell(gds: Path) -> str:
    """Tcl that reads `gds` and loads its single top cell as `cell`."""
    return f"""
gds read {tcl_string(str(gds))}
set tops {{}}
foreach name [cellname list top] {{
    if {{$name != "(UNNAMED)"}} {{ lappend tops $name }}
}}
if {{[llength $tops] != 1}} {{
    puts "{MARK} TOPS $tops"
    quit -noprompt
}}
set cell [lindex $tops 0]
load $cell
puts "{MARK} CELL $cell"
"""


def loaded_cell(lines: list[str], gds: Path) -> str:
    """The cell that `load_top_cell` loaded, from the lines that Magic
    printed (`run_magic`)."""
    for line in lines:
        if line.startswith("TOPS "):
            raise ToolError(f"{gds} must have one top cell, not {line[5:]!r}")
        if line.startswith("CELL "):
            return line[5:]
    raise ToolError(f"magic did not read {gds}")


def extract(magic: Path, pdk: Pdk, gds: Path, workdir: Path) -> tuple[str, Path]:
    """Extracts the top cell of `gds` as a netlist for LVS.

    Returns the cell's name and the netlist.
    """
    netlist = workdir / "extracted.spice"
    script = (
        load_top_cell(gds)
        + f"""
extract all
ext2spice lvs
ext2spice -o {tcl_string(str(netlist))}
"""
    )
    cell = loaded_cell(run_magic(magic, pdk, script, workdir), gds)
    if not netlist.exists():
        raise ToolError(f"magic did not extract {gds}; see {workdir / 'magic.log'}")
    netlist.write_text(in_netlist_units(netlist.read_text(), pdk))
    return cell, netlist


def in_netlist_units(spice: str, pdk: Pdk, unscaled: bool = False) -> str:
    """`spice`, a netlist that Magic extracted, with each diode's area and
    perimeter divided by what Magic multiplies them by beyond the netlists'
    units (`DiodeSpice.extracted_area_factor` and
    `extracted_perimeter_factor` in pdk.proto), as the schematic's
    netlists write them and ngspice takes them. Of a netlist that Magic
    wrote `unscaled` (`ext2spice scale off`, as the extraction with
    parasitics writes it), a perimeter that the tech file gives no factor
    is multiplied by 1e6 too, as Magic writes it at 1e-12 of its length
    in metres rather than 1e-6 (ext2spice.c, spcWriteParams, its case 'p':
    GF180MCU's diodes' "pj=4p" for 4 um; the DRC package's upstream
    finding gf180-magic-ext2spice-diode-perimeter), where it is below half
    the perimeter of a square of the diode's area, the least of any
    rectangle's, as no drawn diode's is: so a Magic that writes it right is
    taken as it writes it."""
    classes = {
        c.cell.lower(): c.spice
        for c in pdk.descriptor.diode_classes
        if c.spice.extracted_area_factor > 1
        or c.spice.extracted_perimeter_factor > 1
        or unscaled
    }
    if not classes:
        return spice
    lines: list[str] = []
    for line in spice.splitlines(keepends=True):
        words = line.split()
        cell = next((w for w in reversed(words) if "=" not in w), "").lower()
        if words and words[0][0].upper() in "XD" and cell in classes:
            line = _diode_line(line, classes[cell], unscaled)
        lines.append(line)
    return "".join(lines)


def _diode_line(line: str, spice: pdk_pb2.DiodeSpice, unscaled: bool) -> str:
    """A diode's `line` of an extracted netlist, with its area and its
    perimeter in the netlists' units (`in_netlist_units`), each written as
    a number, the others as they are."""
    values = {
        name.lower(): _number(value) for name, value in re.findall(r"(\S+)=(\S+)", line)
    }
    area = values.get(spice.area.lower())
    perimeter = values.get(spice.perimeter.lower())
    if area is None or perimeter is None:
        return line
    area /= spice.extracted_area_factor
    perimeter /= spice.extracted_perimeter_factor
    if (
        unscaled
        and spice.extracted_perimeter_factor == 1
        and perimeter < 2 * math.sqrt(area)
    ):
        perimeter *= 1e6
    found = {spice.area.lower(): area, spice.perimeter.lower(): perimeter}

    def written(match: re.Match[str]) -> str:
        name = match[1]
        return f"{name}={found[name.lower()]!r}" if name.lower() in found else match[0]

    return re.sub(r"(\S+)=(\S+)", written, line)


# The SI prefixes that Magic writes values with, by their letter.
_PREFIXES = {"a": 1e-18, "f": 1e-15, "p": 1e-12, "n": 1e-9, "u": 1e-6, "m": 1e-3}


def _number(value: str) -> float:
    """A value that Magic writes, a number with an SI prefix or none."""
    prefix = value[-1:].lower()
    if prefix in _PREFIXES:
        return float(value[:-1]) * _PREFIXES[prefix]
    return float(value)


def extracted_cells(pdk: Pdk) -> dict[str, str]:
    """The cells that Magic extracts devices of `pdk` as, where they differ
    from the schematic's, and the schematic's (see `names.check`)."""
    return {
        capacitor.extracted_cell: capacitor.cell
        for capacitor in pdk.descriptor.capacitor_classes
        if capacitor.extracted_cell
    }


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
