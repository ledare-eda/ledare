"""Check translated row claims against actual module geometry.

The plan and row placements supply attribution candidates only. Device identity
comes from recognised gates and source/drain nets; wells and taps are read from
the cell. No generated shape list certifies its own output.
"""

from collections import Counter
from collections.abc import Sequence

from ic.ledare.circuit import circuit_pb2, symmetry
from ic.ledare.layout import fingers, pinning, techniques
from ic.ledare.layout.cell import Cell, Pin
from ic.ledare.layout.geometry import Rect, Transform
from ic.ledare.layout.rows import attaching
from ic.ledare.layout.rows.composition import DrawnComposition, bodies, occurrences
from ic.ledare.layout.rows.plan import RowsError, Taps, Transistors, stacks
from ic.ledare.layout.tech import Tech


def check(
    tech: Tech,
    cell: Cell,
    package: circuit_pb2.Package,
    drawn: DrawnComposition,
    dummies: Sequence[circuit_pb2.Device] = (),
) -> list[str]:
    """Local reflection, unique attribution, body membership and tap service."""
    actual = Cell(cell.name)
    for shape in cell.shapes:
        actual.add(shape.layer, shape.rect, shape.net)
    for device in dummies:
        actual.dummy(device)
    try:
        found = fingers.fingers(actual, package)
    except fingers.FingerError as error:
        return error.problems
    module = next(m for m in package.modules if m.name == cell.name)
    devices = {
        d.name: d.mosfet
        for d in module.netlist.devices
        if d.WhichOneof("kind") == "mosfet"
    }
    try:
        bodies(drawn.plan, devices, complete=False)
    except RowsError as error:
        return [str(error)]
    body_of = {
        row._identity: region for region in drawn.plan.regions for row in region.members
    }
    correspondence = symmetry.pairs(module) | symmetry.mirrored(module)
    counts = occurrences(drawn.plan.placement)
    expected_stacks = stacks(drawn.plan.placement)
    if len(expected_stacks) != len(drawn.stacks) or any(
        f.stack is not s for f, s in zip(drawn.stacks, expected_stacks)
    ):
        return [
            "frame bindings must cover the plan's stacks exactly once, in placement order"
        ]
    for frame in drawn.stacks:
        rows = frame.stack.cell_rows()
        candidates = frame.local.rows
        if len(rows) != len(candidates) or any(
            c.row is not r for c, r in zip(candidates, rows)
        ):
            return [
                f"stack {frame.stack.name}: row bindings must cover the plan's rows exactly once, in order"
            ]
        if any(a.active.y0 < b.active.y1 for a, b in zip(candidates, candidates[1:])):
            return [
                f"stack {frame.stack.name}: actual row placements overlap or reverse the declared order"
            ]
        if frame.transform.rotation or frame.transform.mirror:
            return [f"stack {frame.stack.name}: only translated frames are supported"]
    candidates = [
        (frame, row, frame.transform.rect(row.active))
        for frame in drawn.stacks
        for row in frame.local.rows
    ]
    problems: list[str] = []
    assigned: dict[object, list[fingers.Finger]] = {
        r.row._identity: [] for _, r, _ in candidates
    }
    for finger in found:
        matches = [
            (frame, r)
            for frame, r, box in candidates
            if isinstance(r.row, Transistors) and box.contains(finger.channel)
        ]
        if len(matches) != 1:
            problems.append(
                f"{finger.device} finger at {finger.channel}: expected one row/frame binding, found {len(matches)}"
            )
        else:
            assigned[matches[0][1].row._identity].append(finger)
    actual_rows: dict[object, Rect] = {}
    well_of: dict[object, int | None] = {}
    wells = [s.rect for s in cell.shapes if s.layer == "nwell"]
    tap_shapes = [s for s in cell.shapes if s.layer == "tap"]
    # A resistor's intrinsic substrate contact belongs to that passive, not
    # to a transistor tap row. Derive its allowed extent from the schematic
    # drawing rules; connections.check verifies the actual passive geometry.
    passive_devices = {
        d.name: d
        for d in module.netlist.devices
        if d.WhichOneof("kind") in ("pdk_resistor", "pdk_capacitor")
    }
    passive_taps = []
    for f in drawn.passives:
        rebuilt = attaching.draw(
            tech,
            f.stack,
            passive_devices,
            tuple(a for a in drawn.plan.accesses if a.within is f.stack),
        )
        passive_taps.extend(
            s.transformed(p.transform).transformed(f.transform)
            for p in rebuilt.devices
            for s in p.intrinsic.shapes
            if s.layer == "tap"
        )
    for shape in tap_shapes:
        if any(
            p.net == shape.net and p.rect.contains(shape.rect) for p in passive_taps
        ):
            continue
        hits = [
            r
            for _, r, box in candidates
            if isinstance(r.row, Taps) and box.contains(shape.rect)
        ]
        if len(hits) != 1:
            problems.append(
                f"tap {shape.net} at {shape.rect}: expected one row/frame binding, found {len(hits)}"
            )
    for frame, candidate, box in candidates:
        row = candidate.row
        label = f"stack {frame.stack.name}, row {row.name or frame.stack.index(row)}"
        layer = "tap" if isinstance(row, Taps) else "diff"
        shapes = [s for s in cell.shapes if s.layer == layer and box.contains(s.rect)]
        if not shapes or Rect.bounding(s.rect for s in shapes) != box:
            problems.append(
                f"{label}: actual {layer} extent differs from its row placement"
            )
            continue
        actual_rows[row._identity] = Rect.bounding(s.rect for s in shapes)
        containing = [i for i, well in enumerate(wells) if well.contains(box)]
        touching = [i for i, well in enumerate(wells) if well.overlaps(box)]
        # RowPlacement.kind is generated metadata. The binding body declaration,
        # validated against the schematic above, determines the expected region.
        in_well = body_of[row._identity].kind == "well"
        if (in_well and (len(containing) != 1 or len(touching) != 1)) or (
            not in_well and touching
        ):
            problems.append(
                f"{label}: diffusion is not wholly in its declared body region"
            )
        well_of[row._identity] = containing[0] if len(containing) == 1 else None
        if isinstance(row, Taps):
            if any(s.net != row.net for s in shapes):
                problems.append(f"{label}: tap net differs from {row.net}")
            # A long piece of uncontacted tap is not tap coverage. Contact cuts
            # must extend across the served interval without gaps in their array.
            cut = tech.cut_between("tap", tech.conductors[0])
            contacts = [
                s.rect
                for s in cell.shapes
                if s.layer == cut.name and s.net == row.net and box.contains(s.rect)
            ]
            pitch = cut.size_nm + cut.space_nm
            xs = sorted({c.x0 for c in contacts})
            gaps = any(b - a > pitch for a, b in zip(xs, xs[1:]))
            if (
                gaps
                or not contacts
                or max(c.x0 for c in contacts) < box.x1 - pitch * 2
                or min(c.x1 for c in contacts) > box.x0 + pitch * 2
            ):
                problems.append(f"{label}: tap lacks distributed contacts")
            continue
        recognized = assigned[row._identity]
        wanted = Counter(row.left + (row.right or ()))
        expected = {
            n: k * devices[n].fingers * devices[n].multiplier // counts[n]
            for n, k in wanted.items()
        }
        got = dict(Counter(f.device for f in recognized if not f.dummy))
        if got != expected:
            problems.append(
                f"{label}: expected device fingers {expected}, recognised {got}"
            )
        if row.right is not None:
            image = dict(zip(row.left, reversed(row.right), strict=True))
            image.update({b: a for a, b in tuple(image.items())})
            if any(
                n in correspondence and correspondence[n] != mate
                for n, mate in image.items()
            ):
                problems.append(
                    f"{label}: local reflection differs from the schematic correspondence"
                )
            signatures = {
                (f.device, f.channel, f.source, f.direction)
                for f in recognized
                if not f.dummy
            }
            for f in recognized:
                if f.dummy:
                    continue
                x = frame.transform.x
                mirror = Rect(
                    2 * x - f.channel.x1,
                    f.channel.y0,
                    2 * x - f.channel.x0,
                    f.channel.y1,
                )
                side = {"left": "right", "right": "left"}.get(f.source or "", f.source)
                if (image.get(f.device), mirror, side, f.direction) not in signatures:
                    problems.append(
                        f"{label}: {f.device} at {f.channel} has no reflected schematic partner about x = {x / 1000:g} um"
                    )
                    break
    used_wells: set[int] = set()
    for region in drawn.plan.regions:
        if region.kind != "well":
            continue
        bindings = {well_of.get(r._identity) for r in region.members}
        if len(bindings) != 1 or None in bindings:
            problems.append("well region members do not occupy one actual local well")
        else:
            well = next(iter(bindings))
            assert well is not None
            if well in used_wells:
                problems.append("separate body regions occupy the same actual well")
            used_wells.add(well)
    # Even a bridge added after composition must not merge separate wells.
    for i in used_wells:
        if any(i != j and wells[i].touches(well) for j, well in enumerate(wells)):
            problems.append(
                "local well touches another well shape; shared wells need an explicit construction"
            )
    for service in drawn.plan.coverage:
        r = actual_rows.get(service.row._identity)
        if r is None:
            continue
        valid = False
        for tap in service.taps:
            t = actual_rows.get(tap._identity)
            if t is None or t.x0 > r.x0 or t.x1 < r.x1:
                continue
            rw, tw = well_of.get(service.row._identity), well_of.get(tap._identity)
            if rw != tw:
                continue
            path = Rect(r.x0, min(r.y0, t.cy), r.x1, max(r.y1, t.cy))
            if rw is None and any(well.overlaps(path) for well in wells):
                continue
            distance = max(abs(r.y0 - t.cy), abs(r.y1 - t.cy))
            if (
                not tech.rules.max_tap_distance_nm
                or distance <= tech.rules.max_tap_distance_nm
            ):
                valid = True
        if not valid:
            owner = next(f.stack.name for f, c, _ in candidates if c.row is service.row)
            problems.append(
                f"stack {owner}, row {service.row.name or 'unnamed'}: declared taps do not cover its full x projection within the tap distance and body region"
            )
    for frame in drawn.stacks:
        # Existing technique checkers work in each frame. Use actual shapes,
        # including neighbouring/added conductors, transformed into that frame.
        inverse = Transform(-frame.transform.x, -frame.transform.y)
        shapes = [s.transformed(inverse) for s in cell.shapes]
        local = frame.local
        pins: list[Pin] = []
        for pin in local.pins:
            pieces = [
                s.rect
                for s in shapes
                if s.layer == pin.layer
                and s.net == pin.net
                and s.rect.x0 <= pin.rect.x0
                and s.rect.x1 >= pin.rect.x1
                and s.rect.overlaps(local.bbox)
            ]
            if not pieces:
                problems.append(
                    f"stack {frame.stack.name}: missing column for {pin.net}"
                )
                continue
            box = Rect.bounding(pieces)
            pins.append(
                Pin(
                    pin.net,
                    pin.layer,
                    Rect(
                        pin.rect.x0,
                        max(box.y0, local.bbox.y0),
                        pin.rect.x1,
                        min(box.y1, local.bbox.y1),
                    ),
                )
            )
        checked = pinning.unplanned(tech, pins, shapes, local.bbox, frame.stack)
        checked += techniques.misplaced(shapes, local.bbox, frame.stack)
        checked += techniques.undummied(shapes, local.bbox, frame.stack, devices)
        checked += techniques.uncleared(shapes, local.bbox, frame.stack, devices)
        checked += techniques.unshielded(tech, shapes, local.bbox, frame.stack, devices)
        checked += techniques.unspaced(tech, shapes, local.bbox, frame.stack, devices)
        problems.extend(f"stack {frame.stack.name}: {problem}" for problem in checked)
    return problems
