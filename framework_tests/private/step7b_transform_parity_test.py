# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Step 7b's temporary parity scaffold (proposals/measurement_api.md, step 7,
7b), which 7h removes: on real blocks, the crate `signoff_measure` held to
the Python that it is to replace (ledare/signoff/measure/step7b_compare.py):

    step7b_transform_parity_test --pool=<label> <files>... ...

Each block's files are `_electromigration_parity_inputs`' and
`_symmetry_parity_inputs`' (ledare/ledare.bzl): the electromigration
check's and the hot carrier check's terminal manifests and results, the
layout's circuit, the pool's answers, the block's parameters and, of a spec
of data, its hooks' file and its requirements; and the symmetry check's
terminal manifest. Of each block:

- its devices, and its testbenches surrounded alone, at random;
- each unit that its symmetry calibration measures, MOSFET or passive;
- of a block with a spec, its hooks against data_spec.py's class: what it
  declares, its use and the conditions of it held to the PDK's limits
  that the pool's answers fill, and at each, each DC state's and
  activity's testbench, its testbenches and their readers at random;
- and the pool's own results, read alike by the crate and the Python, at
  the first and the last of those conditions: each DC state's held
  devices' currents and voltages, and each activity's metered transient,
  its period and its channels, of both pools.

Its required sets are derived apart from what it compares: the blocks are
BUILD's list, and which of them has no spec, `--specless=<label>`, which
its exported hooks must agree with; of each block with a spec, the hooks
that the Python's class declares at the first and last of the conditions
that the Python gives, each of which a result of the electromigration pool
must be read at, and each activity's of a block with a MOSFET a result of
the channels' pool. A case counts only where every reader that it needs
read alike, a channel's only of a plot that saved the devices' currents:
refusals that both sides share count as none. Two self-checks show it on
modified copies: a channels' result taken from the electromigration pool
counts as none, and a spec's block whose hooks aren't exported fails."""

from __future__ import annotations

import random
import sys
import unittest
from pathlib import Path
from typing import Any

from python.runfiles import runfiles

from ledare import parameters
from ledare import requirements as requirements_lib
from ledare.circuit import circuit_pb2
from ledare.layout.tech import Tech
from ledare.pdk import descriptor_answers
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block
from ledare.signoff import channels
from ledare.signoff.electromigration import simulation
from ledare.signoff.electromigration.limits import limited
from ledare.signoff.measure import _step7b_parity as rust
from ledare.signoff.measure import step7b_compare as compare
from ledare.signoff.symmetry import calibration_pb2, operating_point
from ledare.sim import rawfile
from ledare.spec import data_spec, data_spec_pb2, preparation, preparation_pb2
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec, activities, dc_states, parameters_type

PDKS = ("gf180mcuD", "sky130A")

POOLS: dict[str, list[str]] = {}

# The blocks that BUILD says have no spec.
SPECLESS: set[str] = set()

# What each case of a pool's results needs to have read alike, by its kind:
# a DC state's held devices, an activity's metered transient and its
# period, and an activity's channels.
NEEDED = {
    "state": {"read_currents", "read_voltages"},
    "activity": {
        "metered_currents",
        "metered_voltages",
        "period of currents",
        "period of voltages",
    },
    "channels": {"channels_of"},
}


def _pdk_of(label: str) -> pdk_lib.Pdk:
    (name,) = (name for name in PDKS if label.endswith("_" + name))
    return pdk_lib.load(name)


def _block_of(label: str, pdk: pdk_lib.Pdk) -> str:
    """The block's target, as the pool's planner names it."""
    return label.removesuffix("_" + pdk.name)


class Files:
    """A block's files, by what each is, from its name and its pool's."""

    def __init__(self, paths: list[Path]) -> None:
        self.paths = paths

    def one(self, test: Any) -> Path | None:
        found = sorted({p for p in self.paths if test(p)})
        if len(found) > 1:
            raise ValueError(f"several files where one is: {found}")
        return found[0] if found else None

    def pool(self, pool: str, prefix: str) -> list[Path]:
        return sorted(
            p
            for p in self.paths
            if p.parent.name.endswith(pool) and p.name.startswith(prefix)
        )


def _results(
    files: Files, pool: str
) -> tuple[preparation_pb2.Preparation, preparation.Results]:
    (manifest,) = files.pool(pool, "stage_")
    planned = preparation_pb2.Preparation.FromString(manifest.read_bytes())
    return planned, preparation.Results(
        files.pool(pool, "results_"),
        files.pool(pool, "mismatch_results_"),
        planned.combined,
    )


def _hooks_of(label: str, files: Files) -> Path | None:
    """The block's spec's hooks, which it has exported where BUILD says
    that it has a spec, and only there."""
    hooks = files.one(lambda p: p.name.endswith("_hooks_spec.binpb"))
    if (hooks is None) != (label in SPECLESS):
        raise ValueError(
            f"{label}: BUILD says that it has {'no' if label in SPECLESS else 'a'} "
            f"spec, and its hooks are {'not ' if hooks is None else ''}exported"
        )
    return hooks


def _saves_currents(raw: bytes) -> bool:
    """Whether the plot of `raw` saved a device's currents, as a channels'
    deck does (`savecurrents_bsim4`), whose vectors are `@m...[id]`."""
    (plot,) = rawfile.read(raw)
    return any(name.endswith("[id]") or name.endswith("[id])") for name in plot.vectors)


def _raw(
    results: preparation.Results, invocation: preparation_pb2.PreparedInvocation
) -> bytes:
    """The raw plot of an invocation's last stage's one session's one
    analysis."""
    (session,) = invocation.sessions
    found = results.read(session.digest, session.mismatch_models)
    return {w.name: w.raw for w in found.waveforms}[f"{session.seed}_0.raw"]


class TransformParityTest(unittest.TestCase):
    def test_the_crate_is_the_pythons_on_real_blocks(self) -> None:
        self.assertTrue(POOLS)
        found = runfiles.Create()
        assert found is not None
        rng = random.Random(17)
        count = compare.Count()
        read_at = 0
        checked = False
        self.assertLessEqual(SPECLESS, set(POOLS))
        for label, given in sorted(POOLS.items()):
            files = Files([Path(found.Rlocation(path) or path) for path in given])
            pdk = _pdk_of(label)
            circuit = files.one(lambda p: p.name.endswith("_circuit.binpb"))
            assert circuit is not None
            package = circuit_pb2.Package.FromString(circuit.read_bytes())
            dut = Block.of_package(package)
            compare.flat(self, count, dut)
            compare.transforms(self, count, compare.surrounded(dut), dut, rng)
            self._calibration(count, files, rng)
            hooks = _hooks_of(label, files)
            if hooks is None:
                continue
            spec, hooked = self._spec(files, hooks, pdk, package)
            answers = files.one(lambda p: p.name.endswith("_pool_answers.binpb"))
            assert answers is not None
            tech = Tech(limited(pdk, descriptor_answers.read(answers)).pdk)
            with self.subTest(block=label):
                conditions = compare.hooks(
                    self,
                    count,
                    hooked,
                    spec,
                    tech,
                    _block_of(label, pdk),
                    answers.read_bytes(),
                    rng,
                )
                required = self._required(spec, conditions)
                seen = self._pools(count, files, spec, conditions)
                self.assertEqual(required - seen, set())
                read_at += len(seen)
                if not checked and any(pool == "channels" for _, _, pool in required):
                    # A channels' result taken from the electromigration
                    # pool, of the same activity at the same condition,
                    # saves no device's currents: no channel case counts.
                    substituted = self._pools(
                        count, files, spec, conditions, substitute=True
                    )
                    self.assertEqual(
                        {case for case in substituted if case[2] == "channels"}, set()
                    )
                    checked = True
        self.assertTrue(checked)
        print(f"{len(POOLS)} blocks, {read_at} results read: {count.compared}")
        required = {
            "flat_devices",
            "current_probes",
            "held_devices",
            "metered",
            "declared",
            "use_of",
            "conditions_of",
            "dc_state",
            "activity",
            "read_currents",
            "read_voltages",
            "metered_currents",
            "metered_voltages",
            "period of currents",
            "period of voltages",
            "channels_of",
            "unit_bench",
            "passive_bench",
            "passive_values",
        }
        self.assertEqual(required - set(count.compared), set())

    def test_a_specs_hooks_that_arent_exported_fail(self) -> None:
        """A block that BUILD says has a spec, whose hooks a modified copy
        of its files lacks, fails; and one without a spec that has hooks."""
        found = runfiles.Create()
        assert found is not None
        with_spec = sorted(set(POOLS) - SPECLESS)
        self.assertTrue(with_spec)
        label = with_spec[0]
        files = [Path(found.Rlocation(path) or path) for path in POOLS[label]]
        _hooks_of(label, Files(files))
        lacking = Files([p for p in files if not p.name.endswith("_hooks_spec.binpb")])
        with self.assertRaisesRegex(
            ValueError, "it has a spec, and its hooks are not exported"
        ):
            _hooks_of(label, lacking)
        SPECLESS.add(label)
        try:
            with self.assertRaisesRegex(
                ValueError, "it has no spec, and its hooks are exported"
            ):
                _hooks_of(label, Files(files))
        finally:
            SPECLESS.discard(label)

    def _calibration(
        self, count: compare.Count, files: Files, rng: random.Random
    ) -> None:
        """Each unit that the block's symmetry calibration measures."""
        (manifest,) = files.pool("_symmetry_simulations", "stage_")
        planned = preparation_pb2.Preparation.FromString(manifest.read_bytes())
        for invocation in planned.invocations:
            if invocation.state.type_name != "ledare.CalibrationState":
                continue
            state = calibration_pb2.CalibrationState.FromString(
                invocation.state.payload
            )
            for request in state.plan.calibrations:
                if request.HasField("passive"):
                    compare.passives(self, count, request.passive, rng)
                else:
                    compare.units(self, count, request.unit, request.amperes)

    def _spec(
        self, files: Files, hooks: Path, pdk: pdk_lib.Pdk, package: circuit_pb2.Package
    ) -> tuple[Spec[Any, Any], Any]:
        """The block's spec, data_spec.py's class's, and the crate's hooks,
        of the same files."""
        found = data_spec_pb2.DataSpec.FromString(hooks.read_bytes())
        made = data_spec.made(found)
        given = files.one(lambda p: p.name.endswith("_parameters.binpb"))
        required = files.one(lambda p: p.name.endswith("_requirements.binpb"))
        assert given is not None and required is not None
        kind = parameters_type(made)
        assert kind is not None
        params = parameters.read_file(given, kind, str(given))
        use = requirements_lib.read(made, required, str(required))
        spec = made(Block.of_package(package), pdk, params, requirements=use)
        hooked = rust.Hooks(
            hooks.read_bytes(),
            pdk.descriptor.SerializeToString(deterministic=True),
            package.SerializeToString(deterministic=True),
            given.read_bytes(),
            required.read_bytes(),
        )
        return spec, hooked

    def _required(
        self, spec: Spec[Any, Any], conditions: list[Condition]
    ) -> set[tuple[str, str, str]]:
        """The cases of the pools' results to read, apart from what is read:
        at the first and the last of `conditions`, each DC state's and each
        activity's of the electromigration pool, and of the channels' pool
        each activity's of a block with a MOSFET."""
        if not conditions:
            return set()
        chosen = {conditions[0].describe(), conditions[-1].describe()}
        kind = type(spec)
        mosfets = any(
            device.WhichOneof("kind") == "mosfet"
            for _, _, device in operating_point.flat_devices(spec.dut)
        )
        hooks = [s.name for s in dc_states(kind)] + [a.name for a in activities(kind)]
        return {(hook, at, "em") for at in chosen for hook in hooks} | {
            (a.name, at, "channels")
            for at in chosen
            for a in activities(kind)
            if mosfets
        }

    def _pools(
        self,
        count: compare.Count,
        files: Files,
        spec: Spec[Any, Any],
        conditions: list[Condition],
        substitute: bool = False,
    ) -> set[tuple[str, str, str]]:
        """The pools' own results, read alike at the first and the last of
        `conditions`: each case, a hook at a condition of a pool, whose
        readers that it needs all read alike, a channels' only of a plot that
        saved the devices' currents. With `substitute`, a channels' case
        reads the electromigration pool's result of its activity at its
        condition instead."""
        if not conditions:
            return set()
        chosen = {conditions[0].describe(), conditions[-1].describe()}
        kind = type(spec)
        states = {s.name: s for s in dc_states(kind)}
        switching = {a.name: a for a in activities(kind)}
        seen: set[tuple[str, str, str]] = set()
        activity_raw: dict[tuple[str, str], bytes] = {}
        for pool, catalog in (
            ("_electromigration_simulations", simulation.catalog(spec, conditions)),
            ("_hot_carriers_simulations", channels.catalog(spec, conditions)),
        ):
            planned, results = _results(files, pool)
            entries = {entry.id: entry for entry in catalog.entries}
            em = pool == "_electromigration_simulations"
            for invocation in planned.invocations:
                entry = entries[invocation.id]
                condition = entry.bench.condition
                at = condition.describe()
                if at not in chosen:
                    continue
                name = entry.call.args[0]
                if em and name in states:
                    bench = states[name].testbench(spec, condition)
                    raw = _raw(results, invocation)
                    read = compare.readers(self, count, bench, spec.dut, raw, None)
                    needed = NEEDED["state"]
                else:
                    built = switching[name].activity(spec, condition)
                    raw = (
                        activity_raw[(name, at)]
                        if substitute and not em
                        else _raw(results, invocation)
                    )
                    if em:
                        activity_raw[(name, at)] = raw
                    read = compare.readers(
                        self,
                        count,
                        built.testbench,
                        spec.dut,
                        None,
                        raw,
                        (built.start_s, built.transient.stop_s),
                    )
                    needed = NEEDED["activity" if em else "channels"]
                    if not em and not _saves_currents(raw):
                        continue
                if needed <= read:
                    seen.add((name, at, "em" if em else "channels"))
        return seen


def _arguments(argv: list[str]) -> list[str]:
    """Each `--pool=<label>` and the files after it, into `POOLS`; the
    rest, unittest's."""
    rest: list[str] = []
    label = None
    for argument in argv:
        if argument.startswith("--specless="):
            SPECLESS.add(argument.removeprefix("--specless="))
        elif argument.startswith("--pool="):
            label = argument.removeprefix("--pool=")
            POOLS[label] = []
        elif label is not None and not argument.startswith("-"):
            POOLS[label].append(argument)
        else:
            rest.append(argument)
    return rest


if __name__ == "__main__":
    unittest.main(argv=[sys.argv[0], *_arguments(sys.argv[1:])])
