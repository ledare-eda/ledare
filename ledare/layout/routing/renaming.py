# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Names reversed: for tests that a layout draws the same whatever its routing
objects are called. Ties in the metric solve's objective were once broken in
the names' order, which moved the StrongARM's outputs' steps when a column was
renamed.

`fingerprints` runs a caller's layout through the drawing program (`draw`)
twice via the shared lowering stand-in (`lower_stand_in.proxy`): once with its
graph's names and once with `--rename=reversed`, holding that both runs
intercepted lowering requests, that every forwarded request carried bijective,
strictly order-reversed `n<6+ digits>` routing tokens, and that both runs found
the same stated vias (`vias_found`), renamed."""

from __future__ import annotations

import re
import tempfile
from collections.abc import Callable
from pathlib import Path

from ledare.layout.routing import graph_pb2
from ledare.layout.routing.lowering import lower_stand_in, lowering_pb2

_RENAMED_TOKEN = re.compile(r"^n[0-9]{6,}$")
_UNHELD = "existing geometry"


def _is_reserved(name: str) -> bool:
    return name == "" or name.startswith("$") or name == _UNHELD


def _node_name(node: graph_pb2.Node) -> str:
    which = node.WhichOneof("kind")
    if which == "pin":
        return node.pin.name
    if which == "junction":
        return node.junction.name
    if which == "via":
        return node.via.name
    if which == "boundary":
        return node.boundary.name
    raise AssertionError("lowering request graph holds a node of no kind")


def _inner_request(
    message: lowering_pb2.LoweringRequest,
) -> lowering_pb2.Request:
    which = message.WhichOneof("request")
    if which == "first":
        return message.first
    if which == "drawing":
        return message.drawing.first
    if which == "room":
        return message.room.request
    if which == "needed_room":
        return message.needed_room
    raise AssertionError(f"lowering request has unset kind {which!r}")


def _routing_names(message: lowering_pb2.LoweringRequest) -> list[str]:
    """Every routing object name carried by ``message`` in a deterministic
    positional order matching `renaming_rust::routing_names` plus any
    `Drawing.native_rows.objects`."""
    req = _inner_request(message)
    graph = req.graph
    names: list[str] = [_node_name(n) for n in graph.nodes]
    names.extend(s.name for s in graph.segments)
    if req.HasField("objects"):
        names.extend(o.name for o in req.objects.objects)
    if req.HasField("placed") and req.placed.HasField("native_rows"):
        names.extend(o.name for o in req.placed.native_rows.objects)
    if message.WhichOneof("request") == "drawing" and message.drawing.HasField(
        "native_rows"
    ):
        names.extend(o.name for o in message.drawing.native_rows.objects)
    names.extend(c.name for c in graph.correspondences)
    names.extend(a.name for a in graph.accesses)
    names.extend(s.name for s in graph.spacings)
    names.extend(w.name for w in graph.widths)
    names.extend(m.name for m in graph.same_metals)
    for within in graph.withins:
        names.extend((within.name, within.item, within.object))
    for distance in graph.distances:
        names.extend((distance.name, distance.first, distance.second))
    for order in graph.orders:
        names.extend(order.items)
    return names


def _check_all_renamed(requests: list[lowering_pb2.LoweringRequest]) -> None:
    """Asserts that every intercepted request in the renamed run actually
    carried `n<6+ digits>` tokens across its non-reserved routing names."""
    for index, message in enumerate(requests):
        bad = [
            name
            for name in _routing_names(message)
            if not _is_reserved(name) and not _RENAMED_TOKEN.match(name)
        ]
        if bad:
            raise AssertionError(
                f"renamed lowering request #{index} kept unrenamed names: {bad[:5]}"
            )


def _observed_reversed_map(
    index: int,
    base_req: lowering_pb2.LoweringRequest,
    ren_req: lowering_pb2.LoweringRequest,
) -> dict[str, str]:
    """Verifies that ``ren_req`` renames ``base_req``'s non-reserved routing
    names via a consistent, bijective, strictly order-reversed `n<6+ digits>`
    mapping, returning the observed `original -> renamed` map."""
    if ren_req.WhichOneof("request") != base_req.WhichOneof("request"):
        raise AssertionError(
            f"renamed lowering #{index} kind {ren_req.WhichOneof('request')!r} "
            f"does not match baseline {base_req.WhichOneof('request')!r}"
        )
    base_names = _routing_names(base_req)
    ren_names = _routing_names(ren_req)
    if len(ren_names) != len(base_names):
        raise AssertionError(
            f"renamed lowering #{index} carried {len(ren_names)} routing names, "
            f"not {len(base_names)}"
        )
    forward: dict[str, str] = {}
    reverse: dict[str, str] = {}
    for orig, ren in zip(base_names, ren_names, strict=True):
        if _is_reserved(orig):
            if ren != orig:
                raise AssertionError(
                    f"renamed lowering #{index} rewrote reserved name {orig!r} to {ren!r}"
                )
            continue
        if not _RENAMED_TOKEN.match(ren):
            raise AssertionError(
                f"renamed lowering #{index} mapped {orig!r} to non-token {ren!r}"
            )
        prev = forward.get(orig)
        if prev is not None and prev != ren:
            raise AssertionError(
                f"renamed lowering #{index} mapped {orig!r} inconsistently "
                f"({prev!r} vs {ren!r})"
            )
        prev_orig = reverse.get(ren)
        if prev_orig is not None and prev_orig != orig:
            raise AssertionError(
                f"renamed lowering #{index} collided {orig!r} and {prev_orig!r} "
                f"onto {ren!r}"
            )
        forward[orig] = ren
        reverse[ren] = orig

    ordered = sorted(forward.items())
    for (orig_a, tok_a), (orig_b, tok_b) in zip(ordered, ordered[1:]):
        if not (tok_a > tok_b):
            raise AssertionError(
                f"renamed lowering #{index} did not reverse routing name order: "
                f"{orig_a!r} -> {tok_a!r}, {orig_b!r} -> {tok_b!r}"
            )
    return forward


def _check_request_pairs(
    base_requests: list[lowering_pb2.LoweringRequest],
    renamed_requests: list[lowering_pb2.LoweringRequest],
) -> None:
    """Asserts that both runs issued the same number of lowering requests and
    that every renamed request (including `First` returning `Decision`, `Room`,
    and `NeededRoom`, not only requests returning `Drawn`) reverses the
    baseline request's routing names bijectively."""
    if len(renamed_requests) != len(base_requests):
        raise AssertionError(
            f"the renamed run issued {len(renamed_requests)} lowering "
            f"request(s), not {len(base_requests)}"
        )
    for index, (base_req, ren_req) in enumerate(
        zip(base_requests, renamed_requests, strict=True)
    ):
        _observed_reversed_map(index, base_req, ren_req)


