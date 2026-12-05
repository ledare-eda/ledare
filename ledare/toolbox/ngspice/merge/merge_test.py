# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That the merge tool (preparation_merge) writes, for a stage's plan, the
bytes that the Python merging that it replaced wrote: the merged plan and
every request, whose bytes are the solver actions' keys, so that a byte of
difference would simulate every block again; and that it fails where the
Python failed, with its messages. The digests and messages are what the
Python wrote and said: the commit that added the tool ran this test on
both, comparing them byte for byte, for a stage planned in two batches,
whose plans and requests this stage's one plan and directory hold, so that
it merges to the same bytes. Where a message names a request, it names the
first in the directory that fails, as the batches' first did. A change
that means to write other bytes updates them, and reruns every
simulation. One has: the Python wrote each request that simulates with the
models that deal mismatch alone, and the tool merges those that share
their lines as it merges the others, since Monte Carlo samples share
sessions, which wrote one session of this stage's two such requests in
place of them and added it to the plan's sessions, its other bytes and
files the Python's."""

from __future__ import annotations

import hashlib
import json
import re
import subprocess
import tempfile
import unittest
from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path

from python.runfiles import runfiles

from ledare.runfiles import own_path
from ledare.sim import kernel, session_pb2
from ledare.spec import preparation_pb2

_TOOL = own_path("ledare/toolbox/ngspice/merge/preparation_merge")
_WRITE = kernel.OUTPUT + "/"
_END = ".endc\n.end\n"

# Shared lines with characters of two, three and four bytes before the
# shared offset, which counts characters.
_SHARED = "* bench µΩ – 電 𝄞\n.include models\n.save v(out)\n"
_OTHER = "* another structure\n.save v(out)\n"
_INIT = ["set ngbehavior=hsa", "set num_threads=1"]
_INIT_OTHER = ["set ngbehavior=hsa"]


def _tool() -> str:
    files = runfiles.Create()
    path = files.Rlocation(_TOOL) if files is not None else None
    if path is None:
        raise RuntimeError(f"cannot find the merge tool ({_TOOL}) in runfiles")
    return path


def _request(
    shared: str, own: str, outputs: int = 1, spiceinit: list[str] | None = None
) -> session_pb2.SessionRequest:
    writes = "".join(f"write {_WRITE}0_{n}.raw v(out)\n" for n in range(outputs))
    return session_pb2.SessionRequest(
        deck=shared + own + writes + _END,
        spiceinit=_INIT if spiceinit is None else spiceinit,
        outputs=[
            session_pb2.Output(name=f"0_{n}.raw", plot_prefix="operating point")
            for n in range(outputs)
        ],
    )


@dataclass
class _Case:
    """A stage's plan, and its requests, each with the length of its
    shared lines."""

    plan: preparation_pb2.Preparation
    requests: list[tuple[session_pb2.SessionRequest, int]]
    # Bytes to write in place of a request's own, by its digest.
    raw: dict[str, bytes] = field(default_factory=dict)
    # Files in the requests' output before merging, by name.
    existing: dict[str, bytes] = field(default_factory=dict)
    mismatch: bool = True

    def write(self, root: Path) -> tuple[Path, Path]:
        manifest = root / "planned.binpb"
        manifest.write_bytes(self.plan.SerializeToString(deterministic=True))
        directory = root / "requests"
        directory.mkdir()
        for request, _ in self.requests:
            digest = kernel.digest(request)
            (directory / f"{digest}.binpb").write_bytes(
                self.raw.get(digest, request.SerializeToString(deterministic=True))
            )
        if self.existing:
            (root / "out").mkdir()
            for name, payload in self.existing.items():
                (root / "out" / name).write_bytes(payload)
        return manifest, directory


def _session(
    request: session_pb2.SessionRequest, shared: int, mismatch: bool = False
) -> preparation_pb2.PreparedSession:
    return preparation_pb2.PreparedSession(
        digest=kernel.digest(request),
        seed=7 if mismatch else 0,
        commands=["op"],
        plot_prefixes=["operating point"],
        mismatch_models=mismatch,
        shared=shared,
        estimates=["resistor_mismatch"] if mismatch else [],
        added=["pnp"] if mismatch else [],
    )


