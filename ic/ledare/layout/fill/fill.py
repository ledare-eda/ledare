"""Each block's own dummy fill, from its PDK's generator, and the marks that
keep a chip's fill off the block once it is filled
(proposals/done/block_fill.md; decisions/layout_library.md, "A block carries
its own fill, ...").

The PDK's generator (`Verification.fill`: a KLayout script, GF180MCU's
fill_all.rb, or a Magic fill style, SKY130's wafflefill, as Ledare runs it)
fills the block's cell on the PDK's own lattice, keeping out of the
exclusions that the block states (fill_exclusion.py), and the cell's box
then gets the PDK's marks, which the PDK's fill, run over a chip or a
parent, keeps out of. While the generator runs, each fill layer's `block`
is drawn where the block's fill may not go, never in the layout: as a ring
inside the box, so that whatever stands outside it, a parent's or a
neighbour's shapes or the areas that they keep fill out of, is as far
from the block's fill as the generator keeps its fill from any of them;
and over the whole box on a layer that the block leaves open
(`Layout.leave_open`), which gets no mark either. Where the PDK asks for
it (`Fill.mirrored`), a block whose schematic declares mirror images gets
fill that is its own image across its axis, x = 0: the fill of the side
left of the axis, mirrored, over the band that its box spans on both
sides, and the generator's own beyond it. One whose drawing is also its
own image top to bottom, as its picture declares as a whole (mirror_y or
half_turn without `within`), gets fill that is its own image across its
box's middle row too, and so half a turn about where they meet: the fill
of the quarter below the row, mirrored into the others, and beyond the
band the generator's own below the row, mirrored above it. The generator
fills that part with the images of the rest standing beside it, so that
its squares, mirrored, keep its spaces from what stands there. The images
add exclusion, but never hide a boundary that a rule measures from either
side (`FillLayer.boundaries`): where an image's union with the shapes, or
with another image, takes a boundary inside it, around which the
generator keeps nothing, the fill blocks that boundary's ring.

A block that places blocks fills each of them first, as each fills itself,
bottom up, and then its own area around them, keeping out of their marks;
it then strips the marks that its PDK's layer table doesn't define
(`stripped`), as a chip's fill does, so that no foundry sees them. What it
adds to a cell is in a cell of its own, the cell's name with `_fill`,
placed at the origin: the squares and the marks. The rest of the GDS is as
drawn.
"""

from __future__ import annotations

import re
from collections.abc import Callable, Iterable, Mapping
from dataclasses import dataclass
from pathlib import Path

import gdstk

from ic.ledare.circuit import circuit_pb2, symmetry
from ic.ledare.layout import cell_pb2, eda
from ic.ledare.layout import gds as gds_lib
from ic.ledare.layout.fill import fill_cells
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2
from ic.ledare.pdk.pdk import Pdk

# What a cell's fill cell is named after it.
SUFFIX = fill_cells.SUFFIX
# How far beyond a block's box the generator's frame reaches, in nm: past
# the spaces that it keeps from what stands outside.
_MARGIN_NM = 40000

# A polygon as integer nanometres: its GDS layer and datatype and its
# points, by which a generator's output is told from what it read.
_Key = tuple[int, int, tuple[tuple[int, int], ...]]
# A rectangle in nanometres: x0, y0, x1, y1.
_Box = tuple[int, int, int, int]


@dataclass(frozen=True)
class Tools:
    """The tools that run the PDKs' generators."""

    # KLayout's strmrun, which runs a KLayout fill script.
    klayout: Path
    magic: Path


@dataclass(frozen=True)
class Plan:
    """How a block's cell is filled: the layers that it leaves open, and
    whether its fill is mirrored across its axis, and across its middle
    row too."""

    open: frozenset[str] = frozenset()
    mirrored: bool = False
    across_middle: bool = False


class FillError(RuntimeError):
    """The PDK has no fill generator, a block leaves open part of what a
    mark keeps, or the generator failed."""


