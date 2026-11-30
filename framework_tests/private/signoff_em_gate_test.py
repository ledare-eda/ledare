# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""signoff_em_gate.py's tests: each check of step 7c's comparison held to
synthetic execution logs, build events and plans, and to modified copies
of them, each refusal by its words; and its own negative checks, which find
every modification, and which miss what a broken check would miss."""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from framework_tests.private import signoff_em_gate as gate
from framework_tests.private.signoff_em_gate import Build, Completed


def _varint(value: int) -> bytes:
    out = bytearray()
    while value >= 0x80:
        out.append((value & 0x7F) | 0x80)
        value >>= 7
    out.append(value)
    return bytes(out)


def _delimited(number: int, payload: bytes) -> bytes:
    return _varint(number << 3 | 2) + _varint(len(payload)) + payload


def _plan(identity: bytes, *invocations: bytes) -> bytes:
    """A plan's bytes: its identity, then its invocations, each its bytes."""
    return _delimited(1, identity) + b"".join(_delimited(2, i) for i in invocations)


def _spawn(mnemonic: str, cache_hit: bool) -> str:
    return json.dumps({"mnemonic": mnemonic, "cacheHit": cache_hit}, indent=1)


class LogTest(unittest.TestCase):
    def test_every_simulation_is_refused_cache_hits_too(self) -> None:
        """A log of one LedareSimulate that a cache served, and nothing
        else that ran, is refused, as is one of a LedareSimulate that ran;
        one of other spawns alone, served or run, isn't."""
        hit = _spawn("LedareSimulate", True) + "\n" + _spawn("LedarePlan", False)
        self.assertEqual(gate.simulations(hit), (1, 0))
        self.assertEqual(
            gate.simulated(hit),
            "the build's execution log holds 1 LedareSimulate (1 cache_hit, 0 "
            "executed); the gate's holds none: build the pools first, then run the "
            "comparison again",
        )
        ran = _spawn("LedareSimulate", False)
        self.assertEqual(gate.simulations(ran), (0, 1))
        self.assertIsNotNone(gate.simulated(ran))
        remote = json.dumps({"mnemonic": "LedareSimulate", "remoteCacheHit": True})
        self.assertEqual(gate.simulations(remote), (1, 0))
        other = _spawn("LedarePlan", True) + _spawn("Genrule", False)
        self.assertEqual(gate.simulations(other), (0, 0))
        self.assertIsNone(gate.simulated(other))
        self.assertIsNone(gate.simulated(""))


class OptionsTest(unittest.TestCase):
    def test_what_builds_nothing_or_is_the_comparisons_is_refused(self) -> None:
        """Options that build nothing, or that set what the comparison sets,
        are refused, each in the words; others pass."""
        refused = [
            "--nobuild",
            "--build=false",
            "--build_tests_only",
            "--check_up_to_date",
            "--execution_log_json_file=/tmp/x",
            "--execution_log_compact_file=/tmp/x",
            "--build_event_json_file=/tmp/x",
            "--output_groups=-default",
            "--remote_download_regex=.*",
            "--build_metadata=SIGNOFF_EM_COMPARISON=x",
        ]
        self.assertEqual(
            gate.refused_options([*refused, "--jobs=12", "--keep_going"]),
            [
                f"{option}: the comparison sets what it builds and logs, and builds it"
                for option in refused
            ],
        )


def _events(*events: dict[str, object]) -> str:
    return "\n".join(json.dumps(event) for event in events) + "\n"


def _canonical(*options: str) -> dict[str, object]:
    return {
        "id": {"structuredCommandLine": {"commandLineLabel": "canonical"}},
        "structuredCommandLine": {
            "commandLineLabel": "canonical",
            "sections": [
                {"sectionLabel": "command", "chunkList": {"chunk": ["build"]}},
                {
                    "sectionLabel": "command options",
                    "optionList": {
                        "option": [{"combinedForm": option} for option in options]
                    },
                },
            ],
        },
    }


