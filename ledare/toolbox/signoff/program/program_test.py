# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds the sign-off program in Rust (program.rs, main.rs), run as the action
runs it, a process on files, to what main.py, which step 15g6b of
proposals/done/layout_in_rust.md deleted, gave of the same files and runfiles,
and its command line as the sign-off programs' parser reads it (step 19e):
its paths and the system's errors of them, its PDK's runfiles as rules_python found them, and
each error, with status 1, in the class and the words that Python raised.
Files whose messages decode the same report the same bytes. The checks'
reports themselves are held by each check's tests and the conformance tests,
through measuring.py."""

from __future__ import annotations

import errno
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from collections.abc import Iterator, Sequence
from contextlib import contextmanager
from pathlib import Path
from unittest import mock

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.pdk import manifest_pb2, pdk_pb2
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.signoff import hazard_fixtures, report_pb2

PDKS = ("gf180mcuD", "sky130A")


def _runfile(path: str) -> Path:
    found = runfiles.Create()
    assert found is not None
    located = found.Rlocation(path)
    assert located is not None
    return Path(located)


PROGRAM = _runfile(own_path("ledare/toolbox/signoff/program/signoff_program"))

# The inputs of each conformance fixture on each PDK and the reports that
# main.py gave of them, before step 15g6b deleted it, each of the sign-off
# tool's configuration of the catalogue filled that main.py read
# (measuring.py's `tool_config`).
TESTDATA = _runfile(
    own_path("ledare/toolbox/signoff/program/testdata/gf180mcuD/descriptor.binpb")
).parent.parent

# Each PDK's sign-off tool's configuration, found before a test stages
# runfiles of its own.
CONFIGS = {
    pdk: _runfile(own_path(f"pdks/{pdk}/signoff_tool_config.binpb")) for pdk in PDKS
}


def _varint(value: int) -> bytes:
    written = bytearray()
    while value >= 0x80:
        written.append(value & 0x7F | 0x80)
        value >>= 7
    written.append(value)
    return bytes(written)


def _field(number: int, data: bytes) -> bytes:
    return _varint(number << 3 | 2) + _varint(len(data)) + data


def _number(message: type[Message], name: str) -> int:
    """The number of `message`'s field `name`."""
    descriptor = message.DESCRIPTOR
    assert descriptor is not None
    return descriptor.fields_by_name[name].number


# What a command line gives: the report's bytes; or the status and the
# error's line, `<class>: <words>`; or, of a line that the parser ends, its
# status alone, 0 of the help and 2 of a refusal, whose words are the
# program's own.
Given = bytes | tuple[int, str]


def _error(words: str) -> tuple[int, str]:
    """An error's outcome: status 1 and its line, as a traceback ends it."""
    return (1, f"{words}\n")


def _takes_undecodable_names(directory: bytes) -> bool:
    """Whether the file system takes, in `directory`, a name that holds a
    byte of no UTF-8, found by making one. Linux's file systems take any
    bytes, so there a refusal fails the test rather than skipping its case,
    which a skip's pass would hide. Elsewhere a refusal is the name's
    encoding only where an ASCII name in the same place is made and the
    other is refused with EPERM, as APFS refuses it, or EILSEQ, as a file
    system that holds names to UTF-8 does; any other error is raised."""
    plain = directory + b"/probe-ascii"
    os.mkdir(plain)
    os.rmdir(plain)
    undecodable = directory + b"/probe-\xff"
    try:
        os.mkdir(undecodable)
    except OSError as refused:
        if sys.platform.startswith("linux"):
            raise
        if refused.errno in (errno.EPERM, errno.EILSEQ):
            return False
        raise
    os.rmdir(undecodable)
    return True


@contextmanager
def _runfiles_of(descriptors: dict[str, bytes]) -> Iterator[Path]:
    """Runfiles of their own, by RUNFILES_DIR: each PDK's descriptor and
    models' bins, and `descriptors` by their names."""
    with tempfile.TemporaryDirectory(dir=os.environ.get("TEST_TMPDIR")) as directory:
        pdks = Path(directory) / own_path("pdks")
        pdks.mkdir(parents=True)
        for name in PDKS:
            pdk_dir = pdks / name
            pdk_dir.mkdir(parents=True, exist_ok=True)
            for suffix in (".binpb", "_model_bins.binpb"):
                copied = _runfile(own_path(f"pdks/{name}/{name}{suffix}")).read_bytes()
                (pdk_dir / f"{name}{suffix}").write_bytes(copied)
        for name, data in descriptors.items():
            pdk_dir = pdks / name
            pdk_dir.mkdir(parents=True, exist_ok=True)
            (pdk_dir / f"{name}.binpb").write_bytes(data)
        environment = {
            k: v for k, v in os.environ.items() if k != "RUNFILES_MANIFEST_FILE"
        }
        environment["RUNFILES_DIR"] = directory
        with mock.patch.dict(os.environ, environment, clear=True):
            yield pdks