def _check_drawn_pairs(
    base_drawn: list[tuple[lowering_pb2.LoweringRequest, lowering_pb2.Result]],
    renamed_drawn: list[tuple[lowering_pb2.LoweringRequest, lowering_pb2.Result]],
) -> None:
    """Asserts that every renamed `Drawn` pair reverses the baseline's routing
    names bijectively and finds the exact same stated vias, renamed: a via that
    can't take a second cut draws the same whether it is named or not, so the
    fingerprints alone wouldn't show a name left behind."""
    if len(renamed_drawn) != len(base_drawn):
        raise AssertionError(
            f"the renamed run drew {len(renamed_drawn)} lowering(s), "
            f"not {len(base_drawn)}"
        )
    for index, ((base_req, base_res), (ren_req, ren_res)) in enumerate(
        zip(base_drawn, renamed_drawn, strict=True)
    ):
        forward = _observed_reversed_map(index, base_req, ren_req)
        expected_vias = sorted(
            forward.get(via, via) for via in base_res.drawn.vias_found
        )
        actual_vias = sorted(ren_res.drawn.vias_found)
        if actual_vias != expected_vias:
            raise AssertionError(
                f"the renamed lowering found {actual_vias} of the vias that "
                f"the statements name, not {expected_vias}"
            )


def fingerprints(
    draw: Callable[[Path], str],
    *,
    draw_bin: Path,
    proxy_bin: Path | None = None,
    real_lower: Path | None = None,
) -> tuple[str, str]:
    """The fingerprints of a layout drawn through ``draw`` (which invokes the
    wrapped `draw` binary passed to it and returns the drawn cell's
    fingerprint): once with its graph's names, and once with every routing
    name's order reversed through the shared lowering stand-in
    (`lower_stand_in.proxy(..., rename="reversed")`).

    Raises `AssertionError` if either run intercepts no lowering request, if
    any request in the renamed run lacks bijective order-reversed tokens, or if
    the renamed lowering finds other stated vias (`vias_found`) than the
    baseline, renamed."""
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        base_files = work / "base_runfiles"
        base_record = work / "base_recorded"
        lower_stand_in.proxy(
            base_files,
            base_record,
            proxy_bin=proxy_bin,
            real_lower=real_lower,
        )
        base_draw = lower_stand_in.wrap_draw(
            work / "draw_base", draw_bin=draw_bin, files=base_files
        )
        first = draw(base_draw)
        base_requests = lower_stand_in.recorded_requests(base_record)
        base_drawn = lower_stand_in.recorded_drawn(base_record)
        if not base_requests or not base_drawn:
            raise AssertionError(
                "stand-in intercepted no lowering requests for the baseline draw"
            )

        renamed_files = work / "renamed_runfiles"
        renamed_record = work / "renamed_recorded"
        lower_stand_in.proxy(
            renamed_files,
            renamed_record,
            rename="reversed",
            proxy_bin=proxy_bin,
            real_lower=real_lower,
        )
        renamed_draw = lower_stand_in.wrap_draw(
            work / "draw_renamed", draw_bin=draw_bin, files=renamed_files
        )
        renamed = draw(renamed_draw)
        renamed_requests = lower_stand_in.recorded_requests(renamed_record)
        renamed_drawn = lower_stand_in.recorded_drawn(renamed_record)
        if not renamed_requests or not renamed_drawn:
            raise AssertionError(
                "stand-in intercepted no lowering requests for the renamed draw"
            )

        _check_all_renamed(renamed_requests)
        _check_request_pairs(base_requests, renamed_requests)
        _check_drawn_pairs(base_drawn, renamed_drawn)

    return first, renamed