def plans(
    library: cell_pb2.Library, package: circuit_pb2.Package, pdk: Pdk
) -> dict[str, Plan]:
    """The plan of each block in a layout's cells, `library`, of the
    schematic `package`: the top cell's and those of the blocks that it
    places, at whatever depth, but cells drawn elsewhere (an external GDS,
    which is no block of Ledare's and is filled as part of the cell that
    places it)."""
    external = {c.name for c in library.cells if c.HasField("external_gds")}
    placed = {
        p.cell
        for c in library.cells
        if not c.HasField("external_gds")
        for p in c.geometry.placements
        if p.cell not in external
    }
    modules = {m.name: m for m in package.modules}
    mirrored = pdk.descriptor.verification.fill.mirrored
    found: dict[str, Plan] = {}
    for cell in library.cells:
        if cell.name not in placed and cell.name != library.top:
            continue
        module = modules.get(cell.name)
        declares = (
            module is not None
            and module.WhichOneof("body") == "netlist"
            and bool(symmetry.pairs(module) or symmetry.mirrored(module))
        )
        found[cell.name] = Plan(
            open=frozenset(
                layer for s in cell.geometry.open_layers for layer in s.layers
            ),
            mirrored=mirrored and declares,
            across_middle=mirrored and declares and cell.geometry.top_to_bottom,
        )
    return found


def fill(
    drawn: Path,
    out: Path,
    pdk: Pdk,
    tools: Tools,
    planned: Mapping[str, Plan],
    workdir: Path,
) -> None:
    """Writes `drawn`, a block's GDS as its layout drew it, to `out` with
    each block's fill and marks, as `planned` (`plans`) says, the blocks
    that it places bottom up and then its top cell; and the marks that are
    `stripped` taken off every cell but the top's (see the module's
    docstring)."""
    spec = pdk.descriptor.verification.fill
    if not spec.HasField("klayout") and not spec.HasField("magic"):
        raise FillError(f"{pdk.name}'s descriptor names no fill generator")
    library = gdstk.read_gds(str(drawn), unit=gds_lib.UNIT)
    tops = library.top_level()
    top = tops[0] if len(tops) == 1 else None
    if not isinstance(top, gdstk.Cell):
        raise FillError(f"{drawn} must have one top cell")
    workdir.mkdir(parents=True, exist_ok=True)
    tech = _magic_tech(pdk, spec, workdir) if spec.HasField("magic") else ""
    holders: list[gdstk.Cell] = []
    for k, cell in enumerate(_bottom_up(top, set(planned) - {top.name})):
        plan = planned.get(cell.name, Plan())
        marks = _marks(spec, plan, cell.name)
        holder = gdstk.Cell(cell.name + SUFFIX)
        box = cell.bounding_box()
        if box is not None:
            (x0, y0), (x1, y1) = box
            nm = (
                round(x0 * 1000),
                round(y0 * 1000),
                round(x1 * 1000),
                round(y1 * 1000),
            )
            run = _Run(cell, nm, plan, pdk, spec, tools, tech)
            holder.add(*(_polygon(key) for key in sorted(run.filled(workdir / str(k)))))
            for mark in marks:
                holder.add(
                    gdstk.rectangle(
                        (x0, y0),
                        (x1, y1),
                        layer=mark.gds.layer,
                        datatype=mark.gds.datatype,
                    )
                )
        library.add(holder)
        cell.add(gdstk.Reference(holder))
        holders.append(holder)
    stripped = {(m.gds.layer, m.gds.datatype) for m in spec.marks if m.stripped}
    for holder in holders[:-1]:
        holder.remove(
            *(p for p in holder.polygons if (p.layer, p.datatype) in stripped)
        )
    library.write_gds(str(out), timestamp=gds_lib.TIMESTAMP)


def _marks(spec: pdk_pb2.Fill, plan: Plan, name: str) -> list[pdk_pb2.FillMark]:
    """The marks of a block's box: each but those of what it leaves open.
    A FillError if it leaves open part of what one mark keeps, which then
    can't be marked."""
    found: list[pdk_pb2.FillMark] = []
    for mark in spec.marks:
        keeps = set(mark.keeps)
        if keeps & plan.open and not keeps <= plan.open:
            raise FillError(
                f"{name} leaves {', '.join(sorted(keeps & plan.open))} open but "
                f"not {', '.join(sorted(keeps - plan.open))}, which {mark.name} "
                "keeps the fill out of with it: leave all of them open, or none"
            )
        if not keeps & plan.open:
            found.append(mark)
    return found