_PREFIX = ["bazel-out", "k8-fastbuild", "bin"]


def _file(name: str) -> dict[str, object]:
    return {"name": name, "uri": f"file:///x/{name}", "pathPrefix": _PREFIX}


class EventsTest(unittest.TestCase):
    def events(self, *options: str, success: bool = True) -> str:
        """A build's events, of `options`, that completed the pool `//t:p`,
        its stages' files in two sets, one in the other, and its
        directories, and an aspect of it that failed, which counts for
        nothing."""
        return _events(
            {"id": {"started": {}}, "started": {"uuid": "u-1"}},
            {"id": {"structuredCommandLine": {"commandLineLabel": "original"}}},
            _canonical(*options),
            {
                "id": {"buildMetadata": {}},
                "buildMetadata": {"metadata": {"SIGNOFF_EM_COMPARISON": "n"}},
            },
            {
                "id": {"namedSet": {"id": "1"}},
                "namedSetOfFiles": {"files": [_file("t/p/stage_1.binpb")]},
            },
            {
                "id": {"namedSet": {"id": "0"}},
                "namedSetOfFiles": {
                    "files": [_file("t/p/stage_0.binpb")],
                    "fileSets": [{"id": "1"}],
                },
            },
            {
                "id": {
                    "targetCompleted": {
                        "label": "//t:p",
                        "aspect": "//a:a.bzl%a",
                    }
                },
                "completed": {"success": False},
            },
            {
                "id": {"targetCompleted": {"label": "@@//t:p"}},
                "completed": {
                    "success": success,
                    "outputGroup": [
                        {"name": "gate_artifacts", "fileSets": [{"id": "0"}]}
                    ],
                    "directoryOutput": [
                        {"name": "t/p/requests_0", "pathPrefix": _PREFIX}
                    ],
                },
            },
            {"id": {"buildFinished": {}}, "finished": {"overallSuccess": success}},
        )

    def test_a_builds_events(self) -> None:
        """The invocation, its canonical options, its metadata, each target
        that it completed, aspects apart, with its groups' files, of sets in
        sets, and its directories, each by its path in the execution root,
        and its success."""
        self.assertEqual(
            gate.build_of(self.events("--jobs=12")),
            Build(
                "u-1",
                ["--jobs=12"],
                {"SIGNOFF_EM_COMPARISON": "n"},
                {
                    "//t:p": Completed(
                        True,
                        {
                            "gate_artifacts": [
                                "bazel-out/k8-fastbuild/bin/t/p/stage_0.binpb",
                                "bazel-out/k8-fastbuild/bin/t/p/stage_1.binpb",
                            ]
                        },
                        ["bazel-out/k8-fastbuild/bin/t/p/requests_0"],
                    )
                },
                True,
            ),
        )
        with self.assertRaisesRegex(gate.Refused, "no started event"):
            gate.build_of(_events(_canonical()))

    def test_the_build_bound_to_its_log(self) -> None:
        """A build of the log's and the events' exact paths, of the
        comparison's metadata, that built: bound; one of another log, of two
        logs, of other events, of another nonce, of an option that builds
        nothing, or that failed: refused, in the words."""
        log, events = Path("/c/i/log.json"), Path("/c/i/events.json")
        own = [f"--execution_log_json_file={log}", f"--build_event_json_file={events}"]
        build = gate.build_of(self.events(*own))
        self.assertEqual(gate.unbound(build, log, events, "n"), [])
        other = gate.build_of(
            self.events("--execution_log_json_file=/c/old.json", own[1])
        )
        self.assertEqual(
            gate.unbound(other, log, events, "n"),
            [
                "invocation u-1 wrote the execution logs "
                "['--execution_log_json_file=/c/old.json'], not /c/i/log.json"
            ],
        )
        twice = gate.build_of(
            self.events(*own, "--execution_log_json_file=/c/old.json")
        )
        self.assertEqual(len(gate.unbound(twice, log, events, "n")), 1)
        elsewhere = gate.build_of(self.events(own[0], "--build_event_json_file=/c/e"))
        self.assertEqual(
            gate.unbound(elsewhere, log, events, "n"),
            ["invocation u-1 wrote the events ['--build_event_json_file=/c/e']"],
        )
        self.assertEqual(
            gate.unbound(build, log, events, "m"),
            [
                "invocation u-1 is of the metadata {'SIGNOFF_EM_COMPARISON': 'n'}, "
                "not the comparison's m"
            ],
        )
        # Another comparison's key: its own nonce under it, not this one's.
        self.assertEqual(
            gate.unbound(build, log, events, "n", key="SIGNOFF_SYMMETRY_COMPARISON"),
            [
                "invocation u-1 is of the metadata {'SIGNOFF_EM_COMPARISON': 'n'}, "
                "not the comparison's n"
            ],
        )
        for option in ("--nobuild", "--build=false", "--check_up_to_date"):
            nothing = gate.build_of(self.events(*own, option))
            self.assertEqual(
                gate.unbound(nothing, log, events, "n"),
                [f"invocation u-1 builds nothing: ['{option}']"],
            )
        failed = gate.build_of(self.events(*own, success=False))
        self.assertEqual(
            gate.unbound(failed, log, events, "n"), ["invocation u-1 failed"]
        )

    def test_every_target_built(self) -> None:
        """A target completed passes; one not completed, or failed,
        refused, in the words."""
        built = gate.build_of(self.events())
        self.assertEqual(gate.unbuilt(built, ["//t:p"]), [])
        self.assertEqual(
            gate.unbuilt(built, ["//t:p", "//t:q"]),
            ["//t:q: the build didn't complete it"],
        )
        failed = gate.build_of(self.events(success=False))
        self.assertEqual(
            gate.unbuilt(failed, ["//t:p"]), ["//t:p: the build failed it"]
        )


