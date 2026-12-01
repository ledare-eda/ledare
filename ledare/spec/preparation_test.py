# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests preparation.py's `merge`, the merge tool run on a stage's plan and
requests: a request that sessions simulate with the PDK's models and with
the copy that deals mismatch merged into the sessions of each, in its stage
or in a later one; and what the tool refuses, of its class and with its
status and words. What the tool writes is merge/merge_test.py's and its
crate's; `check_read_back` is sessions_test.py's and data_run_test.py's, as
a session simulated in process is held to it
(ledare/spec/measurements/framework/sessions.py)."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from ledare.sim import kernel, session_pb2
from ledare.spec import preparation, preparation_pb2


class MergeTest(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.request = session_pb2.SessionRequest(
            deck="* the same deck\n",
            outputs=[session_pb2.Output(name="0_0.raw", plot_prefix="operating point")],
        )
        self.digest = kernel.digest(self.request)

    def _stage(
        self,
        name: str,
        previous: preparation_pb2.Preparation | None,
        models: dict[str, bool],
        mismatch: bool = True,
    ) -> preparation_pb2.Preparation:
        """A stage of the request, `name`, after `previous`, of an
        invocation for each of `models`, whose session simulates it with the
        copy of the models that deals mismatch where true, merged with a
        directory of the sessions of each models, but of those that deal
        mismatch only where `mismatch`."""
        plan = preparation_pb2.Preparation(identity="pool")
        if previous is not None:
            plan.seen_requests.extend(previous.seen_requests)
            plan.seen_mismatch_requests.extend(previous.seen_mismatch_requests)
        for id, dealt in models.items():
            plan.invocations.add(id=id).sessions.add(
                digest=self.digest,
                commands=["op"],
                plot_prefixes=["operating point"],
                mismatch_models=dealt,
            )
        requests = self.root / f"{name}_requests"
        requests.mkdir()
        (requests / f"{self.digest}.binpb").write_bytes(
            self.request.SerializeToString(deterministic=True)
        )
        manifest = self.root / f"{name}.binpb"
        manifest.write_bytes(plan.SerializeToString(deterministic=True))
        return preparation.merge(
            manifest,
            requests,
            self.root / f"{name}_pdk",
            self.root / f"{name}_mismatch" if mismatch else None,
        )

    def _routed(self, name: str) -> tuple[list[str], list[str]]:
        return (
            [path.stem for path in (self.root / f"{name}_pdk").iterdir()],
            [path.stem for path in (self.root / f"{name}_mismatch").iterdir()],
        )

    def test_a_request_simulated_with_both_models_is_a_session_of_each(
        self,
    ) -> None:
        """A request's session is named by its digest and its models: one
        request that sessions simulate with the PDK's models and with the
        copy that deals mismatch is merged into each, in its stage or in a
        later one, each seen of its models."""
        both = self._stage("both", None, {"pdk": False, "dealt": True})
        self.assertEqual(self._routed("both"), ([self.digest], [self.digest]))
        self.assertEqual(list(both.seen_requests), [self.digest])
        self.assertEqual(list(both.seen_mismatch_requests), [self.digest])
        self.assertEqual(
            [(i.id, i.sessions[0].mismatch_models) for i in both.invocations],
            [("dealt", True), ("pdk", False)],
        )
        first = self._stage("first", None, {"pdk": False})
        self.assertEqual(self._routed("first"), ([self.digest], []))
        later = self._stage("later", first, {"pdk": False, "dealt": True})
        self.assertEqual(self._routed("later"), ([], [self.digest]))
        self.assertEqual(list(later.seen_requests), [self.digest])
        self.assertEqual(list(later.seen_mismatch_requests), [self.digest])

    def test_what_the_tool_refuses_is_a_value_error_of_its_words(self) -> None:
        """A request that sessions simulate with the copy of the models that
        deals mismatch, merged without a directory of those sessions; and a
        request that no planned session simulates: each a ValueError of the
        tool's status and its words."""
        with self.assertRaises(ValueError) as raised:
            self._stage("only", None, {"dealt": True}, mismatch=False)
        request = self.root / "only_requests" / f"{self.digest}.binpb"
        self.assertEqual(
            str(raised.exception),
            f"the merge tool exited with 1: {request} needs the models that deal "
            "mismatch",
        )
        stray = self.root / "stray.binpb"
        stray.write_bytes(
            preparation_pb2.Preparation(identity="pool").SerializeToString()
        )
        self._stage("both", None, {"pdk": False})
        with self.assertRaises(ValueError) as raised:
            preparation.merge(
                stray, self.root / "both_requests", self.root / "stray_pdk"
            )
        request = self.root / "both_requests" / f"{self.digest}.binpb"
        self.assertEqual(
            str(raised.exception),
            f"the merge tool exited with 1: no planned session simulates {request}",
        )


if __name__ == "__main__":
    unittest.main()
