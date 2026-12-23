# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of LVS as a sweep and the tests run it (lvs_check.py), its program
run as a process in the wrapper's own runfiles, by fake tools: a tool's
failure raised as eda.py's ToolError, which this test doesn't import, so
that only the wrapper's dependency gives it; a warning of Magic's, which
fails LVS; the caller's PDK's descriptor read, not the stock one; Magic's rc
file and netgen's setup file read from `LvsConfig`, the PDK's LVS tool's where
none is given; a non-UTF-8 path refused before Magic runs; the paths resolved as Python resolved them; and, as the action
runs the program, its temporary directory the owner's alone and its tools'
logs printed as Python read them."""

from __future__ import annotations

import dataclasses
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from ledare.layout import magic_testing
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.signoff import programs
from ledare.signoff.lvs import lvs_report_pb2
from ledare.toolbox.lvs import config_pb2, lvs_check

_CAP = "sky130_fd_pr__cap_mim_m3_1"


def _netlist(width: int) -> bytes:
    return f".subckt top a b\nX1 a b {_CAP} w={width} l=2\n.ends\n".encode()


class LvsCheckTest(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        self.pdk = pdk_testing.load("sky130A")
        self.config = programs.located(os.environ["SKY130A_LVS_CONFIG"])
        self.gds = self.root / "cell.gds"
        self.gds.write_bytes(b"gds bits")
        self.spice = self.root / "reference.spice"
        self.spice.write_bytes(_netlist(1))
        self.netgen = self._netgen(b"Final result: Circuits match uniquely.\n", 0)

    def _tool(self, name: str, body: str) -> Path:
        tool = self.root / name
        tool.write_text(f"#!/bin/sh\n{body}\n")
        tool.chmod(0o755)
        return tool

    def _magic(self, extracted: bytes, status: int = 0, feedback: str = "") -> Path:
        """A Magic that prints the cell that it loaded, writes `extracted`
        as its netlist and `feedback`, of a box a line, as its feedback at
        5 nm a unit, notes its directory's mode, and exits with `status`."""
        source = self.root / "extracted_source.spice"
        source.write_bytes(extracted)
        saved = self.root / "feedback_source"
        saved.write_text(feedback)
        stat = "stat -f %Lp" if sys.platform == "darwin" else "stat -c %a"
        return self._tool(
            "magic",
            'echo "LEDARE CELL top"\n'
            f'{stat} . > "{self.root / "mode"}"\n'
            f'printf "%s\\n" "$@" > "{self.root / "magic_args"}"\n'
            f"cat {source} > extracted.spice\n"
            f"cat {saved} > feedback.txt\n"
            f'echo "LEDARE FEEDBACK {feedback.count("box ")} 0.005"\n'
            f"exit {status}",
        )

    def _netgen(self, report: bytes, status: int) -> Path:
        """A netgen that writes `report` as its report, its last argument,
        and exits with `status`."""
        source = self.root / "report_source"
        source.write_bytes(report)
        return self._tool(
            "netgen",
            f'printf "%s\\n" "$@" > "{self.root / "netgen_args"}"\n'
            f'for last in "$@"; do :; done\ncat {source} > "$last"\nexit {status}',
        )

    def test_a_tools_failure_is_eda_pys_tool_error(self) -> None:
        work = self.root / "work"
        with self.assertRaises(Exception) as raised:
            lvs_check.extract(
                self._magic(b"", status=19),
                self.pdk,
                self.gds,
                work,
                config=self.config,
            )
        error = raised.exception
        self.assertEqual(
            (type(error).__module__, type(error).__name__),
            ("ledare.layout.eda", "ToolError"),
        )
        self.assertEqual(str(error), f"magic failed; see {work / 'magic.log'}")

    def test_the_callers_descriptor_is_read(self) -> None:
        magic = self._magic(_netlist(2))
        stock = lvs_check.lvs_report(
            magic,
            self.netgen,
            self.pdk,
            self.gds,
            self.spice,
            self.root / "stock",
            config=self.config,
        )
        self.assertFalse(stock.properties_match)
        self.assertEqual(len(stock.unlike_sizes), 1)
        # Of no capacitor class, no capacitor's size to compare.
        descriptor = type(self.pdk.descriptor)()
        descriptor.CopyFrom(self.pdk.descriptor)
        descriptor.ClearField("capacitor_classes")
        altered = lvs_check.lvs_report(
            magic,
            self.netgen,
            dataclasses.replace(self.pdk, descriptor=descriptor),
            self.gds,
            self.spice,
            self.root / "altered",
            config=self.config,
        )
        self.assertTrue(altered.properties_match)
        self.assertEqual(list(altered.unlike_sizes), [])

    def test_a_layout_that_magic_warns_of_doesnt_match(self) -> None:
        """A warning of Magic's fails LVS, whatever netgen says of the
        netlist, and is in the report with its place, in nm."""
        report = lvs_check.lvs_report(
            self._magic(
                _netlist(1),
                feedback="box -20 0 30 400\n"
                'feedback add "device missing 1 terminal;\n'
                ' connecting remainder to node b" pale\n',
            ),
            self.netgen,
            self.pdk,
            self.gds,
            self.spice,
            self.root / "warned",
            config=self.config,
        )
        self.assertEqual(report.result, "Circuits match uniquely.")
        self.assertTrue(report.properties_match)
        self.assertFalse(report.netlists_match)
        self.assertEqual(
            list(report.warnings),
            [
                lvs_report_pb2.ExtractionWarning(
                    text="device missing 1 terminal; connecting remainder to node b",
                    x0_nm=-100,
                    x1_nm=150,
                    y1_nm=2000,
                )
            ],
        )

    def test_config_names_the_tools_files(self) -> None:
        """Magic's rc file and netgen's setup come from the given
        `LvsConfig`."""
        pdk = self.pdk
        config = config_pb2.LvsConfig(
            magicrc="custom/tool.magicrc",
            netgen_setup="custom/tool_setup.tcl",
        )
        report = lvs_check.lvs_report(
            self._magic(_netlist(1)),
            self.netgen,
            pdk,
            self.gds,
            self.spice,
            self.root / "custom_config",
            config=config,
        )
        self.assertTrue(report.netlists_match)
        self.assertTrue(report.properties_match)
        pdk_root = pdk_lib.root(pdk)
        magic_args = (self.root / "magic_args").read_text().splitlines()
        self.assertIn(str(pdk_root / "custom/tool.magicrc"), magic_args)
        netgen_args = (self.root / "netgen_args").read_text().splitlines()
        self.assertIn(str(pdk_root / "custom/tool_setup.tcl"), netgen_args)

    def test_default_config_is_the_pdk_lvs_tools(self) -> None:
        """When `config` is omitted, `lvs_check` uses the PDK's LVS tool's
        configuration (`PdkInfo.lvs.config`, `magic_testing.lvs_config`)."""
        report = lvs_check.lvs_report(
            self._magic(_netlist(1)),
            self.netgen,
            self.pdk,
            self.gds,
            self.spice,
            self.root / "default_config",
        )
        self.assertTrue(report.netlists_match)
        self.assertTrue(report.properties_match)
        pdk_root = pdk_lib.root(self.pdk)
        expected = magic_testing.lvs_config(self.pdk)
        magic_args = (self.root / "magic_args").read_text().splitlines()
        self.assertIn(str(pdk_root / expected.magicrc), magic_args)
        netgen_args = (self.root / "netgen_args").read_text().splitlines()
        self.assertIn(str(pdk_root / expected.netgen_setup), netgen_args)

    def test_empty_or_escaping_config_is_refused(self) -> None:
        magic = self._magic(_netlist(1))
        empty_file = self.root / "empty_setup.binpb"
        empty_file.write_bytes(
            config_pb2.LvsConfig(magicrc="a.magicrc").SerializeToString()
        )
        with self.assertRaises(ValueError) as empty_setup:
            lvs_check.lvs_report(
                magic,
                self.netgen,
                self.pdk,
                self.gds,
                self.spice,
                self.root / "empty_setup",
                config=empty_file,
            )
        self.assertEqual(
            str(empty_setup.exception),
            f"{empty_file}: LvsConfig.netgen_setup is empty",
        )
        self.assertFalse((self.root / "mode").exists(), "Magic didn't run")

        for name, bad_magicrc, bad_setup, expected_field, bad_value in [
            (
                "abs_magicrc",
                "/etc/sky130A.magicrc",
                "libs.tech/netgen/sky130A_setup.tcl",
                "magicrc",
                "/etc/sky130A.magicrc",
            ),
            (
                "parent_magicrc",
                "../outside.magicrc",
                "libs.tech/netgen/sky130A_setup.tcl",
                "magicrc",
                "../outside.magicrc",
            ),
            (
                "nested_parent_magicrc",
                "libs.tech/magic/../../outside/sky130A.magicrc",
                "libs.tech/netgen/sky130A_setup.tcl",
                "magicrc",
                "libs.tech/magic/../../outside/sky130A.magicrc",
            ),
            (
                "abs_setup",
                "libs.tech/magic/sky130A.magicrc",
                "/etc/sky130A_setup.tcl",
                "netgen_setup",
                "/etc/sky130A_setup.tcl",
            ),
            (
                "nested_parent_setup",
                "libs.tech/magic/sky130A.magicrc",
                "libs.tech/netgen/../../outside/setup.tcl",
                "netgen_setup",
                "libs.tech/netgen/../../outside/setup.tcl",
            ),
        ]:
            with self.subTest(case=name):
                bad_file = self.root / f"{name}.binpb"
                bad_file.write_bytes(
                    config_pb2.LvsConfig(
                        magicrc=bad_magicrc,
                        netgen_setup=bad_setup,
                    ).SerializeToString()
                )
                with self.assertRaises(ValueError) as raised:
                    lvs_check.lvs_report(
                        magic,
                        self.netgen,
                        self.pdk,
                        self.gds,
                        self.spice,
                        self.root / name,
                        config=bad_file,
                    )
                self.assertEqual(
                    str(raised.exception),
                    f"{bad_file}: LvsConfig.{expected_field} must be relative to "
                    f"PDK_ROOT, not '{bad_value}'",
                )
                self.assertFalse((self.root / "mode").exists(), "Magic didn't run")

        # Subprocess CLI invocation also refuses absolute / `..` paths with
        # `ValueError: <config>: ...` and exit code 1.
        abs_file = self.root / "cli_abs.binpb"
        abs_file.write_bytes(
            config_pb2.LvsConfig(
                magicrc="/abs/sky130A.magicrc",
                netgen_setup="libs.tech/netgen/sky130A_setup.tcl",
            ).SerializeToString()
        )
        done = subprocess.run(
            [
                programs.located(lvs_check.PROGRAM),
                "report",
                f"--gds={self.gds}",
                f"--spice={self.spice}",
                f"--pdk-manifest={pdk_testing.manifest_path('sky130A')}",
                f"--config={abs_file}",
                f"--magic={magic}",
                f"--netgen={self.netgen}",
                f"--report={self.root / 'cli_report.binpb'}",
                f"--netgen_report={self.root / 'cli_netgen.report'}",
            ],
            capture_output=True,
            check=False,
        )
        self.assertEqual((done.returncode, done.stdout), (1, b""))
        self.assertEqual(
            done.stderr.decode(),
            f"ValueError: {abs_file}: LvsConfig.magicrc must be relative to "
            "PDK_ROOT, not '/abs/sky130A.magicrc'\n",
        )
        self.assertFalse((self.root / "mode").exists(), "Magic didn't run")

    @unittest.skipIf(sys.platform == "darwin", "macOS rejects non-UTF-8 filenames")
    def test_a_path_whose_bytes_arent_utf8_is_refused(self) -> None:
        # The GDS of that name holds bits that no tool reads, and a valid
        # one stands where the name's replacement character would lead.
        bad = self.root / os.fsdecode(b"bad-\xff.gds")
        bad.write_bytes(b"gds bits")
        (self.root / "bad-\ufffd.gds").write_bytes(b"other bits")
        magic = self._magic(_netlist(1))
        with self.assertRaises(ValueError) as raised:
            lvs_check.lvs_report(
                magic,
                self.netgen,
                self.pdk,
                bad,
                self.spice,
                self.root / "work",
                config=self.config,
            )
        self.assertEqual(
            str(raised.exception),
            f"path \"{self.root}/bad-\ufffd.gds\" isn't UTF-8 and can't be written "
            "into Magic's Tcl script",
        )
        self.assertFalse((self.root / "mode").exists(), "Magic didn't run")

    @unittest.skipIf(sys.platform == "darwin", "macOS rejects non-UTF-8 filenames")
    def test_a_link_whose_bytes_arent_utf8_is_refused_on_its_own_path(self) -> None:
        # Though it leads to a GDS of a UTF-8 path, the script is refused on
        # the path as given, before Magic runs.
        valid = self.root / "valid.gds"
        valid.write_bytes(b"gds bits")
        bad = self.root / os.fsdecode(b"bad-\xff.gds")
        bad.symlink_to(valid)
        with self.assertRaises(ValueError) as raised:
            lvs_check.lvs_report(
                self._magic(_netlist(1)),
                self.netgen,
                self.pdk,
                bad,
                self.spice,
                self.root / "work",
                config=self.config,
            )
        self.assertEqual(
            str(raised.exception),
            f"path \"{self.root}/bad-\ufffd.gds\" isn't UTF-8 and can't be written "
            "into Magic's Tcl script",
        )
        self.assertFalse((self.root / "mode").exists(), "Magic didn't run")

    def test_the_paths_are_resolved_as_pythons_resolve_resolves_them(self) -> None:
        dangling = self.root / "dangling.gds"
        dangling.symlink_to(self.root / "missing.gds")
        magic = self._magic(_netlist(1))
        with self.assertRaises(FileNotFoundError) as missing:
            lvs_check.lvs_report(
                magic,
                self.netgen,
                self.pdk,
                dangling,
                self.spice,
                self.root / "a",
                config=self.config,
            )
        self.assertEqual(
            str(missing.exception),
            f"{self.root / 'missing.gds'}: No such file or directory (os error 2)",
        )
        looped = self.root / "self.gds"
        looped.symlink_to(looped)
        with self.assertRaises(RuntimeError) as looping:
            lvs_check.lvs_report(
                magic,
                self.netgen,
                self.pdk,
                looped,
                self.spice,
                self.root / "b",
                config=self.config,
            )
        self.assertEqual(
            str(looping.exception),
            f'Symlink loop from "{self.root.resolve() / "self.gds"}"',
        )

    def _action(self, netgen: Path) -> subprocess.CompletedProcess[bytes]:
        """The program run as the action runs it, in a temporary directory
        of its own, with this test's umask, under which a directory made
        plainly isn't the owner's alone."""
        return subprocess.run(
            [
                programs.located(lvs_check.PROGRAM),
                "report",
                f"--gds={self.gds}",
                f"--spice={self.spice}",
                f"--pdk-manifest={pdk_testing.manifest_path('sky130A')}",
                f"--config={self.config}",
                f"--magic={self._magic(_netlist(1))}",
                f"--netgen={netgen}",
                f"--report={self.root / 'report.binpb'}",
                f"--netgen_report={self.root / 'netgen.report'}",
            ],
            capture_output=True,
            check=False,
            umask=0o022,
        )

    def test_an_empty_pdk_manifest_is_refused_as_the_command_line_is_read(self) -> None:
        """`--pdk-manifest=` names no manifest: refused in the parser's two lines,
        exit 2, rather than found to name no file later."""
        done = subprocess.run(
            [
                programs.located(lvs_check.PROGRAM),
                "extract",
                "--gds=g",
                "--config=c",
                "--magic=m",
                "--workdir=w",
                "--pdk-manifest=",
            ],
            capture_output=True,
            check=False,
        )
        self.assertEqual((done.returncode, done.stdout), (2, b""))
        self.assertEqual(
            done.stderr.decode(),
            "usage: lvs_program extract --gds=GDS (--pdk-manifest=PDK_MANIFEST | "
            "--descriptor=DESCRIPTOR) [--pdk-root=PDK_ROOT] --config=CONFIG "
            "--magic=MAGIC --workdir=WORKDIR\n"
            "lvs_program extract: error: --pdk-manifest is empty: give "
            "--pdk-manifest=<value>\n",
        )

    def test_the_actions_directory_is_the_owners_alone(self) -> None:
        done = self._action(self.netgen)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual((self.root / "mode").read_text(), "700\n")

    def test_the_actions_logs_are_read_as_python_read_them(self) -> None:
        # A report's line ends made "\n" where it is printed.
        done = self._action(self._netgen(b"one\r\ntwo\r\n", 21))
        self.assertEqual(done.returncode, 1)
        printed = done.stderr.decode()
        self.assertIn("one\ntwo\n", printed)
        self.assertNotIn("\r", printed)
        self.assertRegex(
            printed,
            r"\nledare.layout.eda.ToolError: netgen failed; see .*netgen.log\n$",
        )
        # A report that isn't UTF-8, its UnicodeDecodeError.
        done = self._action(self._netgen(b"invalid \xff", 21))
        self.assertEqual(done.returncode, 1)
        self.assertEqual(
            done.stderr.decode().splitlines()[-1],
            "UnicodeDecodeError: 'utf-8' codec can't decode byte 0xff in position 8: "
            "invalid start byte",
        )


if __name__ == "__main__":
    unittest.main()