# A pool of one stage before its last: each stage's planner's plan and
# merged plan, and its eight directories.
_POOL = "o/p"
_PLANNED = [f"{_POOL}/stage_0_plan.binpb", f"{_POOL}/stage_1_plan.binpb"]
_MERGED = [f"{_POOL}/stage_0.binpb", f"{_POOL}/stage_1.binpb"]
_DIRECTORIES = [
    f"{_POOL}/{kind}_{stage}"
    for kind, stages in (
        ("requests", 2),
        ("mismatch_requests", 2),
        ("results", 1),
        ("mismatch_results", 1),
    )
    for stage in range(stages)
] + [f"{_POOL}/stage_{stage}_plan_requests" for stage in range(2)]


class StagesTest(unittest.TestCase):
    pool = _POOL
    planned = _PLANNED
    merged = _MERGED
    directories = _DIRECTORIES

    def done(
        self,
        planned: list[str] | None = None,
        merged: list[str] | None = None,
        directories: list[str] | None = None,
    ) -> Completed:
        return Completed(
            True,
            {
                "planner_artifacts": self.planned if planned is None else planned,
                "gate_artifacts": self.merged if merged is None else merged,
            },
            self.directories if directories is None else directories,
        )

    def test_a_pools_stages_and_directories_exactly(self) -> None:
        """A pool of one stage before its last: its planner's two plans and
        two merged ones, and its eight directories, pass; a plan of either,
        or a directory, missing or extra, refused, in the words, as a build
        that gives no planner's outputs is."""
        pool, wanted = self.pool, sorted(self.planned + self.merged)
        self.assertEqual(gate.unstaged("//t:p", 1, pool, self.done()), [])
        for planned, merged in (
            (self.planned[1:], self.merged),
            ([], self.merged),
            (self.planned, self.merged[:1]),
            (self.planned, [*self.merged, f"{pool}/stage_2.binpb"]),
        ):
            found = sorted(planned + merged)
            self.assertEqual(
                gate.unstaged("//t:p", 1, pool, self.done(planned, merged)),
                [f"//t:p: the build's stages {found}, not {wanted}"],
            )
        self.assertEqual(
            gate.unstaged(
                "//t:p",
                1,
                pool,
                self.done(directories=[*self.directories[1:], f"{pool}/results_1"]),
            ),
            [
                f"//t:p: the build's directories ['{pool}/results_1'] extra, "
                f"['{pool}/requests_0'] missing"
            ],
        )
        self.assertEqual(
            gate.unstaged(
                "//t:p", 1, pool, self.done(directories=self.directories[:-1])
            ),
            [
                "//t:p: the build's directories [] extra, "
                f"['{pool}/stage_1_plan_requests'] missing"
            ],
        )
        # A request in a directory of requests, the planner's or the merged
        # ones', passes; a plan of another directory is refused.
        requests = [
            f"{pool}/requests_1/d.binpb",
            f"{pool}/stage_0_plan_requests/d.binpb",
        ]
        self.assertEqual(
            gate.unstaged(
                "//t:p", 1, pool, self.done(merged=[*self.merged, *requests])
            ),
            [],
        )
        elsewhere = self.done(merged=[*self.merged, "o/q/stage_2.binpb"])
        self.assertEqual(
            gate.unstaged("//t:p", 1, pool, elsewhere),
            ["//t:p: the build's stages' files ['o/q/stage_2.binpb'] outside its own"],
        )

    def test_each_output_by_its_name_and_there(self) -> None:
        """Each plan and directory of the pool by its name, of its path that
        the build gives, requests inside them apart; its directories of
        results that the build gives no file of; and each path that isn't
        there, a file or a directory as each should be, named."""
        done = self.done(merged=[*self.merged, f"{self.pool}/requests_1/d.binpb"])
        outputs = gate.outputs_of(self.pool, done)
        self.assertEqual(
            outputs,
            {
                Path(path).name: path
                for path in [*self.planned, *self.merged, *self.directories]
            },
        )
        # A directory of results that the build gives no file of, empty, not
        # materialized; one of a file, or of requests, is.
        given = self.done(
            merged=[*self.merged, f"{self.pool}/requests_1/d.binpb"],
        )
        given.groups["default"] = [f"{self.pool}/results_0/r.binpb"]
        self.assertEqual(
            gate.unmaterialized(self.pool, given),
            {f"{self.pool}/mismatch_results_0"},
        )
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            (root / "f.binpb").write_bytes(b"")
            (root / "d").mkdir()
            self.assertEqual(gate.absent(root, ["f.binpb"], ["d"]), [])
            self.assertEqual(
                gate.absent(root, ["d", "g.binpb"], ["f.binpb", "e"]),
                [
                    "d: no file in the execution root",
                    "g.binpb: no file in the execution root",
                    "f.binpb: no directory in the execution root",
                    "e: no directory in the execution root",
                ],
            )


