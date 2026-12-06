# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""End-to-end smoke test holding the in-process Rust deck compiler PyO3
extension (`_compile.compile_bytes` and its lazy-`cell_devices` wrapper
`compile_rust.compile_bytes`) byte-identical to the standalone `:compile_rust`
CLI binary on two real `spec_simulations` pools:

- `ota_gf180mcuD_postlayout` (post-layout extracted GF180MCU OTA with stress
  read-back, Monte Carlo mismatch, gradients, Op, DC, AC, and `output_noise`),
- `ota_sky130A_schematic` (schematic SKY130A OTA with Monte Carlo mismatch,
  gradients, Op, DC, AC, and `output_noise`).

Reads only round-0 `CompileInputs` and `*_plans.binpb` files via
`pool_first_plans`, so building and running the test executes zero simulations
while exercising both the non-Noise `cell_devices=None` path and the lazy
runfiles `<pdk>_cell_devices.binpb` Noise path end to end on both PDKs.
"""

from __future__ import annotations

import hashlib
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.pdk import simulation as simulation_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework import compile_rust
from ledare.toolbox.ngspice.compile import _compile

_COMPILER_RUST_RLOC = own_path("ledare/toolbox/ngspice/compile/compile_rust")


def _resolve(rloc: str) -> Path:
    rf = runfiles.Create()
    assert rf is not None, f"Bazel runfiles unavailable while resolving {rloc!r}"
    found = rf.Rlocation(rloc)
    assert found, f"runfile not found: {rloc!r}"
    return Path(found)


def _pair_pool_files(env_var: str) -> dict[str, tuple[Path, Path]]:
    """Pairs each type's first-round inputs, `first/<type>_compile_inputs.binpb`,
    with its first round's plans, `round_0/<type>_plans.binpb`, as
    `pool_first_plans` exposes them."""
    raw = os.environ[env_var].split()
    assert raw, f"{env_var} is empty"
    inputs: dict[str, Path] = {}
    plans: dict[str, Path] = {}
    for rloc in raw:
        path = _resolve(rloc)
        name = path.name
        if name.endswith("_compile_inputs.binpb"):
            type_name = name.removesuffix("_compile_inputs.binpb")
            assert type_name not in inputs, f"duplicate inputs for {type_name!r}"
            inputs[type_name] = path
        elif name.endswith("_plans.binpb"):
            type_name = name.removesuffix("_plans.binpb")
            assert type_name not in plans, f"duplicate plans for {type_name!r}"
            plans[type_name] = path
        else:
            raise AssertionError(f"unexpected file in {env_var}: {path}")
    assert set(inputs) == set(plans), (
        f"{env_var}: inputs types {sorted(inputs)} != plans types {sorted(plans)}"
    )
    return {t: (inputs[t], plans[t]) for t in sorted(inputs)}


def _digest(data: bytes) -> tuple[int, str]:
    return len(data), hashlib.sha256(data).hexdigest()


class CompileExtensionPoolsSmokeTest(unittest.TestCase):
    def test_extension_and_lazy_wrapper_match_compile_rust_cli_on_real_pools(
        self,
    ) -> None:
        cli_binary = _resolve(_COMPILER_RUST_RLOC)
        cell_devices_by_pdk = {
            "gf180mcuD": _resolve(
                own_path("pdks/gf180mcuD/gf180mcuD_cell_devices.binpb")
            ),
            "sky130A": _resolve(own_path("pdks/sky130A/sky130A_cell_devices.binpb")),
        }
        pools = (
            ("ota_gf180mcuD_postlayout", "OTA_GF180MCUD_POSTLAYOUT_FILES", "gf180mcuD"),
            ("ota_sky130A_schematic", "OTA_SKY130A_SCHEMATIC_FILES", "sky130A"),
        )

        noise_rounds: list[tuple[str, str]] = []
        non_noise_rounds: list[tuple[str, str]] = []
        pdks_seen: set[str] = set()

        with tempfile.TemporaryDirectory() as temporary:
            out_path = Path(temporary, "cli_responses.binpb")
            for pool_name, env_var, expected_pdk in pools:
                paired = _pair_pool_files(env_var)
                self.assertEqual(
                    sorted(paired),
                    [
                        "amplifier_offset",
                        "amplifier_swing",
                        "loop_gain",
                        "open_loop_response",
                        "operating_point",
                        "output_noise",
                    ],
                )
                cd_path = cell_devices_by_pdk[expected_pdk]
                cd_bytes = cd_path.read_bytes()

                for type_name, (inputs_path, plans_path) in paired.items():
                    with self.subTest(pool=pool_name, type=type_name):
                        inputs_bytes = inputs_path.read_bytes()
                        plans_bytes = plans_path.read_bytes()
                        self.assertGreater(len(inputs_bytes), 0)
                        self.assertGreater(len(plans_bytes), 0)

                        pdk_name = _compile.pdk_name(inputs_bytes)
                        self.assertEqual(pdk_name, expected_pdk)
                        assert pdk_name is not None
                        pdks_seen.add(pdk_name)

                        needs_cd = _compile.needs_cell_devices(plans_bytes)
                        self.assertEqual(needs_cd, type_name == "output_noise")

                        # The PDK's simulator's configuration, which every
                        # entry point compiles on beside the inputs'
                        # descriptor.
                        simulation_bytes = simulation_lib.simulation_of(
                            pdk_testing.load(expected_pdk)
                        ).SerializeToString(deterministic=True)
                        simulation_path = Path(temporary, "simulation.binpb")
                        simulation_path.write_bytes(simulation_bytes)

                        # 1. Standalone `:compile_rust` CLI output.
                        if out_path.exists():
                            out_path.unlink()
                        completed = subprocess.run(
                            [
                                str(cli_binary),
                                f"--inputs={inputs_path}",
                                f"--plans={plans_path}",
                                f"--responses={out_path}",
                                f"--simulation={simulation_path}",
                                "--read-back=show",
                                f"--cell-devices={cd_path}",
                            ],
                            capture_output=True,
                            text=True,
                            check=False,
                        )
                        self.assertEqual(completed.returncode, 0, completed.stderr)
                        cli_bytes = out_path.read_bytes()
                        cli_summary = _digest(cli_bytes)
                        self.assertGreater(cli_summary[0], 0)
                        # The compiler compiled: every planned call came back
                        # planned with its simulations, none as an error, so
                        # identical refusals from all three entry points
                        # can't pass for agreement.
                        plans = protocol_pb2.Responses.FromString(plans_bytes)
                        compiled = protocol_pb2.Responses.FromString(cli_bytes)
                        self.assertEqual(
                            [r.id for r in compiled.responses],
                            [r.id for r in plans.responses],
                        )
                        for planned_in, out in zip(
                            plans.responses, compiled.responses, strict=True
                        ):
                            self.assertEqual(
                                out.WhichOneof("outcome"),
                                planned_in.WhichOneof("outcome"),
                                out.id,
                            )
                            if planned_in.WhichOneof("outcome") == "planned":
                                self.assertEqual(
                                    len(out.planned.simulations),
                                    len(planned_in.planned.plans),
                                    out.id,
                                )
                                self.assertGreater(len(out.planned.simulations), 0)

                        # 2. Lazy wrapper `compile_rust.compile_bytes(..., cell_devices=None)`:
                        #    resolves `<pdk>_cell_devices.binpb` from runfiles only on
                        #    Noise rounds and passes `None` otherwise.
                        lazy_bytes = compile_rust.compile_bytes(
                            inputs_bytes,
                            plans_bytes,
                            read_back="show",
                            cell_devices=None,
                            pdk=pdk_testing.load(expected_pdk),
                            subset=False,
                        )
                        self.assertEqual(_digest(lazy_bytes), cli_summary)

                        # 3. Direct `_compile.compile_bytes` parity.
                        direct_bytes = _compile.compile_bytes(
                            inputs_bytes,
                            plans_bytes,
                            read_back="show",
                            cell_devices=cd_bytes if needs_cd else None,
                            simulation=simulation_bytes,
                            subset=False,
                        )
                        self.assertEqual(_digest(direct_bytes), cli_summary)

                        if needs_cd:
                            # Confirm Noise genuinely requires `cell_devices`:
                            # omitting it raises `ValueError` upfront instead
                            # of compiling without cell devices.
                            expected_err = (
                                f"{expected_pdk} has no cell_devices for Noise "
                                "analysis; pass cell_devices or depend on "
                                "//ledare/pdk:cell_devices"
                            )
                            with self.assertRaises(ValueError) as err:
                                _compile.compile_bytes(
                                    inputs_bytes,
                                    plans_bytes,
                                    read_back="show",
                                    cell_devices=None,
                                    simulation=simulation_bytes,
                                    subset=False,
                                )
                            self.assertEqual(str(err.exception), expected_err)
                            noise_rounds.append((pool_name, type_name))
                        else:
                            non_noise_rounds.append((pool_name, type_name))

        self.assertEqual(pdks_seen, {"gf180mcuD", "sky130A"})
        self.assertEqual(
            noise_rounds,
            [
                ("ota_gf180mcuD_postlayout", "output_noise"),
                ("ota_sky130A_schematic", "output_noise"),
            ],
        )
        self.assertEqual(len(non_noise_rounds), 10)


if __name__ == "__main__":
    unittest.main()
