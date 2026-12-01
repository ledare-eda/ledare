# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Sign-off's pools run in process by the Rust programs (local_pool.py),
each held to what the Python wrote of the same block, one that places no
child, as the driver takes no hierarchy, before step 8 of
proposals/done/measurement_api.md deleted it, recorded
(ledare/signoff/record_python.py): each check's readings of the inverter's
pool and of its channels, to those that the Python read in process
(`pool_readings.in_process`), whole and by their digests; the symmetry
check's of a mirror whose extracted netlist is written out here, to the
readings that the Python's calibration and readings' program wrote
(`calibration.catalog`, `preparation.local`, read.py); and of a use that
the PDK's limits don't cover, each check's readings, to the Python's of an
empty pool, which are what the spec declares and its use
(`pool_readings.base`). Also: a calibration of 35 samples, as the Python
planned it, then the block's of 100, with shared results, the smaller's
sessions a prefix of the larger's, simulated once; and a class that no
spec of data made, a planner's usage and a decline that no estimate of the
PDK's has, each refused in its words."""

from __future__ import annotations

import gzip
import hashlib
import tempfile
import unittest
from collections import Counter
from pathlib import Path
from typing import Any
from unittest import mock

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare import units, units_pb2
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk import mismatch_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.runfiles import own_path
from ledare.schematic.procedural.testing import schematic_script
from ledare.signoff import local_pool, pool_readings, programs, recordings_held
from ledare.signoff.electromigration.inverters import (
    LogicSpec,
    inverter,
    inverter_spec,
    lifetime,
)
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.fixture_specs import fixture_specs
from ledare.signoff.hot_carriers.channel_readings_pb2 import HotCarriersReadings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.symmetry.symmetry_readings_pb2 import SymmetryReadings
from ledare.sim import kernel, session_cache, session_pb2
from ledare.spec import recorded_plans, stages
from ledare.spec.spec import Spec

TARGET = "//t:inverter"
GF180 = pdk_lib.load("gf180mcuD")

# The stages of the mirror's calibration of 35 samples as the Python's
# catalog planned them, recorded (ledare/signoff/record_python.py).
_MIRROR_35 = "ledare/signoff/testdata/local_pool_mirror_35_samples.txtpb"

# Each check's readings of the inverter under the spec diode_both, at the
# 25 conditions of its use at 125 °C, as the Python read them in process
# (`pool_readings.in_process`), recorded at main 42ba7b2ea on x86_64 before
# step 8 of proposals/done/measurement_api.md deleted it: each file's SHA-256
# and size, as six of them are 755 kB. The checks that read the same parts
# of the pool and the spec have the same bytes.
_DIODE_BOTH = {
    "diode_bias": (
        "17cb8655ba77228f492b94f6f0e4eb24157d7356cc252d39c43e827a6a4e2975",
        754687,
    ),
    "electromigration": (
        "27cac2517e1fb268bfce36605363bac9513be80424e24bbe415e6fb138c7b37c",
        754469,
    ),
    "high_voltage_wells": (
        "17cb8655ba77228f492b94f6f0e4eb24157d7356cc252d39c43e827a6a4e2975",
        754687,
    ),
    "hot_carriers": (
        "ce3b8221931e13a4e297923339b053f43956bf9268f17b950f58b43a822c7520",
        592475,
    ),
    "narrow_poly": (
        "e5d570834dfceea2e694ef261f422f7812c1b0d7755d55acdf60a15b5e4e8814",
        5759,
    ),
    "poly_currents": (
        "e5d570834dfceea2e694ef261f422f7812c1b0d7755d55acdf60a15b5e4e8814",
        5759,
    ),
    "preferred_resistor_currents": (
        "d2fd861f53aa4cf1631ff4e0d31f5d55d907446258afda17d6188489a9f63fa2",
        754687,
    ),
    "resistor_currents": (
        "d2fd861f53aa4cf1631ff4e0d31f5d55d907446258afda17d6188489a9f63fa2",
        754687,
    ),
    "voltages": (
        "17cb8655ba77228f492b94f6f0e4eb24157d7356cc252d39c43e827a6a4e2975",
        754687,
    ),
}


def _testdata(name: str) -> Path:
    """The file `name` of the package's testdata, in the runfiles."""
    location = own_path(f"ledare/signoff/testdata/{name}")
    files = runfiles.Create()
    found = files.Rlocation(location) if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"{location} is not in the runfiles")
    return Path(found)