def _invocation(
    id: str, *sessions: preparation_pb2.PreparedSession
) -> preparation_pb2.PreparedInvocation:
    return preparation_pb2.PreparedInvocation(id=id, sessions=sessions)


def _stage() -> _Case:
    """A stage whose merging takes every branch that the Python had (tests.rs
    pins a Monte Carlo session's deck): requests that share their
    lines, apart by their `.spiceinit`; requests alone, by their structure
    or as they share no lines; requests that simulate with the models that
    deal mismatch, alone or with the PDK's too; requests that earlier
    stages simulated, with either models; earlier stages' sessions;
    invocations out of order; a request in bytes that aren't its canonical
    encoding, and one already in the output."""
    shared = len(_SHARED)
    other = len(_OTHER)
    alike = [
        _request(_SHARED, f"alter vdd dc={value}\nop\n")
        for value in ("1.62", "1.8", "1.98")
    ]
    # Also simulated with the models that deal mismatch; two outputs; a
    # character of its own past the shared lines.
    both = _request(_SHARED, "alter vdd dc=1.7 ä\nop\nac dec 10 1 1e9\n", outputs=2)
    # The same lines, another `.spiceinit`.
    apart = [
        _request(_SHARED, f"alter vin dc={value}\nop\n", spiceinit=_INIT_OTHER)
        for value in ("0.4", "0.5")
    ]
    structure = _request(_OTHER, "alter vdd dc=1.8\nop\n")
    unshared = _request(_SHARED, "tran 1n 1u\n")
    dealt = _request(_SHARED, "setseed 7\nop\n")
    # Seen with the PDK's models: only to merge with the other models, or not
    # at all.
    seen = _request(_SHARED, "alter vdd dc=0.9\nop\n")
    seen_both = _request(_SHARED, "alter vdd dc=1.0\nop\n")
    # Seen with the models that deal mismatch, to merge with the PDK's: it
    # shares the session of `alike`.
    seen_dealt = _request(_SHARED, "alter vdd dc=1.1\nop\n")
    digests = {
        name: kernel.digest(request)
        for name, request in {
            "seen": seen,
            "seen_both": seen_both,
            "seen_dealt": seen_dealt,
        }.items()
    }
    # The earlier stages' sessions, the second as the Python dict that
    # merged the batches kept it: its last batch's value.
    earlier = [
        preparation_pb2.CombinedSession(digest="e" * 64, members=["1" * 64, "2" * 64]),
        preparation_pb2.CombinedSession(
            digest="d" * 64, members=["3" * 64, "4" * 64, "5" * 64]
        ),
    ]
    planned = preparation_pb2.Preparation(
        identity="block/sky130A/schematic",
        invocations=[
            _invocation(
                "test_supply/ss@125",
                _session(alike[2], shared),
                _session(both, shared),
                _session(both, shared, mismatch=True),
            ),
            _invocation("ä/unicode", _session(apart[0], shared)),
            _invocation("Z/upper", _session(structure, other), _session(unshared, 0)),
            _invocation(
                "test_supply/tt@27",
                _session(alike[0], shared),
                _session(alike[1], shared),
            ),
            _invocation("test_input/tt@27", _session(apart[1], shared)),
            _invocation("test_mc/0", _session(dealt, 0, mismatch=True)),
            _invocation(
                "test_seen/tt@27",
                _session(seen, shared),
                _session(seen_both, shared),
                _session(seen_both, shared, mismatch=True),
                _session(seen_dealt, shared, mismatch=True),
                _session(seen_dealt, shared),
            ),
        ],
        seen_requests=sorted([digests["seen"], digests["seen_both"], "1" * 64]),
        seen_mismatch_requests=[digests["seen_dealt"]],
        combined=earlier,
    )
    planned.invocations[0].state.type_name = "ledare.spec.Example"
    planned.invocations[0].state.payload = b"\x00\x01state"
    planned.invocations[0].stages = 2
    # A state that is set and empty.
    planned.invocations[1].state.SetInParent()
    planned.invocations[3].complete = True
    # Out of the order of its digest, fields that parse to `structure`.
    reordered = (
        session_pb2.SessionRequest(outputs=structure.outputs).SerializeToString()
        + session_pb2.SessionRequest(
            deck=structure.deck, spiceinit=structure.spiceinit
        ).SerializeToString()
    )
    return _Case(
        plan=planned,
        requests=[
            (alike[2], shared),
            (both, shared),
            (apart[0], shared),
            (structure, other),
            (unshared, 0),
            (alike[0], shared),
            (alike[1], shared),
            (apart[1], shared),
            (dealt, 0),
            (seen, shared),
            (seen_both, shared),
            (seen_dealt, shared),
        ],
        raw={kernel.digest(structure): reordered},
        existing={
            f"{kernel.digest(unshared)}.binpb": unshared.SerializeToString(
                deterministic=True
            )
        },
    )


