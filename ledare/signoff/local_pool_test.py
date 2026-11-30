# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Sign-off's pools run in process by the Rust programs (local_pool.py),
each held to the Python that the Bazel actions run until steps 7f and 7g
swap them, on the same block, one that places no child, as the driver
takes no hierarchy: each check's readings of the inverter's pool
and of its channels, to the bytes that the Python reads in process
(`pool_readings.in_process`), and the symmetry check's of a mirror whose
extracted netlist is written out here, to the bytes that the Python's
calibration and readings' program write (`calibration.catalog`,
`preparation.local`, read.py); a use that the PDK's limits don't cover,
each check's readings, to the Python action's (`pool_readings.written`);
a calibration of fewer samples, whose sessions are a prefix of the
block's, simulated once; and a class that no spec of data made, a
planner's usage and a decline that no estimate of the PDK's has, each
refused in its words."""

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
from ledare.pdk import descriptor_answers, mismatch_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.procedural.testing import schematic_script
from ledare.signoff import local_pool, pool, pool_readings, programs
from ledare.signoff.electromigration.inverters import (
    LogicSpec,
    inverter,
    inverter_spec,
    lifetime,
)
from ledare.signoff.electromigration.limits import limited
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.fixture_specs import fixture_specs
from ledare.signoff.hot_carriers.channel_readings import ChannelReadings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.symmetry import calibration, mirror, read
from ledare.signoff.symmetry.symmetry_readings_pb2 import SymmetryReadings
from ledare.sim import kernel, session_cache, session_pb2
from ledare.spec import preparation, preparation_pb2, stages
from ledare.spec.spec import Spec

TARGET = "//t:inverter"
GF180 = pdk_lib.load("gf180mcuD")

# A 1 : 2 current mirror, the diode M1 on iin, its members a moderate group,
# of the mirror's spec's ports (fixture_specs/mirror.bench).
mirrored = schematic_script(
    "mirrored",
    """
    ports([inout("iin"), inout("iout"), ground("vss")])
    nmos("M1", "core", d = "iin", g = "iin", s = "vss", b = "vss", w = 2000, l = 1000)
    nmos("M2", "core", d = "iout", g = "iin", s = "vss", b = "vss", w = 2000, l = 1000, multiplier = 2)
    intents([moderate_match(["M1", "M2"])])
    """,
    module=__name__,
)


def _extracted(pdk: pdk_lib.Pdk) -> str:
    """The mirror's extracted netlist, as Magic names its nets and devices:
    each MOSFET of the PDK's core NMOS cell, M2's two units apart, and
    their sources through the wiring's resistance to vss."""
    cell = pdk.device_class("core").nmos(w=units.um(2), l=units.um(1)).cell
    return "\n".join(
        [
            ".subckt mirrored iin iout vss",
            f"X0 iin iin vss.s0 vss {cell}",
            f"X1 iout iin vss.s1 vss {cell}",
            f"X2 iout iin vss.s2 vss {cell}",
            "R0 vss vss.s0 1",
            "R1 vss vss.s1 2",
            "R2 vss vss.s2 3",
            ".ends",
            "",
        ]
    )


