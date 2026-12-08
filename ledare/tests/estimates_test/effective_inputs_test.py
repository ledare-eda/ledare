# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Integration test of reason-free `EffectiveInputs` extraction, variant
`inherit_estimates = True` inheritance (dropping `unchecked`), blocks without
an exceptions file (0-byte canonical output), and sweep `_sweep_estimates`
merging (`BUILD.bazel`)."""

from __future__ import annotations

import unittest
from pathlib import Path

from ledare import exceptions_pb2

_PACKAGE = Path("ledare/tests/estimates_test")


def _read_effective(path: Path) -> exceptions_pb2.EffectiveInputs:
    return exceptions_pb2.EffectiveInputs.FromString(path.read_bytes())


class EffectiveInputsIntegrationTest(unittest.TestCase):
    def test_base_and_inheritable_effective_inputs(self) -> None:
        base_dir = _PACKAGE / "effective_base_exceptions_extract" / "gf180mcuD"
        full = _read_effective(base_dir / "effective_inputs.binpb")
        inheritable = _read_effective(base_dir / "inheritable_effective_inputs.binpb")

        expected_declined = ["estimated_diffusion_stress"]
        expected_overridden = [
            (
                "estimated_forward_bias",
                [("core: pmos", 0.55), ("thick_oxide: pmos", 0.65)],
            ),
            ("estimated_hot_carriers", [("", 0.8)]),
            ("estimated_resistor_mismatch", [("", 2.5)]),
        ]
        expected_transients = [("core", 1.2, 0.04)]

        for msg in (full, inheritable):
            self.assertEqual(list(msg.declined), expected_declined)
            self.assertEqual(
                [
                    (
                        override.estimate,
                        [(fig.name, fig.value) for fig in override.figures],
                    )
                    for override in msg.overridden
                ],
                expected_overridden,
            )
            self.assertEqual(
                [(tf.device_class, tf.peak, tf.duty) for tf in msg.transient_figures],
                expected_transients,
            )

        # Full effective inputs carry the target's `unchecked` opt-out;
        # inheritable effective inputs (used by `inherit_estimates = True`)
        # drop `unchecked`.
        self.assertEqual(list(full.unchecked), ["drops"])
        self.assertEqual(list(inheritable.unchecked), [])

    def test_electromigration_opt_out_follows_not_inherited(self) -> None:
        em_dir = _PACKAGE / "effective_em_unchecked_exceptions_extract" / "gf180mcuD"
        full = _read_effective(em_dir / "effective_inputs.binpb")
        inheritable = _read_effective(em_dir / "inheritable_effective_inputs.binpb")

        self.assertEqual(list(full.declined), ["estimated_resistor_mismatch"])
        self.assertEqual(list(inheritable.declined), ["estimated_resistor_mismatch"])

        unchecked = list(full.unchecked)
        self.assertEqual(unchecked, sorted(unchecked))
        self.assertIn("electromigration", unchecked)
        for follower in (
            "diode_bias",
            "hot_carriers",
            "narrow_poly",
            "poly_currents",
            "resistor_currents",
            "voltages",
        ):
            self.assertIn(follower, unchecked)
        self.assertEqual(list(inheritable.unchecked), [])

    def test_block_without_exceptions_has_empty_effective_inputs(self) -> None:
        no_ex_dir = _PACKAGE / "resistor_exceptions_extract" / "gf180mcuD"
        for filename in (
            "effective_inputs.binpb",
            "inheritable_effective_inputs.binpb",
        ):
            raw = (no_ex_dir / filename).read_bytes()
            self.assertEqual(raw, b"")
            decoded = exceptions_pb2.EffectiveInputs.FromString(raw)
            self.assertEqual(list(decoded.declined), [])
            self.assertEqual(list(decoded.overridden), [])
            self.assertEqual(list(decoded.transient_figures), [])
            self.assertEqual(list(decoded.unchecked), [])

    def test_sweep_merges_over_inheritable_effective_inputs(self) -> None:
        swept = _read_effective(
            _PACKAGE
            / "resistor_declining_estimates"
            / "gf180mcuD"
            / "effective_inputs.binpb"
        )
        self.assertEqual(list(swept.declined), ["estimated_resistor_mismatch"])
        self.assertEqual(list(swept.overridden), [])
        self.assertEqual(list(swept.transient_figures), [])
        self.assertEqual(list(swept.unchecked), [])

    def test_dual_pdk_opt_out_followers_differ_by_pdk(self) -> None:
        base_dir = _PACKAGE / "effective_dual_pdk_exceptions_extract"
        gf_full = _read_effective(base_dir / "gf180mcuD" / "effective_inputs.binpb")
        gf_inh = _read_effective(
            base_dir / "gf180mcuD" / "inheritable_effective_inputs.binpb"
        )
        sky_full = _read_effective(base_dir / "sky130A" / "effective_inputs.binpb")
        sky_inh = _read_effective(
            base_dir / "sky130A" / "inheritable_effective_inputs.binpb"
        )

        # Each PDK carries its own declines and overrides, and drops
        # `unchecked` in `inheritable_effective_inputs.binpb`.
        self.assertEqual(list(gf_full.declined), [])
        self.assertEqual(
            [
                (ov.estimate, [(f.name, f.value) for f in ov.figures])
                for ov in gf_full.overridden
            ],
            [("estimated_resistor_mismatch", [("", 2.2)])],
        )
        self.assertEqual(list(sky_full.declined), ["estimated_well_bias"])
        self.assertEqual(list(sky_full.overridden), [])
        self.assertEqual(list(gf_inh.declined), list(gf_full.declined))
        self.assertEqual(list(gf_inh.overridden), list(gf_full.overridden))
        self.assertEqual(list(sky_inh.declined), list(sky_full.declined))
        self.assertEqual(list(sky_inh.overridden), list(sky_full.overridden))
        self.assertEqual(list(gf_inh.unchecked), [])
        self.assertEqual(list(sky_inh.unchecked), [])

        # `electromigration` opt-out followers differ across PDKs: sky130A
        # implements `high_voltage_wells` and `preferred_resistor_currents`,
        # whereas gf180mcuD leaves them unimplemented.
        gf_unchecked = set(gf_full.unchecked)
        sky_unchecked = set(sky_full.unchecked)
        self.assertEqual(list(gf_full.unchecked), sorted(gf_full.unchecked))
        self.assertEqual(list(sky_full.unchecked), sorted(sky_full.unchecked))
        self.assertNotIn("high_voltage_wells", gf_unchecked)
        self.assertNotIn("preferred_resistor_currents", gf_unchecked)
        self.assertIn("high_voltage_wells", sky_unchecked)
        self.assertIn("preferred_resistor_currents", sky_unchecked)
        self.assertNotEqual(gf_unchecked, sky_unchecked)


if __name__ == "__main__":
    unittest.main()
