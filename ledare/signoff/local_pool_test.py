# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Sign-off's pools run in process by the Rust programs (local_pool.py),
as a sweep runs them: both pools read once for every check, by one run of
the readings' program; a calibration of 35 samples, as the Python planned
it, then the block's of 100, with shared results, the smaller's sessions a
prefix of the larger's, simulated once; what a reader wrote, as the driver
gives it; and a class that no spec of data made, a planner's usage and a
decline that no estimate of the PDK's has, each refused in its words. The
readings that the pools' programs write of the checks' fixtures, held to
the Python's, are fixture_pools_test.py's, of the pool rules' targets
(proposals/bazel_sweeps.md, the lead's decision 10)."""

from __future__ import annotations

import tempfile
import unittest
from collections import Counter
from pathlib import Path
from typing import Any
from unittest import mock

from ledare import units, units_pb2
from ledare.layout.tech import Tech
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk import mismatch_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.runfiles import own_path
from ledare.signoff import local_pool, programs, recordings_held
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.inverters import (
    LogicSpec,
    inverter,
    inverter_spec,
)
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.electromigration.use import conditions_of
from ledare.signoff.fixture_specs import fixture_specs
from ledare.signoff.hot_carriers.channel_readings import ChannelReadings
from ledare.signoff.hot_carriers.channel_readings_pb2 import HotCarriersReadings
from ledare.signoff.mirror_pools import extracted, mirrored
from ledare.signoff.readings import VoltageReadings
from ledare.sim import kernel, session_cache, session_pb2
from ledare.spec import recorded_plans, stages
from ledare.spec.spec import Spec

TARGET = "//t:inverter"
GF180 = pdk_lib.load("gf180mcuD")

# The stages of the mirror's calibration of 35 samples as the Python's
# catalog planned them, recorded (ledare/signoff/record_python.py).
_MIRROR_35 = "ledare/signoff/testdata/local_pool_mirror_35_samples.txtpb"


def _requested(directory: Path) -> dict[int, set[str]]:
    """The requests of each stage of the pool run in `directory` that its
    sessions simulated, by stage, each by its digest and its models' root's
    name, as `execute` keys them: the PDK's models', or the copy's that
    deals mismatch."""
    roots = {
        "requests": pdk_lib.models_root(GF180).name,
        "mismatch_requests": pdk_lib.mismatch_root(GF180).name,
    }
    found: dict[int, set[str]] = {}
    for stage in range(local_pool.CALIBRATION_STAGES):
        found[stage] = set()
        for name, root in roots.items():
            for path in (directory / f"{name}_{stage}").iterdir():
                request = session_pb2.SessionRequest.FromString(path.read_bytes())
                found[stage].add(f"{kernel.digest(request)}@{root}")
    return found


class ReadingsTest(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def test_a_class_that_no_spec_of_data_made_is_refused(self) -> None:
        class Python(
            Spec[units_pb2.Length, Use], no_operating_point="a", no_activity="b"
        ):
            pass

        spec = Python(inverter(units.um(2), GF180), GF180, units.um(2))
        with self.assertRaises(TypeError) as raised:
            local_pool.Block.of(spec, TARGET)
        self.assertEqual(
            str(raised.exception),
            "Python is no spec of data's class: sign-off's planners read a spec of "
            "data (ledare.spec.data_spec)",
        )

    def test_a_planners_usage_is_its_error(self) -> None:
        """A count of conditions that isn't one, which the planner's command
        line refuses, its usage's words and status."""
        spec = inverter_spec(cls=LogicSpec, scales=(1.0,))
        with self.assertRaises(programs.ProgramError) as raised:
            local_pool.readings(
                local_pool.Block.of(spec, TARGET),
                ["voltages"],
                self.root,
                answers=local_pool.pool_answers(GF180),
                max_conditions=-1,
            )
        self.assertEqual(raised.exception.status, 2)
        self.assertEqual(
            str(raised.exception),
            f"{local_pool.PLANNING} exited with 2:\n"
            "usage: plan [options]\n"
            "plan: error: argument --max-conditions: invalid int value: '-1'\n",
        )


class InProcessTest(unittest.TestCase):
    def test_the_pools_read_once_for_every_check(self) -> None:
        """A sweep's hot carrier check reads the electromigration check's
        pool's currents and voltages, and its own pool's channels, of one
        run of the readings' program beside every other check's, as the
        readings action writes them once, after each pool's stages are
        planned (local_pool.py): of the inverter's activity alone, no DC
        state's, and its channels over its period at each condition of its
        use."""
        spec = inverter_spec(cls=LogicSpec, scales=(1.0,))
        conditions = conditions_of(spec, Tech(GF180), TARGET)
        ran = mock.Mock(wraps=programs.ran)
        with mock.patch.object(programs, "ran", ran):
            found = local_pool.readings_of(spec, TARGET, ["hot_carriers", "voltages"])
        self.assertEqual(
            [call.args[0] for call in ran.call_args_list],
            [local_pool.PLANNING] * 5 + [local_pool.READINGS],
        )
        self.assertEqual(
            [Path(call.args[1][0]).parent.name for call in ran.call_args_list[:5]],
            ["electromigration"] * 3 + ["hot_carriers"] * 2,
        )
        readings = ChannelReadings(
            HotCarriersReadings.FromString(found["hot_carriers"])
        )
        self.assertEqual(readings.currents(), {})
        self.assertEqual(readings.voltages(), VoltageReadings({}, {}))
        channels_read = readings.channels()
        self.assertEqual(
            list(channels_read), [At("cycling", c.describe()) for c in conditions]
        )
        for period in channels_read.values():
            self.assertEqual(sorted(period.amperes), ["MN", "MP"])


class WroteTest(unittest.TestCase):
    """What a reader wrote, as the driver gives it (`local_pool.wrote`):
    every file of its directory by its name less `.binpb`, a file beyond
    those asked of it among them; but two files of one name, and a file
    asked of it that it didn't write, each refused in its words, there and
    through the pools' readings, whose reader exits as one that succeeded,
    so that no caller reads a part of what it asked for."""

    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def test_every_file_is_given_by_its_name(self) -> None:
        for name in ("electromigration.binpb", "voltages.binpb", "extra.binpb"):
            (self.root / name).write_bytes(b"")
        self.assertEqual(
            local_pool.wrote("reader", self.root, ["electromigration", "voltages"]),
            {
                "electromigration": self.root / "electromigration.binpb",
                "extra": self.root / "extra.binpb",
                "voltages": self.root / "voltages.binpb",
            },
        )

    def test_two_files_of_one_name_are_refused_naming_both(self) -> None:
        (self.root / "voltages").write_bytes(b"a")
        (self.root / "voltages.binpb").write_bytes(b"b")
        with self.assertRaises(ValueError) as raised:
            local_pool.wrote("reader", self.root, ["voltages"])
        self.assertEqual(
            str(raised.exception),
            f"reader wrote voltages and voltages.binpb in {self.root}, two files "
            "of voltages",
        )

    def test_a_file_asked_and_not_written_is_refused_naming_it(self) -> None:
        (self.root / "electromigration.binpb").write_bytes(b"")
        with self.assertRaises(FileNotFoundError) as raised:
            local_pool.wrote(
                "reader", self.root, ["electromigration", "voltages", "diode_bias"]
            )
        self.assertEqual(
            str(raised.exception),
            f"reader wrote no voltages.binpb, diode_bias.binpb in {self.root}, "
            "which it was asked to write",
        )

    def _omitting(self, omitted: str) -> None:
        """The readers run as ones that exit as they succeed, each writing
        every file of its `--readings` but `omitted`'s; the pools, planned
        and simulated, of nothing."""

        def ran(program: str, arguments: list[str]) -> None:
            for argument in arguments:
                if not argument.startswith("--readings="):
                    continue
                given = argument.removeprefix("--readings=")
                check, equals, path = given.partition("=")
                if not equals:
                    check, path = Path(given).stem, given
                if check != omitted:
                    Path(path).write_bytes(b"")

        manifest = stages.Pool(self.root / "manifest.binpb", (), ())
        self.addCleanup(mock.patch.stopall)
        mock.patch.object(local_pool, "_pool", return_value=manifest).start()
        mock.patch.object(local_pool.programs, "ran", side_effect=ran).start()

    def test_a_reader_that_omits_a_check_fails_the_readings(self) -> None:
        block = local_pool.Block.of(inverter_spec(cls=LogicSpec, scales=(1.0,)), TARGET)
        self._omitting("voltages")
        with self.assertRaises(FileNotFoundError) as raised:
            local_pool.readings(
                block,
                ["electromigration", "voltages"],
                self.root,
                answers=local_pool.pool_answers(GF180),
            )
        self.assertEqual(
            str(raised.exception),
            f"{local_pool.READINGS} wrote no voltages.binpb in "
            f"{self.root / 'readings'}, which it was asked to write",
        )

    def test_a_reader_that_omits_its_readings_fails_the_symmetry(self) -> None:
        block = local_pool.Block.of(inverter_spec(cls=LogicSpec, scales=(1.0,)), TARGET)
        self._omitting(local_pool.SYMMETRY)
        with self.assertRaises(FileNotFoundError) as raised:
            local_pool.symmetry(block, "", self.root, estimated=())
        self.assertEqual(
            str(raised.exception),
            f"{local_pool.SYMMETRY_READINGS} wrote no symmetry.binpb in "
            f"{self.root / 'symmetry_readings'}, which it was asked to write",
        )


class SymmetryTest(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.block = mirrored(NoParameters(), GF180)
        self.spice = extracted(GF180)

    def _rust(self, name: str) -> bytes:
        directory = self.root / f"rust_{name}"
        directory.mkdir()
        instance = fixture_specs.spec_class(name)(
            self.block, GF180, NoParameters(), requirements=NoRequirements()
        )
        return local_pool.symmetry(
            local_pool.Block.of(instance, "//t:mirrored"),
            self.spice,
            directory,
            estimated=mismatch_estimates.load(GF180),
        )

    def test_a_smaller_population_simulates_a_prefix_of_the_sessions(
        self,
    ) -> None:
        """A calibration of the mirror's unit of 35 Monte Carlo samples, then
        the block's of 100, each through the one loop of a pool's stages
        (stages.py), with one run's shared results (`session_cache.share`):
        a session simulates its sample's whole chunk of 32 seeds
        (`session_seeds` of the crate `symmetry_measure`), so that the 35's
        two sessions of samples, seeds 1 to 64, are the 100's first two,
        simulated once, and the 100's simulate their last two alone. The 35
        are the stages that the Python's catalog planned (calibration.py's
        `plan` of 35 samples), recorded (`_MIRROR_35`), as no command line
        plans fewer than its `SAMPLES`; the 100 the Rust planner's, as a
        sweep plans them (`local_pool.symmetry`). Their stages hold requests
        of ngspice's results, so that on x86, where the 35 were recorded,
        each is held to what its planner was handed, and the 100's to the
        35's; elsewhere, only their counts."""
        on_x86 = recordings_held.on_x86()
        shared = self.root / "shared"
        shared.mkdir()
        session_cache.share(shared)
        self.addCleanup(session_cache.share, None)
        # Every execution of each run, in its order, repeats and all.
        executed: list[list[str]] = []
        original = kernel.execute

        def execute(
            request: session_pb2.SessionRequest, root: Path, *args: Any, **kwargs: Any
        ) -> session_pb2.SessionResult:
            executed[-1].append(f"{kernel.digest(request)}@{Path(root).name}")
            return original(request, root, *args, **kwargs)

        thirty_five = self.root / "thirty_five"
        thirty_five.mkdir()
        recorded = recorded_plans.load(own_path(_MIRROR_35))
        with mock.patch.object(kernel, "execute", side_effect=execute):
            executed.append([])
            stages.run(
                thirty_five,
                local_pool.CALIBRATION_STAGES,
                recorded_plans.planning(recorded, "mirror_35", hand_off=on_x86),
                GF180,
            )
        hundred = self.root / "hundred"
        hundred.mkdir()
        instance = fixture_specs.spec_class("mirror")(
            self.block, GF180, NoParameters(), requirements=NoRequirements()
        )
        with mock.patch.object(kernel, "execute", side_effect=execute):
            executed.append([])
            local_pool.symmetry(
                local_pool.Block.of(instance, "//t:mirrored"),
                self.spice,
                hundred,
                estimated=mismatch_estimates.load(GF180),
            )
        smaller = _requested(thirty_five)
        larger = _requested(hundred / "calibration")
        # Its DC state, its held devices, and its unit's sessions of seeds
        # 1 to 32 and 33 to 64, which the PDK's copy of the models that
        # deals mismatch simulates.
        self.assertEqual([len(smaller[stage]) for stage in range(3)], [1, 1, 2])
        self.assertEqual([len(larger[stage]) for stage in range(3)], [1, 1, 4])
        first = set().union(*smaller.values())
        self.assertEqual(Counter(executed[0]), Counter(first))
        if not on_x86:
            return
        # Each simulated once, by the first that asked for it, and nothing
        # else: the 35's every request, then the 100's last two sessions
        # alone.
        self.assertTrue(all(smaller[stage] <= larger[stage] for stage in range(3)))
        self.assertEqual(
            Counter(executed[1]), Counter(set().union(*larger.values()) - first)
        )
        self.assertEqual(len(executed[1]), 2)

    def test_a_decline_of_no_estimate_is_dropped_as_an_action_drops_it(
        self,
    ) -> None:
        """A decline of an estimate that the PDK doesn't have is none of the
        planner's, as the action is given only those of the PDK's
        estimates of a mismatch: the readings are those without it."""
        directory = self.root / "declined"
        directory.mkdir()
        instance = fixture_specs.spec_class("mirror")(
            self.block, GF180, NoParameters(), requirements=NoRequirements()
        )
        found = local_pool.symmetry(
            local_pool.Block.of(instance, "//t:mirrored"),
            self.spice,
            directory,
            estimated=mismatch_estimates.load(GF180),
            declined=["estimated_nothing"],
        )
        self.assertEqual(found, self._rust("mirror"))


if __name__ == "__main__":
    unittest.main()