def _planning(catalog: preparation.Catalog, capacity: int) -> stages.Planning:
    """`catalog`'s stages planned in process, each of the merged plan of the
    stage before and its results, as the Python's planning program planned
    them (`preparation.plan_stage`)."""

    def planning(stage: stages.Stage) -> None:
        previous = (
            preparation_pb2.Preparation.FromString(stage.previous.read_bytes())
            if stage.previous is not None
            else None
        )
        results = preparation.Results(
            stage.results,
            stage.mismatch_results,
            previous.combined if previous is not None else (),
        )
        plan = preparation.plan_stage(
            catalog, previous, results, stage.requests, capacity
        )
        if stage.last:
            catalog.validate(plan, complete=True)
        stage.plan.write_bytes(plan.SerializeToString(deterministic=True))

    return planning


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

    def test_each_checks_readings_are_the_pythons(self) -> None:
        """Every check's readings of the inverter's DC state and activity at
        each condition of its use, and the hot carrier check's of its
        channels too, written by the Rust programs, are the bytes that the
        Python reads of the same spec in process, its own pool's."""
        spec = fixture_specs.spec_class("diode_both")(
            inverter(units.um(2), GF180),
            GF180,
            units.um(2),
            requirements=Use(lifetime=lifetime(125, (1.0,))),
        )
        checks = sorted(pool_readings.READERS)
        found = local_pool.readings(
            local_pool.Block.of(spec, TARGET),
            checks,
            self.root,
            answers=local_pool.pool_answers(GF180),
        )
        self.assertEqual(sorted(found), checks)
        for check in checks:
            with self.subTest(check=check):
                python = pool_readings.in_process(spec, TARGET, GF180.name, check, None)
                whole = (
                    python.whole()
                    if isinstance(python, ChannelReadings)
                    else python.complete()
                )
                self.assertEqual(
                    found[check], whole.SerializeToString(deterministic=True)
                )
        # Of each part that the checks read.
        message = PoolReadings.FromString(found["voltages"])
        self.assertTrue(message.read)
        self.assertEqual([s.name for s in message.declared.states], ["midway"])
        self.assertEqual([a.name for a in message.declared.activities], ["cycling"])
        self.assertTrue(message.voltages)

    def test_a_use_that_the_limits_dont_cover_plans_nothing(self) -> None:
        """At 200 °C, which no column of the PDK's limits covers, the pool
        plans nothing, and each check's readings are the Python action's of
        an empty pool: what the spec declares and its use, without the
        pool's part."""
        spec = inverter_spec(celsius=200, cls=LogicSpec, scales=(1.0,))
        answers = local_pool.pool_answers(GF180)
        checks = sorted(pool_readings.READERS)
        found = local_pool.readings(
            local_pool.Block.of(spec, TARGET), checks, self.root, answers=answers
        )
        empty = preparation_pb2.Preparation()
        written = pool_readings.written(
            spec,
            TARGET,
            GF180,
            Tech(limited(GF180, descriptor_answers.of(answers)).pdk),
            checks,
            pool.Simulations(empty, preparation.Results([], [], empty.combined)),
        )
        for check in checks:
            with self.subTest(check=check):
                self.assertEqual(
                    found[check], written[check].SerializeToString(deterministic=True)
                )
        message = PoolReadings.FromString(found["electromigration"])
        self.assertFalse(message.read)
        self.assertTrue(message.HasField("use"))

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
        self.spice = _extracted(GF180)

    def _python(self, name: str) -> bytes:
        """The symmetry check's readings of the mirror under the spec `name`,
        as the Python's planning and readings' program write them: its
        calibration planned and simulated in process, as the Python pool's
        actions did, and read."""
        package = self.block.package
        instance = fixture_specs.spec_class(name)(self.block, GF180, NoParameters())
        found = calibration.catalog(
            GF180,
            package,
            self.spice,
            instance if mirror.needs_operating_point(package) else None,
        )
        directory = self.root / f"python_{name}"
        directory.mkdir()
        planned, results = preparation.local(found, directory)
        files = {
            "manifest": planned.SerializeToString(),
            "circuit": package.SerializeToString(),
            "extracted": self.spice.encode(),
            "parameters": b"",
        }
        for file, data in files.items():
            (directory / file).write_bytes(data)
        readings = directory / "readings.binpb"
        self.assertEqual(
            read.main(
                [
                    f"--pdk={GF180.name}",
                    f"--extracted={directory / 'extracted'}",
                    f"--circuit={directory / 'circuit'}",
                    f"--generator={__name__}:mirrored",
                    f"--spec={fixture_specs.reference(name)}",
                    f"--parameters-file={directory / 'parameters'}",
                    f"--simulation-manifest={directory / 'manifest'}",
                    *(f"--simulation-results={path}" for path in results.directories),
                    *(
                        f"--simulation-mismatch-results={path}"
                        for path in results.mismatch_directories
                    ),
                    f"--readings={readings}",
                ]
            ),
            0,
        )
        return readings.read_bytes()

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

    def test_the_readings_are_the_pythons(self) -> None:
        """Of the mirror's spec, its DC state measured, its devices held and
        its unit's Monte Carlo samples reduced; and of its spec that
        declares no DC state, nothing measured: each the bytes that the
        Python writes."""
        found = {name: self._rust(name) for name in ("mirror", "mirror_unbiased")}
        for name, rust in found.items():
            with self.subTest(spec=name):
                self.assertEqual(rust, self._python(name))
        # The biased mirror's calibration measured its DC state and its
        # unit's spread at each finger's current; the unbiased's, nothing.
        biased = SymmetryReadings.FromString(found["mirror"])
        self.assertEqual(
            (biased.typical_state, biased.calibrated, biased.has_operating_point),
            ("fed", True, True),
        )
        self.assertEqual(len(biased.sigmas), 1)
        self.assertGreater(biased.sigmas[0].sigma, 0)
        unbiased = SymmetryReadings.FromString(found["mirror_unbiased"])
        self.assertEqual(
            (
                unbiased.no_operating_point,
                unbiased.has_operating_point,
                len(unbiased.sigmas),
            ),
            ("a fixture of a spec that declares no DC state", False, 0),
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
        simulated once, and the 100's simulate their last two alone, as
        operating_point_test's CalibrationSchedulingTest holds of the
        Python's in process. The 35 are planned by the Python's catalog
        (calibration.py), of whose 100 the Rust planner's are the readings
        (`test_the_readings_are_the_pythons`), as no command line plans
        fewer than its `SAMPLES`; the 100 by the Rust planner, as a sweep
        plans them (`local_pool.symmetry`)."""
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
        instance = fixture_specs.spec_class("mirror")(
            self.block, GF180, NoParameters(), requirements=NoRequirements()
        )
        planned = calibration.plan

        def of_35(*args: Any, **kwargs: Any) -> Any:
            kwargs["samples"] = 35
            return planned(*args, **kwargs)

        with (
            mock.patch.object(kernel, "execute", side_effect=execute),
            mock.patch.object(calibration, "plan", side_effect=of_35),
        ):
            executed.append([])
            stages.run(
                thirty_five,
                local_pool.CALIBRATION_STAGES,
                _planning(
                    calibration.catalog(
                        GF180, self.block.package, self.spice, instance
                    ),
                    local_pool.CALIBRATION_STAGES,
                ),
                GF180,
            )
        hundred = self.root / "hundred"
        hundred.mkdir()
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
        self.assertTrue(all(smaller[stage] <= larger[stage] for stage in range(3)))
        # Each simulated once, by the first that asked for it, and nothing
        # else: the 35's every request, then the 100's last two sessions
        # alone.
        first = set().union(*smaller.values())
        self.assertEqual(Counter(executed[0]), Counter(first))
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