def _magic_tech(pdk: Pdk, spec: pdk_pb2.Fill, workdir: Path) -> str:
    """A copy of the PDK's Magic tech file in `workdir` whose fill style's
    output layers keep only `spec.magic.passes`, if it names any, and whose
    obstructions take the types of `spec.magic.keep_outs` besides theirs;
    the copy's path."""
    lines = (pdk_lib.root(pdk) / spec.magic.tech).read_text().splitlines()
    name = spec.magic.style.split("(", 1)[0]
    start = next(
        (k for k, line in enumerate(lines) if re.match(rf"^\s*style\s+{name}\b", line)),
        None,
    )
    if start is None:
        raise FillError(f"{spec.magic.tech} has no style {name}")
    end = next(
        (
            k
            for k in range(start + 1, len(lines))
            if re.match(r"^\s*(style\s|end\b)", lines[k])
        ),
        len(lines),
    )
    section = lines[start + 1 : end]
    # The passes: the templayers that place slots.
    passes: set[str] = set()
    current: str | None = None
    for line in section:
        words = line.split()
        if words[:1] == ["templayer"] and len(words) >= 2:
            current = words[1]
        elif words[:1] in (["layer"], ["variants"]):
            current = None
        elif words[:1] == ["slots"] and current is not None:
            passes.add(current)
    keep = set(spec.magic.passes)
    if keep - passes:
        raise FillError(
            f"{spec.magic.tech}'s {spec.magic.style} has no fill pass "
            f"{', '.join(sorted(keep - passes))}"
        )
    extra = {k.type: list(k.also) for k in spec.magic.keep_outs}
    out: list[str] = []
    output = False
    for line in section:
        words = line.split()
        if words[:1] == ["templayer"]:
            output = False
        elif words[:1] == ["layer"]:
            output = True
        if output and keep and len(words) >= 2:
            if words[0] == "layer" and len(words) >= 3:
                kept = [s for s in words[2].split(",") if s not in passes or s in keep]
                line = f" layer {words[1]} {','.join(kept) or 'ledare_none'}"
            elif words[0] == "or":
                kept = [s for s in words[1].split(",") if s not in passes or s in keep]
                line = f" or {','.join(kept)}" if kept else "#" + line
        elif not output and extra:
            at = {"templayer": 2, "or": 1}.get(words[0] if words else "")
            if at is not None and len(words) > at:
                types = words[at].split(",")
                added = [
                    t for typ in types for t in extra.get(typ, []) if t not in types
                ]
                if added:
                    line = line.rstrip() + "," + ",".join(dict.fromkeys(added))
        out.append(line)
    text = [*lines[: start + 1], " templayer ledare_none", *out, *lines[end:]]
    path = workdir / Path(spec.magic.tech).name
    path.write_text("\n".join(text) + "\n")
    return str(path)


def _bottom_up(top: gdstk.Cell, blocks: set[str]) -> list[gdstk.Cell]:
    """The cells of `blocks` under `top`, deepest first, those of a depth by
    name, and then `top`: each cell's blocks come before it."""
    depth: dict[str, int] = {}
    found: dict[str, gdstk.Cell] = {}

    def visit(cell: gdstk.Cell, level: int) -> None:
        for reference in cell.references:
            child = reference.cell
            if not isinstance(child, gdstk.Cell):
                continue
            if child.name in blocks and depth.get(child.name, -1) < level + 1:
                depth[child.name] = level + 1
                found[child.name] = child
            visit(child, level + 1)

    visit(top, 0)
    order = sorted(found, key=lambda name: (-depth[name], name))
    return [found[name] for name in order] + [top]


def _canonical(points: list[tuple[int, int]]) -> tuple[tuple[int, int], ...]:
    """`points`, a polygon's, from its lowest-left point and turning
    anticlockwise, so that a polygon gives the same points whichever tool
    wrote it."""
    k = points.index(min(points))
    turned = points[k:] + points[:k]
    area = sum(
        x0 * y1 - x1 * y0
        for (x0, y0), (x1, y1) in zip(turned, turned[1:] + turned[:1], strict=True)
    )
    if area < 0:
        turned = turned[:1] + turned[:0:-1]
    return tuple(turned)