class PlansTest(unittest.TestCase):
    def test_wire_bytes_but_the_identity(self) -> None:
        """Two plans of other identities, the same; of an invocation that
        writes `complete = false` and one that omits it, different, as
        decoding would equate them; of its invocations in another order,
        different; each plan's identity kept."""
        invocation = _delimited(1, b"bench/0")
        self.assertEqual(
            gate.plan_difference(_plan(b"a", invocation), _plan(b"b", invocation)),
            (None, _delimited(1, b"a")),
        )
        written = _plan(b"a", invocation + b"\x18\x00")
        self.assertEqual(
            gate.plan_difference(written, _plan(b"a", invocation)),
            ("differs at its field 0 (1 and 1)", _delimited(1, b"a")),
        )
        other = _delimited(1, b"bench/1")
        self.assertEqual(
            gate.plan_difference(
                _plan(b"a", invocation, other), _plan(b"a", other, invocation)
            )[0],
            "differs at its field 0 (2 and 2)",
        )
        with self.assertRaisesRegex(gate.Refused, "past the message's end"):
            gate.fields(b"\x0a\x05ab")


class DirectoriesTest(unittest.TestCase):
    def test_a_file_of_each_name_the_same_bytes(self) -> None:
        with tempfile.TemporaryDirectory() as scratch:
            ours, theirs = Path(scratch) / "ours", Path(scratch) / "theirs"
            for directory in (ours, theirs):
                directory.mkdir()
                (directory / "a.binpb").write_bytes(b"a")
            self.assertEqual(gate.directory_difference(ours, theirs), (None, 1))
            (theirs / "b.binpb").write_bytes(b"b")
            self.assertEqual(
                gate.directory_difference(ours, theirs),
                ("files differ: [] extra, ['b.binpb'] missing", 0),
            )
            (ours / "b.binpb").write_bytes(b"c")
            self.assertEqual(
                gate.directory_difference(ours, theirs), ("b.binpb differs", 0)
            )
            # A directory that isn't there, against one or against an empty
            # one, either way.
            none, empty = Path(scratch) / "none", Path(scratch) / "empty"
            empty.mkdir()
            self.assertEqual(
                gate.directory_difference(none, theirs), (f"{none} is no directory", 0)
            )
            self.assertEqual(
                gate.directory_difference(empty, none), (f"{none} is no directory", 0)
            )
            self.assertEqual(
                gate.directory_difference(none, none), (f"{none} is no directory", 0)
            )


