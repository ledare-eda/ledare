# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests for `pdk_parameters.py` and `pdk_parameters_files`."""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare.pdk import pdk as pdk_lib
from ledare.tests import pdk_parameters, pdk_parameters_pb2

PDK_TEST_CASES: list[tuple[str, str]] = []


def _rlocation(path: str) -> Path:
    r = runfiles.Create()
    assert r is not None
    resolved = r.Rlocation(path)
    assert resolved is not None, f"missing runfile {path}"
    return Path(resolved)


class PdkParametersTest(unittest.TestCase):
    def _cases(self) -> list[tuple[pdk_lib.Pdk, Path]]:
        return [
            (pdk_parameters.load_pdk(_rlocation(desc)), _rlocation(merged))
            for desc, merged in PDK_TEST_CASES
        ]

    def test_resolves_all_supported_specs(self) -> None:
        cases = self._cases()
        self.assertGreaterEqual(len(cases), 2)
        saw_fixed_width = False
        saw_unfixed_width = False
        for pdk, _ in cases:
            core = pdk.device_class("core")
            self.assertEqual(pdk_parameters.resolve_nm(pdk, "grid"), pdk.grid_nm)
            self.assertEqual(
                pdk_parameters.resolve_nm(pdk, "device.core.min_length"),
                core.min_length_nm,
            )
            self.assertEqual(
                pdk_parameters.resolve_nm(pdk, "device.core.min_width"),
                core.min_width_nm,
            )
            self.assertEqual(
                pdk_parameters.resolve_nm(pdk, "device.core.nmos.min_length"),
                core.descriptor.nmos.min_length_nm,
            )
            self.assertEqual(
                pdk_parameters.resolve_nm(pdk, "device.core.nmos.min_width"),
                core.descriptor.nmos.min_finger_width_nm,
            )
            self.assertEqual(
                pdk_parameters.resolve_nm(pdk, "device.core.pmos.min_length"),
                core.descriptor.pmos.min_length_nm,
            )
            self.assertEqual(
                pdk_parameters.resolve_nm(pdk, "device.core.pmos.min_width"),
                core.descriptor.pmos.min_finger_width_nm,
            )
            res = pdk.resistor_class("poly_high").descriptor
            self.assertEqual(
                pdk_parameters.resolve_nm(pdk, "resistor.poly_high.min_length"),
                res.min_length_nm,
            )
            self.assertEqual(
                pdk_parameters.resolve_nm(pdk, "resistor.poly_high.min_width"),
                res.min_width_nm,
            )
            if res.fixed_width_nm:
                saw_fixed_width = True
                self.assertEqual(
                    pdk_parameters.resolve_nm(pdk, "resistor.poly_high.fixed_width"),
                    res.fixed_width_nm,
                )
            else:
                saw_unfixed_width = True
                with self.assertRaises(ValueError):
                    pdk_parameters.resolve_nm(pdk, "resistor.poly_high.fixed_width")
            cap = pdk.capacitor_class("mim").descriptor
            self.assertEqual(
                pdk_parameters.resolve_nm(pdk, "capacitor.mim.min_length"),
                cap.min_length_nm,
            )
            self.assertEqual(
                pdk_parameters.resolve_nm(pdk, "capacitor.mim.min_width"),
                cap.min_width_nm,
            )
            diode = pdk.diode_class("ndiode").descriptor
            self.assertEqual(
                pdk_parameters.resolve_nm(pdk, "diode.ndiode.min_length"),
                diode.min_length_nm,
            )
            self.assertEqual(
                pdk_parameters.resolve_nm(pdk, "diode.ndiode.min_width"),
                diode.min_width_nm,
            )
        self.assertTrue(saw_fixed_width or saw_unfixed_width)

    def test_macro_generates_and_merges_base_files(self) -> None:
        for pdk, merged_path in self._cases():
            core = pdk.device_class("core")
            text = merged_path.read_text(encoding="utf-8")
            self.assertIn(f"l {{ nm: {core.min_length_nm} }}", text)
            self.assertIn(f"w {{ nm: {core.min_width_nm} }}", text)

    def test_main_without_base_parses_as_min_length_parameters(self) -> None:
        descriptor_path = _rlocation(PDK_TEST_CASES[0][0])
        pdk = pdk_parameters.load_pdk(descriptor_path)
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "out.txtpb"
            status = pdk_parameters.main(
                [
                    f"--pdk-descriptor={descriptor_path}",
                    "--field=l=device.core.min_length",
                    f"--out={out}",
                ]
            )
            self.assertEqual(status, 0)
            parsed = text_format.Parse(
                out.read_text(encoding="utf-8"),
                pdk_parameters_pb2.MinLengthParameters(),
            )
            self.assertEqual(parsed.l.nm, pdk.device_class("core").min_length_nm)

    def test_main_merges_base_textproto(self) -> None:
        descriptor_path = _rlocation(PDK_TEST_CASES[0][0])
        pdk = pdk_parameters.load_pdk(descriptor_path)
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp) / "base.txtpb"
            base.write_text("# comment\nw { nm: 560 }\n", encoding="utf-8")
            out = Path(tmp) / "out.txtpb"
            status = pdk_parameters.main(
                [
                    f"--pdk-descriptor={descriptor_path}",
                    f"--base={base}",
                    "--field=l=device.core.min_length",
                    f"--out={out}",
                ]
            )
            self.assertEqual(status, 0)
            self.assertEqual(
                out.read_text(encoding="utf-8"),
                f"# comment\nw {{ nm: 560 }}\nl {{ nm: {pdk.device_class('core').min_length_nm} }}\n",
            )

    def test_rejects_invalid_specs_and_fields(self) -> None:
        pdk = self._cases()[0][0]
        with self.assertRaises(ValueError):
            pdk_parameters.resolve_nm(pdk, "device.core.bogus")
        with self.assertRaises(ValueError):
            pdk_parameters.resolve_nm(pdk, "unknown.core.min_length")
        with self.assertRaises(pdk_lib.PdkError):
            pdk_parameters.resolve_nm(pdk, "device.nonexistent.min_length")
        with self.assertRaises(ValueError):
            pdk_parameters.parse_fields(["bad_entry"])
        with self.assertRaises(ValueError):
            pdk_parameters.parse_fields(["1bad=device.core.min_length"])
        with self.assertRaises(ValueError):
            pdk_parameters.parse_fields(["l\n=device.core.min_length"])
        with self.assertRaises(ValueError):
            pdk_parameters.parse_fields(
                ["l=device.core.min_length", "l=device.core.min_width"]
            )


if __name__ == "__main__":
    for arg in sys.argv[1:]:
        desc, _, merged = arg.partition("|")
        PDK_TEST_CASES.append((desc, merged))
    sys.argv = sys.argv[:1]
    unittest.main()
