"""What the lowering's request tests check of a lowering's arguments, for
routing/lowering's requests_test and the cases' (ledare/layout/stick/cases),
which lowers Ledare's cases on Stick: a lowering's arguments as `lower`
takes them (`Lowering`), the program's paths through its messages alone
(`ProgramChecks`), and the lowering's rows (`RowsOfChecks`). That a first
request's decision, built again field by field, draws what `lower` draws,
and that a lowering's report of its open choices stated back draws the
same, are the drawing's lowering cases' (draw/lowering_cases/
requests_tests.rs, decisions.rs, stated_tests.rs)."""

from __future__ import annotations

import dataclasses
import os
import subprocess
import unittest
from collections.abc import Mapping
from types import MappingProxyType

from python.runfiles import runfiles

from ledare.layout.cell import Pin, Shape
from ledare.layout.geometry import Rect, Transform
from ledare.layout.layout import Layout, NativeRows, Snapshot
from ledare.layout.routing import graph as core
from ledare.layout.routing import lowered
from ledare.layout.routing.lowered import objects_of
from ledare.layout.routing.lowering import Object, lowering_pb2, messages
from ledare.layout.routing.lowering.metric import Room
from ledare.layout.routing.lowering.request import Drawing, Request, RoomRequest
from ledare.layout.routing.lowering.results import Decision, Drawn


@dataclasses.dataclass(frozen=True)
class Lowering:
    """A lowering's arguments, as `lower` takes them."""

    snapshot: Snapshot
    graph: core.Graph
    pins: Mapping[str, Shape]
    objects: Mapping[str, Object] | None = None


def on(
    layout: Layout, native: NativeRows, graph: core.Graph, pins: Mapping[str, Shape]
) -> Lowering:
    """``graph`` lowered on ``layout``'s rows ``native`` at ``pins``."""
    return Lowering(layout.snapshot(), graph, pins, objects_of(native))


class ProgramChecks(unittest.TestCase):
    """The program's paths through its public messages alone: the :lower
    target, run as a process of its own. The tests that ran them are the
    drawing's lowering cases' now (paths_tests.rs, stick_requests_tests.rs);
    this stays for the recorder of the Stick cases' requests
    (//framework_tests:stick_paths_requests_record), which runs them on it,
    and goes with it in step 17."""

    def program(
        self, entry: str, request: Request | Drawing | RoomRequest
    ) -> Decision | Drawn | Room | None:
        """Ask the program, decoding its result or raising its failure."""
        files = runfiles.Create()
        assert files is not None
        program = files.Rlocation("_main/ledare/layout/routing/lowering/program/lower")
        assert program is not None
        message = lowering_pb2.LoweringRequest()
        getattr(message, entry).CopyFrom(messages.message_of(request))
        ran = subprocess.run(
            [program, "-", "-"],
            input=message.SerializeToString(),
            capture_output=True,
            env={**os.environ, **files.EnvVars()},
            timeout=60,
            check=False,
        )
        if ran.returncode:
            raise AssertionError(
                f"lower exited {ran.returncode}: {ran.stderr.decode()}"
            )
        result = lowering_pb2.Result.FromString(ran.stdout)
        match result.WhichOneof("result"):
            case "decision":
                return messages.decision_of_message(result.decision)
            case "drawn":
                return messages.drawn_of_message(result.drawn)
            case "room":
                return messages.room_of_message(result.room)
            case "no_room":
                return None
            case "failure":
                raise messages.error_of_message(result.failure)
            case other:
                raise AssertionError(f"lower returned {other}")

    def decided(self, given: Lowering) -> tuple[Decision, Drawn]:
        """Decide, place the rows at those gaps, then ask for the drawing."""
        request = lowered.request_of(
            given.snapshot, given.graph, given.pins, given.objects
        )
        decision = self.program("first", request)
        assert isinstance(decision, Decision)
        placed = given.snapshot.widened(decision.gaps, decision.apart)
        assert placed.native_rows is not None
        drawn = self.program(
            "drawing",
            Drawing(
                request,
                decision,
                lowered.rows_of(placed.native_rows),
                tuple(placed.shapes),
                placed.extent,
            ),
        )
        assert isinstance(drawn, Drawn)
        return decision, drawn


def parsed(native: NativeRows, name: str) -> tuple[str | None, str]:
    """The role and the net of the placement's object ``name`` as the
    graph's order parsed them from the name before the records
    (graph_order.rs's `places`): a row's bound, ``row.``; a box of one net's
    metal, ``metal.``, its net the name's last part; a rail or a contact's
    support, ``native.``, a rail's name ending in ``.rail``, its net its
    pin's."""
    if name.startswith("row."):
        return "bound", ""
    if name.startswith("metal."):
        return "metal", name.rsplit(".", 1)[1]
    if name.startswith("native."):
        pin = native.pins.get(name.removeprefix("native."))
        role = "rail" if name.endswith(".rail") else "support"
        return role, pin.net if pin is not None else ""
    return None, ""