def _keys(polygons: Iterable[gdstk.Polygon], layers: set[tuple[int, int]]) -> set[_Key]:
    """The polygons on `layers`, as integer nanometres."""
    return {
        (
            p.layer,
            p.datatype,
            _canonical([(round(x * 1000), round(y * 1000)) for x, y in p.points]),
        )
        for p in polygons
        if (p.layer, p.datatype) in layers
    }


def _image(key: _Key, middle: int, *, x: bool, y: bool) -> _Key:
    """`key`'s polygon mirrored across x = 0 (`x`) and across the row at
    half `middle` nm (`y`)."""
    layer, datatype, points = key
    return (
        layer,
        datatype,
        _canonical([(-px if x else px, middle - py if y else py) for px, py in points]),
    )


def _flipped(polygon: gdstk.Polygon, middle: int, *, x: bool, y: bool) -> gdstk.Polygon:
    """`polygon` mirrored across x = 0 (`x`) and across the row at half
    `middle` nm (`y`)."""
    image = polygon.copy()
    if x:
        image.mirror((0, 0), (0, 1))
    if y:
        image.mirror((0, middle / 2000), (1, middle / 2000))
    return image


def _gap(layer: pdk_pb2.FillLayer) -> int:
    """How far a mirrored fill's squares keep from the axis and the middle
    row on `layer`: half the generator's space between squares, rounded
    up."""
    return -(-layer.space_nm // 2)


def _ring(
    polygons: list[gdstk.Polygon], boundary: pdk_pb2.FillBoundary
) -> list[gdstk.Polygon]:
    """What stands within `boundary`'s figures of the boundary of
    `polygons`, merged: outside it by `outside_nm`, inside it by
    `inside_nm`, with the square corners that a generator's sizing gives."""
    grown = gdstk.offset(
        polygons, boundary.outside_nm / 1000, join="miter", use_union=True
    )
    shrunk = gdstk.offset(
        polygons, -boundary.inside_nm / 1000, join="miter", use_union=True
    )
    return gdstk.boolean(grown, shrunk, "not")


def _hidden_rings(
    spec: pdk_pb2.Fill,
    shapes: list[gdstk.Polygon],
    images: list[gdstk.Polygon],
    middle: int,
    across_middle: bool,
) -> list[gdstk.Polygon]:
    """What a mirrored fill blocks, on each fill layer's `block`, while the
    generator fills its part with a cell's `shapes` and their `images`
    beside it, mirrored across the axis, and where `across_middle` across
    the middle row too, at half `middle` nm. Of a boundary that a rule
    measures from either side (`FillLayer.boundaries`), the generator,
    which reads the shapes and the images as one merged region, keeps only
    the ring of their union: this is what it misses of the rings of the
    layer's merged region and of each of its images, mirrored one way,
    where the union takes them inside it. The images are of the merged
    region, not of the shapes one by one, so that a seam between two shapes
    that touch is no boundary."""
    found: list[gdstk.Polygon] = []
    flips = [(True, False)] + ([(False, True), (True, True)] if across_middle else [])
    for layer in spec.layers:
        for boundary in layer.boundaries:
            key = (boundary.gds.layer, boundary.gds.datatype)
            drawn = [p for p in shapes if (p.layer, p.datatype) == key]
            if not drawn:
                continue
            region = gdstk.boolean(drawn, [], "or")
            groups = [region]
            for x, y in flips:
                mirrored = [
                    _flipped(p, middle, x=x, y=y)
                    for p in region
                    if (not x or p.bounding_box()[1][0] > 0)
                    and (not y or p.bounding_box()[1][1] * 2000 > middle)
                ]
                if mirrored:
                    groups.append(mirrored)
            if len(groups) < 2:
                continue
            read = [*drawn, *(p for p in images if (p.layer, p.datatype) == key)]
            found += gdstk.boolean(
                [ring for group in groups for ring in _ring(group, boundary)],
                _ring(read, boundary),
                "not",
                layer=layer.block.layer,
                datatype=layer.block.datatype,
            )
    return found


def _polygon(key: _Key) -> gdstk.Polygon:
    layer, datatype, points = key
    return gdstk.Polygon(
        [(x / 1000, y / 1000) for x, y in points], layer=layer, datatype=datatype
    )


def _outside(frame: _Box, allowed: _Box | None) -> list[_Box]:
    """`frame` less `allowed`, as up to four rectangles."""
    if allowed is None or allowed[0] >= allowed[2] or allowed[1] >= allowed[3]:
        return [frame]
    fx0, fy0, fx1, fy1 = frame
    ax0, ay0, ax1, ay1 = allowed
    return [
        (fx0, fy0, fx1, ay0),
        (fx0, ay1, fx1, fy1),
        (fx0, ay0, ax0, ay1),
        (ax1, ay0, fx1, ay1),
    ]


def _flat_polygons(cell: gdstk.Cell) -> list[gdstk.Polygon]:
    """Every polygon under `cell`, where it lands."""
    return cell.get_polygons(apply_repetitions=True, include_paths=True)


@dataclass(frozen=True)
class _Run:
    """The fill of one block's cell, `cell`, whose box is `box`."""

    cell: gdstk.Cell
    box: _Box
    plan: Plan
    pdk: Pdk
    spec: pdk_pb2.Fill
    tools: Tools
    tech: str

    def filled(self, workdir: Path) -> set[_Key]:
        """The block's own fill, as its plan says (see the module's
        docstring)."""
        x0, y0, x1, y1 = self.box
        plan = self.plan

        def whole(f: pdk_pb2.FillLayer) -> _Box:
            return (x0 + f.edge_nm, y0 + f.edge_nm, x1 - f.edge_nm, y1 - f.edge_nm)

        if not plan.mirrored:
            return self._generated(workdir, whole, [])
        # A part left of the axis, and below the middle row where the fill
        # is mirrored across it too, with the images of the other parts
        # standing there, so that its squares, mirrored into them, keep the
        # generator's spaces from what stands there; and mirrored. Each
        # square keeps half the generator's space between squares from the
        # axis and the row, so a square and its image keep all of it.
        half = min(-x0, x1)
        middle = y0 + y1  # twice the middle row's height
        flat = self.cell.copy(self.cell.name + "_flat").flatten()
        images: list[gdstk.Polygon] = []
        for polygon in flat.polygons:
            (_, _), (px1, py1) = polygon.bounding_box()
            right, above = px1 > 0, plan.across_middle and py1 * 2000 > middle
            if right:
                images.append(_flipped(polygon, middle, x=True, y=False))
            if above:
                images.append(_flipped(polygon, middle, x=False, y=True))
            if right and above:
                images.append(_flipped(polygon, middle, x=True, y=True))
        images += _hidden_rings(
            self.spec, flat.polygons, images, middle, plan.across_middle
        )
        rows = (False, True) if plan.across_middle else (False,)

        def top(f: pdk_pb2.FillLayer) -> int:
            return middle // 2 - _gap(f) if plan.across_middle else y1 - f.edge_nm

        def left(f: pdk_pb2.FillLayer) -> _Box:
            return (max(x0, -half) + f.edge_nm, y0 + f.edge_nm, -_gap(f), top(f))

        def lower(f: pdk_pb2.FillLayer) -> _Box:
            return (x0 + f.edge_nm, y0 + f.edge_nm, x1 - f.edge_nm, top(f))

        band: set[_Key] = set()
        if half > 0:
            part = self._generated(workdir / "band", left, images)
            band = {
                _image(key, middle, x=x, y=y)
                for key in part
                for x in (False, True)
                for y in rows
            }
        if -x0 == x1:
            return band
        # Beyond the band, the generator's own, around the band's squares,
        # below the middle row and mirrored across it where the plan says.
        beyond = self._generated(
            workdir / "beyond",
            lower,
            [*(_polygon(key) for key in sorted(band)), *images],
            exclude=(-half, y0, half, y1) if half > 0 else None,
        )
        return band | {
            _image(key, middle, x=False, y=y) for key in beyond for y in rows
        }

    def _generated(
        self,
        workdir: Path,
        allowed: Callable[[pdk_pb2.FillLayer], _Box],
        extra: list[gdstk.Polygon],
        exclude: _Box | None = None,
    ) -> set[_Key]:
        """The squares that the PDK's generator draws over the cell with
        `extra` standing beside it, each fill layer only within
        `allowed(layer)` and outside `exclude`, and none on a layer that
        the plan leaves open."""
        workdir.mkdir(parents=True, exist_ok=True)
        runner = gdstk.Cell("ledare_fill_run")
        runner.add(gdstk.Reference(self.cell))
        runner.add(*extra)
        # Around all that the runner holds, `extra` too, which a mirrored
        # fill's images take past an off-centre box: the generator fills
        # the runner's extent, and only the frame is blocked.
        extent = runner.bounding_box()
        assert extent is not None
        (ex0, ey0), (ex1, ey1) = extent
        x0, y0, x1, y1 = (
            min(self.box[0], round(ex0 * 1000)),
            min(self.box[1], round(ey0 * 1000)),
            max(self.box[2], round(ex1 * 1000)),
            max(self.box[3], round(ey1 * 1000)),
        )
        frame = (x0 - _MARGIN_NM, y0 - _MARGIN_NM, x1 + _MARGIN_NM, y1 + _MARGIN_NM)
        blocked: dict[tuple[int, int], list[_Box]] = {}
        for layer in self.spec.layers:
            region = None if layer.layer in self.plan.open else allowed(layer)
            boxes = _outside(frame, region) + ([exclude] if exclude else [])
            blocked.setdefault((layer.block.layer, layer.block.datatype), []).extend(
                boxes
            )
        for (layer, datatype), boxes in sorted(blocked.items()):
            runner.add(
                *(
                    gdstk.rectangle(
                        (bx0 / 1000, by0 / 1000),
                        (bx1 / 1000, by1 / 1000),
                        layer,
                        datatype,
                    )
                    for bx0, by0, bx1, by1 in boxes
                    if bx1 > bx0 and by1 > by0
                )
            )
        source = workdir / "cell.gds"
        alone = gdstk.Library(unit=gds_lib.UNIT, precision=gds_lib.PRECISION)
        alone.add(runner, self.cell, *self.cell.dependencies(True))
        alone.write_gds(str(source), timestamp=gds_lib.TIMESTAMP)
        layers = {(layer.gds.layer, layer.gds.datatype) for layer in self.spec.layers}
        result = workdir / "filled.gds"
        failed = f"{self.pdk.name}'s fill of {self.cell.name}"
        if self.spec.HasField("klayout"):
            variables = {v.name: v.value for v in self.spec.klayout.variables}
            variables.update(input=str(source), output=str(result), threads="1")
            script = pdk_lib.root(self.pdk) / self.spec.klayout.script
            try:
                eda.run_klayout(
                    self.tools.klayout, self.pdk, script, variables, workdir
                )
            except eda.ToolError as error:
                raise FillError(f"{failed} failed: {error}") from error
            before = _keys(_flat_polygons(runner), layers)
        else:
            script = (
                """drc off
crashbackups stop
locking disable
tech unlock *
scalegrid 1 2
snap internal
gds rescale false
gds drccheck no
"""
                + eda.load_top_cell(source)
                + f"""
flatten -nolabels ledare_fill_flat
load ledare_fill_flat
cif ostyle {eda.tcl_string(self.spec.magic.style)}
gds write {eda.tcl_string(str(result))}
"""
            )
            try:
                eda.run_magic_with_tech(
                    self.tools.magic, self.pdk, self.tech, script, workdir
                )
            except eda.ToolError as error:
                raise FillError(f"{failed} failed: {error}") from error
            # The style writes the fill alone.
            before = set()
        if not result.exists():
            raise FillError(f"{failed} wrote nothing; see {workdir}")
        filled = gdstk.read_gds(str(result), unit=gds_lib.UNIT)
        tops = [c for c in filled.top_level() if isinstance(c, gdstk.Cell)]
        if len(tops) != 1:
            raise FillError(f"{failed} wrote {len(tops)} top cells, not one")
        return _keys(_flat_polygons(tops[0]), layers) - before
