# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Subprocess exit-code tests for `//ledare/sim/compile:compare_responses`."""

from __future__ import annotations

import hashlib
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.sim import session_pb2
from ledare.sim.compile import compile_pb2
from ledare.spec import preparation_pb2
from ledare.spec.measurements import protocol_pb2


def _binary() -> Path:
    rf = runfiles.Create()
    assert rf is not None
    found = rf.Rlocation("_main/ledare/sim/compile/compare_responses")
    assert found, "compare_responses runfile not found"
    return Path(found)


def _make_pair_files(
    tmp: Path, *, rust_deck_suffix: str = ""
) -> tuple[Path, Path, Path]:
    raw_plans = protocol_pb2.Responses(
        responses=[
            protocol_pb2.Response(
                id="c0",
                planned=protocol_pb2.Planned(
                    plans=[
                        compile_pb2.Simulation(
                            analyses=[compile_pb2.Analysis(op=compile_pb2.Op())]
                        )
                    ]
                ),
            )
        ]
    )

    def _compiled(deck_text: str) -> protocol_pb2.Responses:
        req = session_pb2.SessionRequest(
            deck=deck_text,
            spiceinit=["set ngbehavior=hs"],
            outputs=[session_pb2.Output(name="0_0.raw", plot_prefix="operating point")],
        )
        digest = hashlib.sha256(req.SerializeToString(deterministic=True)).hexdigest()
        return protocol_pb2.Responses(
            responses=[
                protocol_pb2.Response(
                    id="c0",
                    planned=protocol_pb2.Planned(
                        simulations=[
                            protocol_pb2.PlannedSimulation(
                                request=req,
                                session=preparation_pb2.PreparedSession(
                                    digest=digest,
                                    commands=["op"],
                                    plot_prefixes=["operating point"],
                                    read_back="show",
                                ),
                            )
                        ]
                    ),
                )
            ]
        )

    plans_path = tmp / "plans.binpb"
    py_path = tmp / "py.binpb"
    rs_path = tmp / "rs.binpb"
    plans_path.write_bytes(raw_plans.SerializeToString(deterministic=True))
    py_path.write_bytes(
        _compiled("* ok\n.control\nop\n.endc\n.end\n").SerializeToString(
            deterministic=True
        )
    )
    rs_path.write_bytes(
        _compiled(
            f"* ok\n.control\nop\n.endc\n.end\n{rust_deck_suffix}"
        ).SerializeToString(deterministic=True)
    )
    return plans_path, py_path, rs_path