def _diode_both_recorded(check: str) -> PoolReadings | HotCarriersReadings:
    """`check`'s readings of the inverter under the spec diode_both as the
    Python read them, recorded whole, compressed."""
    kind = (
        HotCarriersReadings if pool_readings.READERS[check].channels else PoolReadings
    )
    path = _testdata(f"local_pool_diode_both_{check}_gf180mcuD.readings.binpb.gz")
    return kind.FromString(gzip.decompress(path.read_bytes()))


def _symmetry_recorded(name: str) -> SymmetryReadings:
    """The symmetry readings of the mirror under the spec `name` as the
    Python wrote them, recorded."""
    path = _testdata(f"local_pool_{name}_gf180mcuD.readings.txtpb")
    return text_format.Parse(path.read_text(), SymmetryReadings())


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
        Python read of the same spec in process, its own pool's, as their
        digests and sizes pin them (`_DIODE_BOTH`), on x86, where they were
        recorded; their recording whole, each figure within a simulation's
        last digits of its CPU's elsewhere (recordings_held.py); and what
        each holds of the use and the pool."""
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
        self.assertEqual(sorted(_DIODE_BOTH), checks)
        if recordings_held.on_x86():
            self.assertEqual(
                {
                    check: (hashlib.sha256(data).hexdigest(), len(data))
                    for check, data in found.items()
                },
                _DIODE_BOTH,
            )
        for check in checks:
            with self.subTest(check=check):
                recorded = _diode_both_recorded(check)
                data = recorded.SerializeToString(deterministic=True)
                self.assertEqual(
                    (hashlib.sha256(data).hexdigest(), len(data)), _DIODE_BOTH[check]
                )
                self.assertEqual(
                    recordings_held.differences(
                        recorded, type(recorded).FromString(found[check])
                    ),
                    [],
                )
        # Of each part that the checks read: the DC state and the activity
        # at each of the 25 conditions, the activity's over its period.
        message = PoolReadings.FromString(found["voltages"])
        self.assertTrue(message.read)
        self.assertEqual([s.name for s in message.declared.states], ["midway"])
        self.assertEqual([a.name for a in message.declared.activities], ["cycling"])
        self.assertEqual(len(message.use.conditions), 25)
        self.assertEqual(
            Counter(reading.state for reading in message.voltages),
            Counter({"midway": 25, "cycling": 25}),
        )
        hot = HotCarriersReadings.FromString(found["hot_carriers"])
        self.assertEqual(
            Counter(reading.state for reading in hot.channels), Counter({"cycling": 25})
        )

    def test_a_use_that_the_limits_dont_cover_plans_nothing(self) -> None:
        """At 200 °C, which no column of the PDK's limits covers, the pool
        plans nothing, and each check's readings are the Python's of an
        empty pool, which its action wrote of what the spec declares and of
        its use alone (`pool_readings.base`), the hot carrier check's in its
        own readings, without the pool's part."""
        spec = inverter_spec(celsius=200, cls=LogicSpec, scales=(1.0,))
        answers = local_pool.pool_answers(GF180)
        checks = sorted(pool_readings.READERS)
        found = local_pool.readings(
            local_pool.Block.of(spec, TARGET), checks, self.root, answers=answers
        )
        for check in checks:
            with self.subTest(check=check):
                expected = pool_readings.base(spec, TARGET, GF180.name, check)
                whole = (
                    HotCarriersReadings(pool=expected)
                    if pool_readings.READERS[check].channels
                    else expected
                )
                self.assertEqual(
                    found[check], whole.SerializeToString(deterministic=True)
                )
        message = PoolReadings.FromString(found["electromigration"])
        self.assertFalse(message.read)
        self.assertTrue(message.HasField("use"))
        self.assertEqual(message.use.temperature_c, 200)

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
        declares no DC state, nothing measured: each the readings that the
        Python wrote, as recorded, on x86 the same bytes, elsewhere each
        figure within a simulation's last digits of its CPU's
        (recordings_held.py)."""
        found = {
            name: SymmetryReadings.FromString(self._rust(name))
            for name in ("mirror", "mirror_unbiased")
        }
        for name, rust in found.items():
            with self.subTest(spec=name):
                self.assertEqual(
                    recordings_held.differences(_symmetry_recorded(name), rust), []
                )
        # The biased mirror's calibration measured its DC state and its
        # unit's spread at each finger's current; the unbiased's, nothing.
        biased = found["mirror"]
        self.assertEqual(
            (biased.typical_state, biased.calibrated, biased.has_operating_point),
            ("fed", True, True),
        )
        self.assertEqual(len(biased.sigmas), 1)
        self.assertGreater(biased.sigmas[0].sigma, 0)
        unbiased = found["mirror_unbiased"]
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