@dataclass(frozen=True)
class _Outcome:
    """What a merge wrote, by its outputs' names, or why it failed, with
    "<root>" in place of the directory that it merged in."""

    files: dict[str, bytes]
    error: str = ""
    returncode: int = 0


def _written(root: Path) -> dict[str, bytes]:
    found = {"plan.binpb": (root / "plan.binpb").read_bytes()}
    for name in ("out", "mismatch"):
        if (root / name).exists():
            for path in sorted((root / name).iterdir()):
                found[f"{name}/{path.name}"] = path.read_bytes()
    return found


def _marked(root: Path) -> list[str]:
    """The plots' markers that a merge wrote, `<digest>/<name>`, sorted."""
    return sorted(
        str(path.relative_to(root / "plots"))
        for path in (root / "plots").rglob("*")
        if path.is_file()
    )


def _rust(case: _Case, root: Path) -> _Outcome:
    manifest, directory = case.write(root)
    completed = subprocess.run(
        [
            _tool(),
            f"--manifest={manifest}",
            f"--requests={directory}",
            f"--output={root / 'plan.binpb'}",
            f"--requests-output={root / 'out'}",
            *(
                [f"--mismatch-requests-output={root / 'mismatch'}"]
                if case.mismatch
                else []
            ),
            f"--plots-output={root / 'plots'}",
        ],
        capture_output=True,
        check=False,
    )
    if completed.returncode:
        return _Outcome(
            {},
            completed.stderr.decode().strip().replace(str(root), "<root>"),
            completed.returncode,
        )
    return _Outcome(_written(root))


# What the Python merging wrote for `_stage()`, but for the session of its
# requests with the models that deal mismatch: the plan's digest, and the
# requests' names, each its digest.
_PLAN = "2f728a1243072361240bb64d3f3c862bf8b29f13f009efb860b0697c8fc816bb"
_WRITTEN = [
    # The session of `both` and `seen_both`, which the Python wrote alone,
    # a2eb581e... and b7a019c8...
    "mismatch/22984cf53ed7baf6c53aab1752680a66323890e63e168a09f8ac7231cfa52aed",
    "mismatch/4cacedaef71482c5b89d75006f303a12d3a4e92036e6e83b5e4b044527a56bee",
    "out/07b59ad7d3b50fd232f203b589fea1846c1a84491a0adc1f1c795109d5f23ade",
    "out/2052bb1b038ead040af8b89c815ce3235d2f86a995b14233f2427929809be1ad",
    "out/b1b4effd108e3ee2c9106aacfc66b5c68c177dd4fc8b8f6f90bf894b4d676693",
    "out/b5f7fb4e1d7df4ff0679af916f931f3d0b4b0feaa4d547c81ef383d1168e6941",
]

# What the Python said where `_stage()`, changed so, can't merge.
_FAILURES = {
    "duplicate": "duplicate planning invocation ownership",
    "disagree": "sessions of "
    "418f4fd8cda53183984fbd54fe3b45c99736af8cbf9f633bd24760a1e9269c06 "
    "share different lines",
    "misnamed": "invalid simulation request identity <root>/requests/"
    "418f4fd8cda53183984fbd54fe3b45c99736af8cbf9f633bd24760a1e9269c06.binpb",
    "collision": "simulation request digest collision",
    "unplanned": "no planned session simulates <root>/requests/"
    "61083cde22bac83547d3373d1fbf76e6db491d65784fd9f76925ec2da38ffd0f.binpb",
    "undealt": "<root>/requests/"
    "4cacedaef71482c5b89d75006f303a12d3a4e92036e6e83b5e4b044527a56bee.binpb "
    "needs the models that deal mismatch",
    "unaligned": "a deck can't share its first 45 characters",
    "unended": "a deck that shares 46 characters isn't one",
    "unwritten": "a deck writes 1 outputs where its request names 2",
}


class MergeTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)

    def _merge(self, name: str, case: _Case) -> _Outcome:
        (self.root / name).mkdir()
        return _rust(case, self.root / name)

    def test_a_stage_merges_to_the_bytes_that_the_python_wrote(self) -> None:
        found = self._merge("stage", _stage())
        self.assertEqual(found.returncode, 0)
        self.assertEqual(found.error, "")
        # Each session's plots marked, by its digest and its outputs' names,
        # of either models; no text output.
        expected = sorted(
            f"{name.split('/')[1].removesuffix('.binpb')}/{output.name}"
            for name, payload in found.files.items()
            if name != "plan.binpb"
            for output in session_pb2.SessionRequest.FromString(payload).outputs
            if not output.text
        )
        self.assertTrue(expected)
        self.assertEqual(_marked(self.root / "stage"), sorted(set(expected)))
        plan = found.files.pop("plan.binpb")
        self.assertEqual(hashlib.sha256(plan).hexdigest(), _PLAN)
        self.assertEqual(sorted(found.files), [f"{name}.binpb" for name in _WRITTEN])
        for name, payload in found.files.items():
            self.assertEqual(
                name.rsplit("/", 1)[-1], f"{hashlib.sha256(payload).hexdigest()}.binpb"
            )
        # What the case means to reach: the earlier stages' two sessions, and
        # a session of five and one of two, and one of two with the models
        # that deal mismatch.
        merged = preparation_pb2.Preparation.FromString(plan)
        self.assertEqual(
            sorted(
                (len(session.members), session.mismatch_models)
                for session in merged.combined
            ),
            [(2, False), (2, False), (2, True), (3, False), (5, False)],
        )

    def test_a_standalone_request_simulated_with_both_models_is_a_session_of_each(
        self,
    ) -> None:
        """A standalone request's session is named by its digest and its
        models: one request that sessions simulate with the PDK's models
        and with the copy that deals mismatch is written to both output
        directories in one stage, and only to the mismatch directory when
        an earlier stage already handled the PDK copy, with each model
        set tracked in its own seen list."""
        request = session_pb2.SessionRequest(
            deck="* the same deck\n",
            outputs=[session_pb2.Output(name="0_0.raw", plot_prefix="operating point")],
        )
        digest = kernel.digest(request)

        def stage(
            name: str,
            previous: preparation_pb2.Preparation | None,
            models: dict[str, bool],
        ) -> tuple[preparation_pb2.Preparation, list[str], list[str]]:
            plan = preparation_pb2.Preparation(identity="pool")
            if previous is not None:
                plan.seen_requests.extend(previous.seen_requests)
                plan.seen_mismatch_requests.extend(previous.seen_mismatch_requests)
            for invocation_id, dealt in models.items():
                plan.invocations.add(id=invocation_id).sessions.add(
                    digest=digest,
                    commands=["op"],
                    plot_prefixes=["operating point"],
                    mismatch_models=dealt,
                )
            outcome = self._merge(name, _Case(plan=plan, requests=[(request, 0)]))
            self.assertEqual(outcome.returncode, 0)
            self.assertEqual(outcome.error, "")
            merged = preparation_pb2.Preparation.FromString(outcome.files["plan.binpb"])
            out = [
                Path(path).stem
                for path in sorted(outcome.files)
                if path.startswith("out/")
            ]
            mismatch = [
                Path(path).stem
                for path in sorted(outcome.files)
                if path.startswith("mismatch/")
            ]
            return merged, out, mismatch

        both, both_out, both_mismatch = stage(
            "standalone_both", None, {"pdk": False, "dealt": True}
        )
        self.assertEqual((both_out, both_mismatch), ([digest], [digest]))
        self.assertEqual(list(both.seen_requests), [digest])
        self.assertEqual(list(both.seen_mismatch_requests), [digest])
        self.assertEqual(
            [(i.id, i.sessions[0].mismatch_models) for i in both.invocations],
            [("dealt", True), ("pdk", False)],
        )

        first, first_out, first_mismatch = stage(
            "standalone_first", None, {"pdk": False}
        )
        self.assertEqual((first_out, first_mismatch), ([digest], []))
        self.assertEqual(list(first.seen_requests), [digest])
        self.assertEqual(list(first.seen_mismatch_requests), [])

        later, later_out, later_mismatch = stage(
            "standalone_later", first, {"pdk": False, "dealt": True}
        )
        self.assertEqual((later_out, later_mismatch), ([], [digest]))
        self.assertEqual(list(later.seen_requests), [digest])
        self.assertEqual(list(later.seen_mismatch_requests), [digest])

    def test_failures_are_the_pythons(self) -> None:
        def broken(change: Callable[[_Case], None]) -> _Case:
            case = _stage()
            change(case)
            return case

        def duplicate(case: _Case) -> None:
            case.plan.invocations.append(case.plan.invocations[0])

        def disagree(case: _Case) -> None:
            session = preparation_pb2.PreparedSession()
            session.CopyFrom(case.plan.invocations[0].sessions[0])
            session.shared += 1
            case.plan.invocations[3].sessions.append(session)

        def misnamed(case: _Case) -> None:
            request, _ = case.requests[0]
            case.raw[kernel.digest(request)] = b""

        def collision(case: _Case) -> None:
            request, _ = case.requests[3]
            case.existing[f"{kernel.digest(request)}.binpb"] = b"other"

        def unplanned(case: _Case) -> None:
            case.requests.append((_request(_OTHER, "op\n"), 0))

        def undealt(case: _Case) -> None:
            case.mismatch = False

        def unaligned(case: _Case) -> None:
            for invocation in case.plan.invocations:
                for session in invocation.sessions:
                    if session.shared == len(_SHARED):
                        session.shared -= 1

        def unended(case: _Case) -> None:
            for request, _ in case.requests:
                if request.deck.startswith(_SHARED) and "dc=1.8\n" in request.deck:
                    request.deck = request.deck.removesuffix(_END)
            # Its digest changed: plan it so.
            self._replan(case)

        def unwritten(case: _Case) -> None:
            for request, _ in case.requests:
                if "dc=1.62" in request.deck:
                    request.outputs.add(name="0_9.raw")
            self._replan(case)

        for change in (
            duplicate,
            disagree,
            misnamed,
            collision,
            unplanned,
            undealt,
            unaligned,
            unended,
            unwritten,
        ):
            with self.subTest(change.__name__):
                found = self._merge(change.__name__, broken(change))
                self.assertEqual(found.returncode, 1)
                self.assertEqual(found.error, _FAILURES[change.__name__])
                self.assertEqual(found.files, {})

    def test_an_output_name_that_isnt_a_files_is_refused_before_anything_is_written(
        self,
    ) -> None:
        # A plot's or a text's name that would lead out of the session's
        # directory or the markers': refused, no request nor marker written.
        for index, name in enumerate(
            ("../escape.raw", "/absolute.raw", "a/nested.raw", "..", "", "0_0.show/")
        ):
            with self.subTest(name=name):
                case = _stage()
                for request, _ in case.requests:
                    if "dc=1.62" in request.deck:
                        request.outputs[0].name = name
                self._replan(case)
                found = self._merge(f"named_{index}", case)
                self.assertRegex(
                    found.error,
                    rf"^invalid simulation output name {re.escape(json.dumps(name))} "
                    r"in <root>/requests/[0-9a-f]{64}\.binpb$",
                )
                self.assertEqual(found.files, {})
                self.assertEqual(_marked(self.root / f"named_{index}"), [])

    def test_a_flag_given_twice_fails(self) -> None:
        for flag in ("--manifest", "--mismatch-requests-output"):
            with self.subTest(flag=flag):
                completed = subprocess.run(
                    [_tool(), f"{flag}=a", f"{flag}=b"],
                    capture_output=True,
                    check=False,
                )
                self.assertEqual(completed.returncode, 1)
                self.assertEqual(
                    completed.stderr.decode().strip(), f"{flag} is given twice"
                )

    def _replan(self, case: _Case) -> None:
        """Names in `case`'s plan each request by its digest, whose
        contents a test changed (that of `alike`'s first and second)."""
        old = [kernel.digest(r) for r, _ in _stage().requests]
        new = [kernel.digest(r) for r, _ in case.requests]
        renamed = dict(zip(old, new))
        for invocation in case.plan.invocations:
            for session in invocation.sessions:
                session.digest = renamed.get(session.digest, session.digest)


if __name__ == "__main__":
    unittest.main()