class SelfChecksTest(unittest.TestCase):
    def test_every_modification_is_found(self) -> None:
        """The gate's own negative checks, on a plan and a directory of
        requests, find every modification."""
        with tempfile.TemporaryDirectory() as scratch:
            requests = Path(scratch) / "requests"
            requests.mkdir()
            (requests / "d.binpb").write_bytes(b"\x0a\x01x")
            plan = _plan(b"pool", _delimited(1, b"bench/0") + b"\x18\x01")
            self.assertEqual(gate.self_checks(plan, requests, Path(scratch) / "s"), [])

    def test_what_a_broken_check_misses_is_named(self) -> None:
        """A comparison of plans that finds nothing, of directories that
        finds nothing, a check of what is there that finds everything, a log
        check that refuses nothing, and no request to modify, each named as
        missed."""
        with tempfile.TemporaryDirectory() as scratch:
            requests = Path(scratch) / "requests"
            requests.mkdir()
            (requests / "d.binpb").write_bytes(b"x")
            plan = _plan(b"pool", _delimited(1, b"bench/0"))
            with mock.patch.object(gate, "plan_difference", return_value=(None, b"")):
                missed = gate.self_checks(plan, requests, Path(scratch) / "a")
            self.assertEqual(
                missed,
                [
                    "complete = false written",
                    "a byte of field 2 changed",
                    "an unknown field",
                ],
            )
            with mock.patch.object(
                gate, "directory_difference", return_value=(None, 1)
            ):
                missed = gate.self_checks(plan, requests, Path(scratch) / "b")
            self.assertEqual(
                missed,
                [
                    "a request removed",
                    "a request added",
                    "a request's byte changed",
                    "a request directory deleted",
                    "deleted, not empty",
                ],
            )
            with mock.patch.object(gate, "absent", return_value=[]):
                missed = gate.self_checks(plan, requests, Path(scratch) / "e")
            self.assertEqual(missed, ["a deleted directory there"])
            with mock.patch.object(gate, "simulations", return_value=(0, 0)):
                missed = gate.self_checks(plan, requests, Path(scratch) / "c")
            self.assertEqual(
                missed,
                ["a LedareSimulate that a cache served", "a LedareSimulate that ran"],
            )
            empty = Path(scratch) / "empty"
            empty.mkdir()
            self.assertEqual(
                gate.self_checks(plan, empty, Path(scratch) / "d"),
                [f"{empty} holds no request to modify"],
            )


if __name__ == "__main__":
    unittest.main()