def mutable_parts(value: object, path: str = "rows") -> list[str]:
    """Where ``value`` holds something that could change after the fact:
    every part of it a tuple, a frozenset, a read-only mapping, a frozen
    dataclass, one of the extension's frozen values (`Shape`, `Pin`,
    `Rect`, `Transform`) or a scalar, else its path."""
    if value is None or isinstance(value, (str, int, float, bool)):
        return []
    if isinstance(value, (Shape, Pin, Rect, Transform)):
        return []
    if isinstance(value, (tuple, frozenset)):
        return [
            w for i, v in enumerate(value) for w in mutable_parts(v, f"{path}[{i}]")
        ]
    if isinstance(value, MappingProxyType):
        return [
            w
            for k, v in value.items()
            for w in (
                *mutable_parts(k, f"{path} key"),
                *mutable_parts(v, f"{path}[{k!r}]"),
            )
        ]
    if dataclasses.is_dataclass(value) and not isinstance(value, type):
        if not getattr(value, "__dataclass_params__").frozen:
            return [path]
        return [
            w
            for f in dataclasses.fields(value)
            for w in mutable_parts(getattr(value, f.name), f"{path}.{f.name}")
        ]
    return [f"{path}: {type(value).__name__}"]


class RowsOfChecks(unittest.TestCase):
    """The lowering's rows (`lowered.rows_of`) on a stack of rows, on frames
    side by side, and on the frames, arrays, resistors and capacitors
    picture fixtures."""

    def natives(self) -> dict[str, NativeRows]:
        """The placements whose rows the checks read, by name."""
        raise NotImplementedError

    def test_the_rows_say_what_the_placement_says(self) -> None:
        # Every field that the lowering reads, as the placement holds it,
        # and what both say of the gaps and the frames.
        for name, native in self.natives().items():
            with self.subTest(fixture=name):
                rows = lowered.rows_of(native)
                self.assertEqual(
                    [
                        (r.name, r.offset, r.envelope, r.frame, r.clearance)
                        for r in rows.rows
                    ],
                    [
                        (r.declaration.name, r.offset, r.envelope, r.frame, r.clearance)
                        for r in native.rows
                    ],
                )
                for row, given in zip(rows.rows, native.rows, strict=True):
                    for contact, placed in zip(
                        (*row.contacts, row.rail),
                        (*given.contacts, given.rail),
                        strict=True,
                    ):
                        self.assertEqual(
                            None
                            if contact is None
                            else (
                                contact.name,
                                contact.shape,
                                contact.region,
                                contact.kind,
                                contact.up,
                                contact.matched,
                                contact.obstacle,
                            ),
                            None
                            if placed is None
                            else (
                                placed.name,
                                placed.shape,
                                placed.region,
                                placed.kind,
                                placed.up,
                                placed.matched,
                                placed.obstacle,
                            ),
                        )
                    self.assertEqual(row.obstacle, given.obstacle)
                self.assertEqual(
                    [
                        (f.name, f.rows, f.offset, f.envelope, f.extent, f.shapes)
                        for f in rows.frames
                    ],
                    [
                        (f.name, f.rows, f.offset, f.envelope, f.extent, f.shapes)
                        for f in native.frames
                    ],
                )
                for field in (
                    "pins",
                    "anchors",
                    "owners",
                    "edges",
                    "reaches",
                    "stepped",
                    "least",
                    "stated",
                    "frame_gaps",
                    "align",
                    "shapes",
                    "matched_groups",
                    "placed_channels",
                    "matched",
                    "free",
                    "frames_free",
                    "any_free",
                    "aligned",
                    "adjacent",
                ):
                    with self.subTest(field=field):
                        self.assertEqual(getattr(rows, field), getattr(native, field))

    def test_the_objects_are_records_with_the_roles_of_their_names(self) -> None:
        # Each of the placement's objects as a record: its bound, layers,
        # spaces of its own and row as the placement's maps give them, and
        # the role and the net that the graph's order read from its name
        # before the records (`parsed`), so that no object's key moves. No
        # fixture has a net whose name holds a dot, the one case where the
        # two differ, as the next test shows.
        roles: set[str | None] = set()
        for name, native in self.natives().items():
            with self.subTest(fixture=name):
                objects = lowered.rows_of(native).objects
                self.assertEqual(list(objects), list(native.objects))
                for key, o in objects.items():
                    self.assertEqual(
                        (o.rect, o.layers, o.spaces, o.row, o.role, o.net),
                        (
                            native.objects[key],
                            tuple(native.object_layers.get(key, ())),
                            native.object_spaces.get(key, {}),
                            native.anchors[key],
                            *parsed(native, key),
                        ),
                        key,
                    )
                    roles.add(o.role)
        # Every role, and none that the parse left out.
        self.assertEqual(roles, {"bound", "rail", "metal", "support"})

    def test_the_rows_hold_nothing_of_the_placements(self) -> None:
        # Every part of the rows is frozen, and no mapping is the
        # placement's: clearing the placement's, each made a plain dict,
        # changes none of the rows', the objects' layers and spaces of their
        # own, which their records hold, among them.
        cleared = (
            "pins",
            "objects",
            "object_layers",
            "object_spaces",
            "anchors",
            "owners",
            "edges",
        )
        held = ("pins", "objects", "anchors", "owners", "edges")
        filled: set[str] = set()
        for name, native in self.natives().items():
            with self.subTest(fixture=name):
                self.assertEqual(mutable_parts(lowered.rows_of(native)), [])
                given = dataclasses.replace(
                    native, **{f: dict(getattr(native, f)) for f in cleared}
                )
                filled |= {f for f in cleared if getattr(given, f)}
                rows = lowered.rows_of(given)
                before = {f: dict(getattr(rows, f)) for f in held}
                for f in cleared:
                    mapping = getattr(given, f)
                    assert isinstance(mapping, dict)
                    mapping.clear()
                self.assertEqual({f: dict(getattr(rows, f)) for f in held}, before)
        # Each mapping has something to clear in some fixture.
        self.assertEqual(filled, set(cleared))