# A block of two MIM capacitors that no group holds, C1 from a to b and C2
# from c to d, each 5 by 10 um, their plates 20 um apart.
_MIM_PLATES = ((0, "a", "b"), (20_000, "c", "d"))


def _mim_parent(
    pdk_name: str,
    records: tuple[str, str],
    sibling: hazard_fixtures.Fixture | None,
) -> tuple[bytes, bytes]:
    """The cells and the circuit of `parent`, which places `_MIM_PLATES`'
    block at X1, its plates drawn right and recorded of `records`' devices,
    in their order, 200 um from `sibling`'s cell at X2, where given."""
    pdk = pdk_testing.load(pdk_name)
    layout = pdk.descriptor.layout.capacitors[0]
    library = cell_pb2.Library(top="parent", pdk=pdk_name)
    package = circuit_pb2.Package(top="parent")
    if sibling is not None:
        library.MergeFrom(sibling.cell.library(pdk_name))
        library.top = "parent"
        package.MergeFrom(sibling.circuit)
        package.top = "parent"
    caps = library.cells.add(name="caps")
    for (x, top, bottom), device in zip(_MIM_PLATES, records, strict=True):
        plate = cell_pb2.Rect(x0=x, y0=0, x1=x + 5_000, y1=10_000)
        caps.geometry.shapes.add(
            layer=layout.plate, rect=plate, net=top, source=cell_pb2.Shape.GENERATED
        )
        caps.geometry.shapes.add(
            layer=layout.bottom,
            rect=cell_pb2.Rect(x0=x - 1_000, y0=-1_000, x1=x + 6_000, y1=11_000),
            net=bottom,
            source=cell_pb2.Shape.GENERATED,
        )
        caps.geometry.passives.add(device=device, rect=plate)
    module = package.modules.add(name="caps")
    module.ports.extend(
        circuit_pb2.Port(name=net, direction=circuit_pb2.Port.INOUT) for net in "abcd"
    )
    for name, (_, top, bottom) in zip(("C1", "C2"), _MIM_PLATES, strict=True):
        module.netlist.devices.add(
            name=name,
            pdk_capacitor=circuit_pb2.PdkCapacitor(
                a=top,
                b=bottom,
                cell=layout.cell,
                device_class="mim",
                width_nm=5_000,
                length_nm=10_000,
                multiplier=1,
            ),
        )
    parent = library.cells.add(name="parent")
    parent.geometry.placements.add(name="X1", cell="caps", x=200_000)
    netlist = package.modules.add(name="parent").netlist
    netlist.instances.add(
        name="X1",
        module="caps",
        connections=[circuit_pb2.Connection(port=net, net=net) for net in "abcd"],
    )
    if sibling is not None:
        parent.geometry.placements.add(name="X2", cell=sibling.circuit.top)
        (placed,) = (
            m for m in sibling.circuit.modules if m.name == sibling.circuit.top
        )
        netlist.instances.add(
            name="X2",
            module=placed.name,
            connections=[
                circuit_pb2.Connection(port=port.name, net=port.name)
                for port in placed.ports
            ],
        )
    return library.SerializeToString(), package.SerializeToString()