class CompareResponsesCliTest(unittest.TestCase):
    def test_pair_matching_exits_zero(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            plans, py_out, rs_out = _make_pair_files(Path(td))
            res = subprocess.run(
                [
                    str(_binary()),
                    "pair",
                    f"--plans={plans}",
                    f"--python={py_out}",
                    f"--rust={rs_out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            self.assertIn("PAIR_SUMMARY:", res.stdout)
            self.assertIn("byte_identical=1", res.stdout)

    def test_pair_injected_difference_exits_one(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            plans, py_out, rs_out = _make_pair_files(Path(td), rust_deck_suffix=" ")
            res = subprocess.run(
                [
                    str(_binary()),
                    "pair",
                    f"--plans={plans}",
                    f"--python={py_out}",
                    f"--rust={rs_out}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(res.returncode, 1)
            self.assertIn("non-MC-mismatch SessionRequest bytes differ", res.stderr)

    def test_corrupt_framing_exits_one(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            plans, py_out, _ = _make_pair_files(root)
            corrupt = root / "corrupt.binpb"
            corrupt.write_bytes(b"\x0a\x10\x01\x02")
            res = subprocess.run(
                [
                    str(_binary()),
                    "pair",
                    f"--plans={plans}",
                    f"--python={py_out}",
                    f"--rust={corrupt}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(res.returncode, 1)
            self.assertIn("truncated", res.stderr)

    def test_huge_declared_length_exits_one_without_panicking(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            plans, py_out, _ = _make_pair_files(root)
            huge = root / "huge.binpb"
            # Field 1 (0x0a) with length u64::MAX (9x 0xff + 0x01) and 0 payload bytes.
            huge.write_bytes(b"\x0a" + b"\xff" * 9 + b"\x01")
            res = subprocess.run(
                [
                    str(_binary()),
                    "pair",
                    f"--plans={plans}",
                    f"--python={py_out}",
                    f"--rust={huge}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(res.returncode, 1, res.stderr)
            self.assertIn("truncated", res.stderr)
            self.assertNotIn("panicked", res.stderr)

    def test_extended_length_varint_and_duplicate_id_exit_one(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            plans, py_out, _ = _make_pair_files(root)
            raw_py = py_out.read_bytes()
            # Parse tag (0x0a) + canonical varint length from raw_py.
            assert raw_py[0] == 0x0A
            idx = 1
            length = 0
            shift = 0
            while True:
                b = raw_py[idx]
                idx += 1
                length |= (b & 0x7F) << shift
                if (b & 0x80) == 0:
                    break
                shift += 7
            payload = raw_py[idx:]
            assert len(payload) == length

            # 1. Extended (non-minimal) outer length varint exits 1.
            ext_varint = bytearray(raw_py[1:idx])
            ext_varint[-1] |= 0x80
            ext_varint.append(0x00)
            ext_file = root / "ext.binpb"
            ext_file.write_bytes(b"\x0a" + bytes(ext_varint) + payload)
            res = subprocess.run(
                [
                    str(_binary()),
                    "pair",
                    f"--plans={plans}",
                    f"--python={py_out}",
                    f"--rust={ext_file}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(res.returncode, 1)
            self.assertIn("non-minimal varint", res.stderr)

            # 2. Duplicate `id` field inside the Response record exits 1.
            dup_payload = b"\x0a\x02c0" + payload
            dup_len = bytearray()
            n = len(dup_payload)
            while True:
                b = n & 0x7F
                n >>= 7
                if n:
                    b |= 0x80
                dup_len.append(b)
                if not n:
                    break
            dup_file = root / "dup_id.binpb"
            dup_file.write_bytes(b"\x0a" + bytes(dup_len) + dup_payload)
            res = subprocess.run(
                [
                    str(_binary()),
                    "pair",
                    f"--plans={plans}",
                    f"--python={py_out}",
                    f"--rust={dup_file}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(res.returncode, 1)
            self.assertIn("non-canonical", res.stderr)

    def test_missing_file_exits_one(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            plans, py_out, _ = _make_pair_files(root)
            res = subprocess.run(
                [
                    str(_binary()),
                    "pair",
                    f"--plans={plans}",
                    f"--python={py_out}",
                    f"--rust={root / 'does_not_exist.binpb'}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(res.returncode, 1)
            self.assertIn("open rust", res.stderr)

    def test_pool_print_rust_digests_on_empty_pool(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            manifest = root / "manifest.binpb"
            manifest.write_bytes(
                preparation_pb2.Preparation(identity="empty_pool_id").SerializeToString(
                    deterministic=True
                )
            )
            dummy = root / "dummy"
            dummy.write_text("#!/bin/sh\nexit 0\n")
            dummy.chmod(0o755)
            cd = root / "cd.binpb"
            cd.write_bytes(b"")
            res = subprocess.run(
                [
                    str(_binary()),
                    "pool",
                    "--print-rust-digests",
                    f"--compile-python={dummy}",
                    f"--compile-rust={dummy}",
                    f"--cell-devices={cd}",
                    f"--manifest={manifest}",
                    "--stages=1",
                    "--empty-pool",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            self.assertIn("E2E_SUMMARY:", res.stdout)
            self.assertNotIn("RUST_DIGEST:", res.stdout)

    def test_bad_cli_exits_one(self) -> None:
        for argv in (
            [],
            ["bogus"],
            ["pair", "--plans=only"],
            ["pool", "--stages=1"],
        ):
            res = subprocess.run(
                [str(_binary()), *argv],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(res.returncode, 1, f"argv={argv!r}")
            self.assertIn("compare_responses:", res.stderr)


if __name__ == "__main__":
    unittest.main()