class ProgramTest(unittest.TestCase):
    def setUp(self) -> None:
        self.where = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        self.addCleanup(shutil.rmtree, self.where)
        self.pdk = pdk_testing.load("gf180mcuD")
        self.fixture = hazard_fixtures.FIXTURES["tap_distance"](self.pdk)

    def _manifest(
        self,
        *,
        name: str = "gf180mcuD",
        descriptor: str | None = None,
        model_bins: str | None = None,
        path_kind: manifest_pb2.PdkManifest.PathKind = manifest_pb2.PdkManifest.RLOCATION_PATH,
        filename: str = "manifest.binpb",
    ) -> Path:
        manifest = manifest_pb2.PdkManifest(
            name=name,
            path_kind=path_kind,
            descriptor=descriptor
            if descriptor is not None
            else own_path(f"pdks/{name}/{name}.binpb"),
            model_bins=model_bins
            if model_bins is not None
            else own_path(f"pdks/{name}/{name}_model_bins.binpb"),
        )
        out = self.where / filename
        out.write_bytes(manifest.SerializeToString())
        return out

    def _argv(
        self,
        cells: bytes | None = None,
        circuit: bytes | None = None,
        config: bytes | None = None,
        pdk_manifest: Path | str | None = None,
        paths: dict[str, str | bytes] | None = None,
    ) -> list[str | bytes]:
        """The command line of a report, of these files' bytes or the
        fixture's, and of `paths` in place of their files' and the report's:
        a str the path, bytes the whole argument. Each call writes the
        files anew, so that a line is made just before it runs."""
        paths = paths or {}
        files = {
            "cells": cells
            if cells is not None
            else self.fixture.cell.library("gf180mcuD").SerializeToString(),
            "circuit": circuit
            if circuit is not None
            else self.fixture.circuit.SerializeToString(),
            "config": config
            if config is not None
            else CONFIGS["gf180mcuD"].read_bytes(),
        }
        argv: list[str | bytes] = ["report"]
        for name, data in files.items():
            (self.where / name).write_bytes(data)
            given = paths.get(name, str(self.where / name))
            argv.append(given if isinstance(given, bytes) else f"--{name}={given}")
        report = paths.get("report", str(self.where / "report"))
        argv.append(report if isinstance(report, bytes) else f"--report={report}")
        manifest = (
            pdk_manifest
            if pdk_manifest is not None
            else pdk_testing.manifest_path("gf180mcuD")
        )
        argv.insert(3, f"--pdk-manifest={manifest}")
        return argv

    def _given(self, argv: Sequence[str | bytes], report: Path | None = None) -> Given:
        """What the program gives of `argv`, its report at `report` or the
        line's own."""
        report = report or self.where / "report"
        if report.is_file():
            report.unlink()
        done = subprocess.run([PROGRAM, *argv], capture_output=True, check=False)
        if done.returncode == 2:
            return (2, "")
        if done.returncode:
            return (done.returncode, done.stderr.decode())
        if not report.exists():
            return (0, "")
        return report.read_bytes()

    def _plain(self) -> bytes:
        """The report of the fixture's own files."""
        found = self._given(self._argv())
        assert isinstance(found, bytes), found
        return found

    def test_an_error_crosses_in_python_s_class_and_words(self) -> None:
        """A circuit of another top than the cells': main.py's ValueError,
        `<class>: <words>`, with status 1."""
        other = circuit_pb2.Package()
        other.CopyFrom(self.fixture.circuit)
        other.top = "another"
        self.assertEqual(
            self._given(self._argv(circuit=other.SerializeToString())),
            _error(
                f"ValueError: the cells are of {self.fixture.circuit.top}, "
                "the circuit of another"
            ),
        )

    def test_the_first_of_competing_errors_is_main_s(self) -> None:
        """Each file read and refused where main.py read it: the cells
        before the circuit, the descriptor before the configuration, the
        configuration, where main.py read its answers, before the tops are
        compared."""
        other = circuit_pb2.Package()
        other.CopyFrom(self.fixture.circuit)
        other.top = "another"
        decode = "google.protobuf.message.DecodeError: Error parsing message with type"
        for label, line, expected in (
            (
                "cells, circuit",
                lambda: self._argv(cells=b"\x0a", circuit=b"\x0a"),
                f"{decode} 'ledare.Library'",
            ),
            (
                "descriptor, configuration",
                lambda: self._argv(
                    pdk_manifest=self._manifest(name="missing"), config=b"\x0a"
                ),
                f"FileNotFoundError: {own_path('pdks/missing/missing.binpb')} "
                "(descriptor of 'missing') is not in the runfiles; is the PDK "
                "file a dependency?",
            ),
            (
                "configuration, tops",
                lambda: self._argv(config=b"\x0a", circuit=other.SerializeToString()),
                f"{decode} 'ledare.SignoffToolConfig'",
            ),
        ):
            with self.subTest(label):
                self.assertEqual(self._given(line()), _error(expected))

    def test_a_command_line_is_read_strictly(self) -> None:
        """Each line as the sign-off programs' parser reads it
        (`signoff_command`): each option exactly `--option=value`, once,
        and refused otherwise, with status 2: an option abbreviated, spaced
        from its value, given twice, unknown or of another case, an
        argument, a `--`, a short option, an option required or its value
        missing, `report` given neither `--pdk` nor `--descriptor`, a PDK's
        name that isn't UTF-8; the help, `-h` or `--help` alone, with
        status 0. Each line's files are the fixture's, a missing one where
        a value that the parser reads would show."""
        plain = self._plain()
        line = self._argv()
        full = [str(a) for a in line[1:]]
        value = {a.split("=", 1)[0][2:]: a.split("=", 1)[1] for a in full}
        missing = str(self.where / "missing")
        spaced = [
            part for name, given in value.items() for part in (f"--{name}", given)
        ]
        no_pdk = [a for a in full if not a.startswith("--pdk-manifest=")]

        def absent(path: str) -> tuple[int, str]:
            return _error(
                f"FileNotFoundError: {path}: No such file or directory (os error 2)"
            )

        refused = (2, "")
        helped = (0, "")
        cases: dict[str, tuple[list[str | bytes], Given]] = {
            "as given": (["report", *full], plain),
            "in another order": (["report", *full[::-1]], plain),
            "spaced": (["report", *spaced], refused),
            "given twice": (["report", f"--cells={missing}", *full], refused),
            "prefixes": (
                ["report", *(f"--{n[:3]}={v}" for n, v in value.items())],
                refused,
            ),
            "every option's prefix": (["report", "--=x", *full], refused),
            "unknown": (["report", *full, "--bogus"], refused),
            "unknown of a value": (["report", *full, "--x=y z"], refused),
            "unknown short": (["report", "-c", "x", *full], refused),
            "another case": (["report", "--CELLS=x", *full[1:]], refused),
            "an argument": (["report", *full, "extra"], refused),
            "required": (["report", *full[1:]], refused),
            "no value": (["report", *full[1:], "--cells"], refused),
            "neither --pdk-manifest nor --descriptor": (["report", *no_pdk], refused),
            "both --pdk-manifest and --descriptor": (
                ["report", *full, f"--descriptor={missing}"],
                refused,
            ),
            "legacy --pdk": (["report", *no_pdk, "--pdk=gf180mcuD"], refused),
            "an empty value": (["report", "--cells=", *full[1:]], absent("")),
            "a value after an =": (["report", "--cells=a=b", *full[1:]], absent("a=b")),
            "a value of a dash": (["report", "--cells=-5", *full[1:]], absent("-5")),
            "after a --": (["report", *full, "--", "x"], refused),
            "a -- last": (["report", *full, "--"], refused),
            "a -- before the command": (["--", *line], refused),
            "no command": ([], refused),
            "another command": (["rep", *full], refused),
            "unknown before the command": (["--bogus", *line], refused),
            "the help": (["-h"], helped),
            "the long help": (["--help"], helped),
            "the help's prefix": (["--he"], refused),
            "the command's help": (["report", "-h"], helped),
            "the help after values": (["report", *full, "-h"], helped),
            "the help after an unknown": (["--bogus", "report", "-h"], refused),
            "the help of a value": (["report", "--help=x"], refused),
            "the help of a short value": (["report", "-h=x"], refused),
            "the help twice": (["report", "-hh"], refused),
            "the help of a tail": (["report", "-hx"], refused),
        }
        for label, (argv, expected) in cases.items():
            with self.subTest(label):
                self.assertEqual(self._given(argv), expected)

    def test_the_help_is_each_command_s_usage(self) -> None:
        report = (
            "--circuit=<path> (--pdk-manifest=<path> | --descriptor=<path>) "
            "--config=<path> --report=<path> [--bins=<path>]"
        )
        everything = (
            f"usage: signoff report [-h] --cells=<path> {report} "
            "[--fill_removed=<path>] [--fill_mirrored=<path>] "
            "[--declarations=<path>] [--tested=<tested>]\n"
            f"       signoff circuit [-h] {report}\n"
            "       signoff cells [-h] --cells=<path> --circuit=<path>\n"
        )
        for argv, words in (
            (["-h"], everything),
            (["--help"], everything),
            (
                ["cells", "--help"],
                "usage: signoff cells [-h] --cells=<path> --circuit=<path>\n",
            ),
        ):
            with self.subTest(argv):
                done = subprocess.run(
                    [PROGRAM, *argv], capture_output=True, check=False
                )
                self.assertEqual((done.returncode, done.stderr), (0, b""))
                self.assertEqual(done.stdout.decode(), words)

    def test_a_command_line_it_does_not_read_ends_it_with_status_2(self) -> None:
        """Its usage, the command's where it names one, and why, two lines."""
        report = (
            "usage: signoff report [-h] --cells=<path> --circuit=<path> "
            "(--pdk-manifest=<path> | --descriptor=<path>) --config=<path> "
            "--report=<path> [--bins=<path>] [--fill_removed=<path>] "
            "[--fill_mirrored=<path>] [--declarations=<path>] "
            "[--tested=<tested>]\n"
        )
        main = "usage: signoff [-h] {report,circuit,cells} ...\n"
        for argv, words in (
            (
                [],
                f"{main}signoff: error: missing command: expected report, circuit, cells\n",
            ),
            (
                ["measure"],
                f'{main}signoff: error: unknown command "measure": expected report, '
                "circuit, cells\n",
            ),
            (
                ["report", "--cells=x"],
                f"{report}signoff report: error: missing --circuit, "
                "--config, --report\n",
            ),
            (
                ["report", "--nothing=x"],
                f'{report}signoff report: error: unexpected option "--nothing"\n',
            ),
            (
                ["report", "--cells=a", "--circuit=b", "--config=c", "--report=d"],
                f"{report}signoff report: error: missing --pdk-manifest or --descriptor\n",
            ),
            (
                [
                    "report",
                    "--cells=a",
                    "--circuit=b",
                    "--config=c",
                    "--report=d",
                    "--pdk-manifest=p",
                    "--descriptor=e",
                ],
                f"{report}signoff report: error: give one of --pdk-manifest and --descriptor, "
                "not both\n",
            ),
            (
                ["report", "--cells=a", "--cells=b"],
                f"{report}signoff report: error: --cells given twice\n",
            ),
            (
                [
                    "report",
                    "--cells=a",
                    "--circuit=b",
                    "--config=c",
                    "--report=d",
                    "--pdk-manifest=",
                ],
                f"{report}signoff report: error: --pdk-manifest is empty: give --pdk-manifest=<value>\n",
            ),
        ):
            with self.subTest(argv):
                done = subprocess.run(
                    [PROGRAM, *argv], capture_output=True, check=False
                )
                self.assertEqual(done.returncode, 2)
                self.assertEqual(done.stderr.decode(), words)

    def _frozen(self, command: str, files: dict[str, Path]) -> bytes:
        """The program's report of `command` on the files of `files`, the
        PDK's descriptor and models' bins among them, as files."""
        argv: list[str | bytes] = [command]
        argv += [f"--{name}={path}" for name, path in files.items()]
        argv.append(f"--report={self.where / 'report'}")
        found = self._given(argv)
        assert isinstance(found, bytes), found
        return found

    def test_every_fixture_s_report_is_base_s(self) -> None:
        """Every conformance fixture's report on both PDKs, and the
        malformed layout's, of the inputs that testdata/ keeps: the same
        bytes as main.py gave of them (scratch's gen_15g6b_testdata.py,
        which wrote them at 0074b68c0), but where the program has since
        added to what main.py gave. gf180mcuD's matched_cuts and
        speed_critical_fanout reports were rewritten from the program's
        output when the butted taps' findings got their points (`x_um`,
        `y_um`), which alone moved in them; every report but the
        routing over resistors' when the findings got their devices and
        nets (`devices`, `nets`), which alone moved in them; and every
        report that holds a tap distance, matched cuts or routing over
        resistors finding when those got their devices, which alone moved
        in them (21 files, all but gf180mcuD's malformed and routing over
        resistors' reports); and every report that holds a redundant cut's
        finding when those got how many of their single cuts no routing via
        drew (`unnamed`), again when those got their drawing and their net
        there, and again when those and the vias got their cells and the
        findings their edits (`edits`), which alone moved in them (17
        files); and every report that holds a finding of well bias, matched
        cuts, tap contacts, contact coverage, routing over resistors, MOS
        capacitor area or speed-critical fan-out, or a stated single or
        matched cut, when those got their holder provenance parts (`parts` on
        findings and stated single cuts, and holder fields on stated matched
        cuts), which alone moved in them (22 files, all but gf180mcuD's
        routing over resistors' report)."""
        for pdk in PDKS:
            where = TESTDATA / pdk
            cases = sorted(
                p.name.removesuffix(".cells.binpb") for p in where.glob("*.cells.binpb")
            )
            self.assertGreater(len(cases), 10)
            for case in cases:
                with self.subTest(pdk, case=case):
                    config = where / f"{case}.config.binpb"
                    found = self._frozen(
                        "report",
                        {
                            "cells": where / f"{case}.cells.binpb",
                            "circuit": where / f"{case}.circuit.binpb",
                            "descriptor": where / "descriptor.binpb",
                            "bins": where / "bins.binpb",
                            "config": config
                            if config.exists()
                            else where / "config.binpb",
                        },
                    )
                    self.assertEqual(
                        found, (where / f"{case}.report.binpb").read_bytes()
                    )

    def test_every_fixture_s_cells_hold_only_what_cell_proto_names(self) -> None:
        """Each conformance fixture's cells, as cell.proto reads them, hold
        no field that it doesn't name, as a field that it reserves since,
        the layers that a block left open (Geometry's 15), would be read
        past unseen."""
        for pdk in PDKS:
            for path in sorted((TESTDATA / pdk).glob("*.cells.binpb")):
                with self.subTest(pdk, cells=path.name):
                    library = cell_pb2.Library.FromString(path.read_bytes())
                    known = cell_pb2.Library()
                    known.CopyFrom(library)
                    known.DiscardUnknownFields()
                    self.assertEqual(known.ByteSize(), library.ByteSize())

    def test_a_circuit_s_report_alone_is_base_s(self) -> None:
        """Four fixtures' circuits' reports alone on both PDKs, the same
        bytes as main.py's `measure_circuit` gave of them, but their
        findings' devices and nets (`devices`, `nets`) and their findings'
        holder provenance parts (`parts`), which the program has since added
        and from whose output they were rewritten (8 files)."""
        for pdk in PDKS:
            where = TESTDATA / pdk
            cases = sorted(
                p.name.removesuffix(".circuit_report.binpb")
                for p in where.glob("*.circuit_report.binpb")
            )
            self.assertEqual(len(cases), 4)
            for case in cases:
                with self.subTest(pdk, case=case):
                    found = self._frozen(
                        "circuit",
                        {
                            "circuit": where / f"{case}.circuit.binpb",
                            "descriptor": where / "descriptor.binpb",
                            "bins": where / "bins.binpb",
                            "config": where / "config.binpb",
                        },
                    )
                    self.assertEqual(
                        found, (where / f"{case}.circuit_report.binpb").read_bytes()
                    )

    def test_a_circuit_of_its_fields_in_another_order_reports_the_same(self) -> None:
        """A circuit whose top comes first: protobuf decodes the same
        message, of which main.py wrote its report, the fixture's."""
        top = _number(circuit_pb2.Package, "top")
        rest = circuit_pb2.Package()
        rest.CopyFrom(self.fixture.circuit)
        rest.ClearField("top")
        permuted = (
            _field(top, self.fixture.circuit.top.encode()) + rest.SerializeToString()
        )
        self.assertEqual(circuit_pb2.Package.FromString(permuted), self.fixture.circuit)
        self.assertEqual(self._given(self._argv(circuit=permuted)), self._plain())

    def test_a_descriptor_of_a_rule_given_twice_reports_the_same(self) -> None:
        """A descriptor whose layout rule is given twice, the same value:
        protobuf decodes the same message, of which main.py wrote its
        report, the descriptor's own, on a fixture of resistors, whose check
        reads the rules."""
        resistor = hazard_fixtures.FIXTURES["routing_over_resistors"](self.pdk)
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(self.pdk.descriptor)
        rule = _number(pdk_pb2.LayoutRules, "relaxed_line_width_percent")
        self.assertNotEqual(descriptor.layout.relaxed_line_width_percent, 0)
        scalar = _varint(rule << 3) + _varint(
            descriptor.layout.relaxed_line_width_percent
        )
        rules = descriptor.layout.SerializeToString()
        descriptor.ClearField("layout")
        layout = _number(pdk_pb2.Pdk, "layout")
        twice = descriptor.SerializeToString() + _field(layout, scalar + rules + scalar)
        self.assertEqual(pdk_pb2.Pdk.FromString(twice), self.pdk.descriptor)

        def line() -> list[str | bytes]:
            return self._argv(
                cells=resistor.cell.library(self.pdk.name).SerializeToString(),
                circuit=resistor.circuit.SerializeToString(),
            )

        expected = self._given(line())
        self.assertIsInstance(expected, bytes)
        with _runfiles_of({"gf180mcuD": twice}):
            self.assertEqual(self._given(line()), expected)

    def test_a_pdk_is_found_through_its_manifest(self) -> None:
        """A manifest resolves its descriptor and model_bins from runfiles (or
        exec paths), reports missing files clearly, and propagates directory
        read errors."""
        plain = self._plain()
        descriptor = self.pdk.descriptor.SerializeToString()
        with _runfiles_of({"alias": descriptor}) as pdks:
            alias_manifest = self._manifest(
                name="gf180mcuD",
                descriptor=own_path("pdks/alias/alias.binpb"),
                filename="alias_manifest.binpb",
            )
            with self.subTest("alias"):
                self.assertEqual(
                    self._given(self._argv(pdk_manifest=alias_manifest)), plain
                )
            missing_manifest = self._manifest(
                name="gf180mcuD",
                descriptor=own_path("pdks/subdir/missing.binpb"),
                filename="missing_manifest.binpb",
            )
            with self.subTest("subdir/missing"):
                self.assertEqual(
                    self._given(self._argv(pdk_manifest=missing_manifest)),
                    _error(
                        f"FileNotFoundError: {own_path('pdks/subdir/missing.binpb')} "
                        "(descriptor of 'gf180mcuD') is not in the runfiles; is "
                        "the PDK file a dependency?"
                    ),
                )
            bins = pdks / "gf180mcuD" / "gf180mcuD_model_bins.binpb"
            bins.unlink()
            bins.mkdir()
            with self.subTest("bins a directory"):
                self.assertEqual(
                    self._given(self._argv()),
                    _error(f"IsADirectoryError: {bins}: Is a directory (os error 21)"),
                )
            bins.rmdir()
            with self.subTest("no bins"):
                self.assertEqual(
                    self._given(self._argv()),
                    _error(
                        f"FileNotFoundError: {own_path('pdks/gf180mcuD/gf180mcuD_model_bins.binpb')} "
                        "(model_bins of 'gf180mcuD') is not in the runfiles; is "
                        "the PDK file a dependency?"
                    ),
                )

    def test_a_manifest_is_read_by_rules_rust_runfiles(self) -> None:
        """A manifest by RUNFILES_MANIFEST_FILE: directory-prefix lookup works;
        non-UTF-8 manifests report Rust's UTF-8 I/O error whole; missing
        manifests report ENOENT whole; lines without a target are skipped by
        rules_rust's parser so the missing PDK reports FileNotFoundError."""
        plain = self._plain()
        non_utf8 = _error("OSError: runfiles: stream did not contain valid UTF-8")
        with _runfiles_of({}) as pdks:
            mapping = f"{own_path('pdks')} {pdks}\n".encode()
            cut = (mapping + b"a ").ljust(8191, b"a") + "€\n b ÿ".encode()
            later = mapping + "a é\n".encode() * 5000
            for label, manifest, expected in (
                ("valid", mapping, plain),
                ("an invalid start byte", mapping + b"x \xff\n", non_utf8),
                (
                    "an invalid continuation byte",
                    mapping + b"x \xf0\x9f\x98A\n",
                    non_utf8,
                ),
                ("a sequence cut by the end", mapping + b"x \xe2\x82", non_utf8),
                ("a sequence cut by a chunk", cut + b"\xff\n", non_utf8),
                ("a later chunk", later + b"\xff", non_utf8),
                (
                    "malformed line only",
                    b"alone\n",
                    _error(
                        f"FileNotFoundError: {own_path('pdks/gf180mcuD/gf180mcuD.binpb')} "
                        "(descriptor of 'gf180mcuD') is not in the runfiles; is "
                        "the PDK file a dependency?"
                    ),
                ),
            ):
                with self.subTest(label):
                    listed = self.where / "MANIFEST"
                    listed.write_bytes(manifest)
                    with mock.patch.dict(
                        os.environ, {"RUNFILES_MANIFEST_FILE": str(listed)}
                    ):
                        self.assertEqual(self._given(self._argv()), expected)
            with self.subTest("missing manifest"):
                gone = self.where / "NO_SUCH_MANIFEST"
                with mock.patch.dict(os.environ, {"RUNFILES_MANIFEST_FILE": str(gone)}):
                    self.assertEqual(
                        self._given(self._argv()),
                        _error(
                            "FileNotFoundError: runfiles: No such file or directory "
                            "(os error 2)"
                        ),
                    )

    def test_a_runfile_that_the_system_refuses_is_python_s_error(self) -> None:
        """A descriptor under a directory that may not be searched:
        `try_exists()` raised the PermissionError, which isn't missing."""
        with _runfiles_of({}) as pdks:
            locked = pdks / "locked"
            locked.mkdir()
            (locked / "gf180mcuD.binpb").write_bytes(
                self.pdk.descriptor.SerializeToString()
            )
            locked_manifest = self._manifest(
                name="gf180mcuD",
                descriptor=own_path("pdks/locked/gf180mcuD.binpb"),
                filename="locked_manifest.binpb",
            )
            locked.chmod(0)
            try:
                if os.access(locked / "gf180mcuD.binpb", os.F_OK):
                    self.skipTest("this user may search every directory")
                found = self._given(self._argv(pdk_manifest=locked_manifest))
            finally:
                locked.chmod(0o700)
        self.assertEqual(
            found,
            _error(
                f"PermissionError: {locked / 'gf180mcuD.binpb'}: "
                "Permission denied (os error 13)"
            ),
        )

    def test_a_file_s_path_is_opened_as_given(self) -> None:
        """A path is opened as given by OsStr and its system error is reported
        as `<path>: <io::Error>` under Python's matching `OSError` subclass,
        with lossy U+FFFD for non-UTF-8 bytes."""
        plain = self._plain()
        (self.where / "a file").write_bytes(b"")
        through = self.where / "a file" / "report"
        undecodable = os.fsencode(self.where) + b"/report\xff"
        missing = os.fsencode(self.where) + b"/missing\xff/report"
        for label, line, report, expected in (
            (
                "through a file",
                lambda: self._argv(paths={"report": str(through)}),
                through,
                _error(f"NotADirectoryError: {through}: Not a directory (os error 20)"),
            ),
            (
                "empty",
                lambda: self._argv(paths={"cells": ""}),
                self.where / "report",
                _error("FileNotFoundError: : No such file or directory (os error 2)"),
            ),
            (
                "undecodable",
                lambda: self._argv(paths={"report": b"--report=" + undecodable}),
                Path(os.fsdecode(undecodable)),
                plain,
            ),
            (
                "missing",
                lambda: self._argv(paths={"report": b"--report=" + missing}),
                Path(os.fsdecode(missing)),
                _error(
                    f"FileNotFoundError: {self.where}/missing\ufffd/report: "
                    "No such file or directory (os error 2)"
                ),
            ),
        ):
            with self.subTest(label):
                if label == "undecodable" and not _takes_undecodable_names(
                    os.fsencode(self.where)
                ):
                    self.skipTest(
                        "the file system refuses a name that isn't UTF-8, as "
                        "APFS does, where Linux's take any bytes, and takes an "
                        "ASCII one"
                    )
                self.assertEqual(self._given(line(), report), expected)

    def test_ambiguous_butted_rows_record_error_and_skip_when_unchecked(self) -> None:
        """Ambiguous overlapping recorded rows in one scope: on gf180mcuD
        (where butted_taps runs), the ambiguity is recorded as a SignoffError
        on butted_taps while unrelated checks still complete; on sky130A
        (where butted_taps is unchecked), rows are not measured and the report
        succeeds with no butted_taps error."""
        for pdk_name in PDKS:
            with self.subTest(pdk_name):
                pdk = pdk_testing.load(pdk_name)
                fixture = hazard_fixtures.FIXTURES["tap_distance"](pdk)
                library = fixture.cell.library(pdk_name)
                top = next(c for c in library.cells if c.name == library.top)
                box = top.geometry
                xs = [coord for s in box.shapes for coord in (s.rect.x0, s.rect.x1)]
                ys = [coord for s in box.shapes for coord in (s.rect.y0, s.rect.y1)]
                x0, x1 = min(xs), max(xs)
                y0, y1 = min(ys), max(ys)
                del box.transistor_rows[:]
                for pad in (0, 100):
                    box.transistor_rows.append(
                        cell_pb2.TransistorRow(
                            active=cell_pb2.Rect(
                                x0=x0 - pad,
                                y0=y0 - pad,
                                x1=x1 + pad,
                                y1=y1 + pad,
                            )
                        )
                    )
                found = self._given(
                    self._argv(
                        cells=library.SerializeToString(),
                        circuit=fixture.circuit.SerializeToString(),
                        config=CONFIGS[pdk_name].read_bytes(),
                        pdk_manifest=pdk_testing.manifest_path(pdk_name),
                    )
                )
                self.assertIsInstance(
                    found,
                    bytes,
                    f"{pdk_name} aborted instead of writing report: {found!r}",
                )
                assert isinstance(found, bytes)
                report = report_pb2.SignoffReport.FromString(found)
                errors = {e.hazard: e.reason for e in report.errors}
                unchecked = {u.hazard for u in report.unchecked}
                self.assertIn("tap_distance", report.checked)
                self.assertIn("tap_contacts", report.checked)
                if pdk_name == "gf180mcuD":
                    self.assertIn("butted_taps", errors)
                    self.assertIn(
                        "matches 2 recorded transistor rows",
                        errors["butted_taps"],
                    )
                    self.assertNotIn("butted_taps", report.checked)
                else:
                    self.assertNotIn("butted_taps", errors)
                    self.assertNotIn("butted_taps", report.checked)
                    self.assertIn("butted_taps", unchecked)

    def test_a_passive_record_is_held_whatever_the_groups(self) -> None:
        """On each PDK, by its own sign-off tool's configuration: a block
        that no group holds, whose MIM plates are drawn right but recorded as
        each other's, fails the matched cuts with the passives' error, beside
        a matched pair (the matched cuts' fixture) and alone, though neither
        PDK's routing over resistors reads a plate; the same block recorded
        right passes them."""
        problems = (
            "caps: top plate at (0, 0)-(5, 10) um (from a to b) is recorded as "
            "C2's, which is from c to d",
            "caps: top plate at (20, 0)-(25, 10) um (from c to d) is recorded as "
            "C1's, which is from a to b",
            "caps: C1 has 1 unit in the schematic but 0 in the cell",
            "caps: C2 has 1 unit in the schematic but 0 in the cell",
        )
        refused = (
            "parent: its passives aren't the schematic's resistors and capacitors:\n  "
            + "\n  ".join(problems)
        )
        for pdk_name in PDKS:
            pair = hazard_fixtures.FIXTURES["matched_cuts"](pdk_testing.load(pdk_name))
            for records in (("C1", "C2"), ("C2", "C1")):
                for sibling in (None, pair):
                    with self.subTest(
                        pdk=pdk_name, records=records, sibling=sibling is not None
                    ):
                        cells, circuit = _mim_parent(pdk_name, records, sibling)
                        found = self._given(
                            self._argv(
                                cells=cells,
                                circuit=circuit,
                                config=CONFIGS[pdk_name].read_bytes(),
                                pdk_manifest=pdk_testing.manifest_path(pdk_name),
                            )
                        )
                        assert isinstance(found, bytes), found
                        report = report_pb2.SignoffReport.FromString(found)
                        errors = {e.hazard: e.reason for e in report.errors}
                        if records == ("C1", "C2"):
                            self.assertEqual(errors, {})
                            self.assertIn("matched_cuts", report.checked)
                        else:
                            self.assertEqual(errors, {"matched_cuts": refused})
                            self.assertNotIn("matched_cuts", report.checked)


if __name__ == "__main__":
    unittest.main()
