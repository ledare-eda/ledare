// Shared KLayout-accurate GDS Canvas 2D renderer, decoder, and SVG layer
// swatch builder composed inline with Ledare's unified layout viewer
// (`layout_view.js`).
//
// Defines no global name: `html.rs` passes this factory expression directly
// into the viewer's own IIFE so every page stays strictly self-contained.
(function () {
  "use strict";

  // An array's members each less than this many device pixels across are
  // drawn as one box, the array's, in place of each; its labels, where they
  // are less than this far apart, not at all.
  const TINY = 2;

  // A label's size on the screen, in CSS pixels.
  const LABEL_SIZE = 12;

  // Dimensions of a layer swatch's SVG icon in CSS pixels.
  const SVG_NS = "http://www.w3.org/2000/svg";
  const SWATCH_W = 22;
  const SWATCH_H = 14;

  // Opacity of the background veil drawn under a hovered layer so it stands
  // out gently without hiding the surrounding layout.
  const HOVER_DIM = 0.48;

  // How a view looks: how an edge, a line, a fill and a label are drawn, by
  // the style's name, which the data names (gds_view's --style). Nothing
  // else in the script decides a look, so that a second style, smoother, is
  // an addition here.
  const STYLES = {
    // KLayout's: edges on whole pixels; a layer's fill its stipple in its
    // fill colour, a bit to a CSS pixel at any pixel density, so that it
    // keeps its size at every zoom, moving with the shapes as the view pans
    // and holding still as it zooms; its frame of its width in CSS pixels,
    // in its line style, each of the style's pixels as wide as the frame,
    // at every zoom. (A transparent layer's colours are ORed with those
    // under it, in draw.) A layer that no .lyp lists fills in its colour,
    // translucent.
    klayout: {
      // KLayout's own background, which the render keeps.
      background: "#000000",
      // A layer's frame width, its width in CSS pixels in whole device
      // pixels.
      lineWidth: (ratio, width) => width * Math.max(1, Math.round(ratio)),
      // A corner's coordinate on the nearest pixel edge, and for y a row
      // up, as KLayout draws an edge on the screen a row above where it
      // falls, the screen's y being the layout's turned over (measured from
      // its render). A shape fills each pixel whose bottom left corner it
      // holds (addPolygon), and its frame's line is on the pixels after its
      // edge (stroke). `axis` is 0 for x and 1 for y.
      snap: (value, axis) => Math.round(value) - axis,
      fill(view, context, layer) {
        if (layer.stipple === -1) return;
        if (layer.stipple === null) {
          context.globalAlpha = 0.35;
          context.fillStyle = layer.fill;
          context.fill();
          context.globalAlpha = 1;
          return;
        }
        const pattern = stipplePattern(view, layer.stipple, layer.fill);
        // A bit to a CSS pixel, the device pixels that the screen's density
        // gives, which may be a fraction, each bit drawn whole; its phase
        // starts at the fitted origin and tracks pans without jumping on
        // zoom.
        const ratio = view.ratio;
        const [width, height] = pattern.period;
        pattern.canvasPattern.setTransform({
          a: ratio,
          b: 0,
          c: 0,
          d: ratio,
          e: modulo(Math.round(view.stippleX), width * ratio),
          // KLayout's offset of each layer's stipple, a pixel down for its
          // entry's place, so that layers of one stipple that overlap
          // don't hide each other.
          f: modulo(
            Math.round(view.stippleY) + layer.offset * ratio,
            height * ratio,
          ),
        });
        context.imageSmoothingEnabled = false;
        context.fillStyle = pattern.canvasPattern;
        context.fill();
      },
      // Where a line w pixels wide runs, as KLayout draws it on an edge at
      // pixel e: from e - before(w) to e + after(w), centred on the line a
      // pixel wide there, its odd pixel after it (measured from KLayout's
      // render at widths 1 to 6); its middle is middle(w) past e.
      before: (lineWidth) => Math.floor((lineWidth - 1) / 2),
      middle: (lineWidth) => lineWidth / 2 - Math.floor((lineWidth - 1) / 2),
      // A frame, `record` what addShapes recorded. A solid frame strokes
      // the path that the fill filled, which runs on the lines' middles;
      // its line hides the pixels that the fill leaves in part. A line
      // exactly a pixel wide the canvas draws as a hairline, which leaves
      // each corner a quarter short whatever its join, and puts a pixel's
      // ink in each column of a turned edge, as KLayout does; a hair wider,
      // it draws corners whole, and a turned edge the line's own width
      // across, a seventh more ink at 30° (each measured on Skia). So a
      // frame a pixel wide strokes its straight outlines a hair wider, and
      // its turned ones apart, at a pixel. A frame in a line style, with
      // `record.edges`, its edges' ends as snapped, x0, y0, x1, y1, draws
      // each edge alone, reaching the line's width past its ends, so that
      // its corners are whole, its dashes anchored to the screen as KLayout
      // anchors them: each pixel at its place along the edge's major axis,
      // its column's x and before(w) along an edge no steeper than 45°, its
      // row's height above the canvas's bottom, H - 1 - y, and after(w)
      // along a steeper one (measured from KLayout's render at widths 1 to
      // 5, on straight edges and edges turned by 30°, and as the view pans).
      stroke(view, context, layer, lineWidth, record) {
        if (lineWidth === 0) return;
        context.strokeStyle = layer.frame;
        const edges = record.edges;
        if (!edges) {
          strokeSolid(context, lineWidth, record.outlines);
          return;
        }
        const pattern = dashes(layer.dash, lineWidth);
        const period = pattern.reduce((sum, run) => sum + run, 0);
        const before = this.before(lineWidth);
        const after = lineWidth - 1 - before;
        const middle = this.middle(lineWidth);
        const half = lineWidth / 2;
        const { width, height } = view.canvas;
        // Of a straight edge, only what the canvas shows, which leaves the
        // dashes where they are, as they are anchored to the screen.
        const shown = (across, end, size) =>
          across > -lineWidth && across < end + lineWidth && size > 0;
        const turned = [];
        context.fillStyle = layer.frame;
        for (let k = 0; k < edges.length; k += 4) {
          const x0 = edges[k];
          const y0 = edges[k + 1];
          const x1 = edges[k + 2];
          const y1 = edges[k + 3];
          if (y0 === y1) {
            const start = Math.max(Math.min(x0, x1) - before, -lineWidth);
            const end = Math.min(Math.max(x0, x1) + after + 1, width + 1);
            const top = y0 - before;
            if (!shown(top, height, end - start)) continue;
            runs(pattern, period, start + before, end - start, (from, to) =>
              context.fillRect(start + from, top, to - from, lineWidth),
            );
          } else if (x0 === x1) {
            const start = Math.min(Math.max(y0, y1) + after + 1, height + 1);
            const end = Math.max(Math.min(y0, y1) - before, -lineWidth);
            const left = x0 - before;
            if (!shown(left, width, start - end)) continue;
            runs(
              pattern,
              period,
              height - start + after,
              start - end,
              (from, to) =>
                context.fillRect(left, start - to, lineWidth, to - from),
            );
          } else {
            turned.push(x0, y0, x1, y1);
          }
        }
        // A turned edge, on its line's middle, half the line past each end,
        // stroked from where its place along its major axis is least, its
        // dashes as long along it as their places across the axis, and the
        // line as thick as KLayout's across that axis, w pixels.
        for (let k = 0; k < turned.length; k += 4) {
          let [x0, y0, x1, y1] = turned.slice(k, k + 4);
          const steep = Math.abs(y1 - y0) > Math.abs(x1 - x0);
          if (steep ? y1 > y0 : x1 < x0) [x0, y0, x1, y1] = [x1, y1, x0, y0];
          const length = Math.hypot(x1 - x0, y1 - y0);
          const u = (x1 - x0) / length;
          const v = (y1 - y0) / length;
          const ax = x0 + middle - u * half;
          const ay = y0 + middle - v * half;
          const scale = 1 / Math.abs(steep ? v : u);
          // A line a pixel wide the canvas draws as a hairline, a pixel
          // across its major axis already, and a thinner one fainter.
          context.lineWidth = lineWidth === 1 ? 1 : lineWidth / scale;
          const place = steep ? height - ay + after : ax + before;
          context.beginPath();
          context.moveTo(ax, ay);
          context.lineTo(x1 + middle + u * half, y1 + middle + v * half);
          context.setLineDash(pattern.map((run) => run * scale));
          context.lineDashOffset = modulo(place, period) * scale;
          context.stroke();
        }
        context.setLineDash([]);
        context.lineDashOffset = 0;
      },
      label(context, layer, label, x, y, ratio) {
        context.font = `${LABEL_SIZE * ratio}px sans-serif`;
        context.fillStyle = layer.frame;
        context.textAlign = ["left", "center", "right"][label.horizontal];
        context.textBaseline = ["top", "middle", "bottom"][label.vertical];
        context.fillText(label.text, x, y);
      },
    },
  };

  // A line style's pixels, `*` drawn and `.` left, as the lengths of its
  // runs, drawn first, each character `pixel` device pixels, the frame's
  // width, as KLayout draws a wide frame's style; none for a solid line.
  function dashes(pattern, pixel) {
    if (!pattern) return [];
    const out = [];
    let drawn = true;
    let length = 0;
    for (const character of pattern) {
      if ((character === "*") === drawn) {
        length += 1;
      } else {
        out.push(length * pixel);
        drawn = !drawn;
        length = 1;
      }
    }
    // A pattern that starts with a gap starts with a run of no length, the
    // first that the loop pushes.
    out.push(length * pixel);
    return out.length % 2 === 1 ? [...out, 0] : out;
  }

  // The drawn runs of a line `length` long in the dashes `pattern`, whose
  // runs alternate drawn and left, `period` their sum, its start at
  // `phase` in the pattern: each run's start and end along the line, to
  // `emit`. The whole line where the pattern is empty.
  function runs(pattern, period, phase, length, emit) {
    if (period === 0) {
      emit(0, length);
      return;
    }
    let at = -modulo(phase, period);
    while (at < length) {
      for (let k = 0; k < pattern.length; k += 2) {
        const from = Math.max(at, 0);
        const to = Math.min(at + pattern[k], length);
        if (to > from) emit(from, to);
        at += pattern[k] + pattern[k + 1];
      }
    }
  }

  // A solid frame's stroke of the path, as the style's stroke says: with
  // `outlines`, a frame a pixel wide's, its straight outlines a hair wider
  // and its turned ones at a pixel, each apart where it has both.
  function strokeSolid(context, lineWidth, outlines) {
    const hair = 1 + 1 / 1024;
    const straight = !outlines || outlines.turned.length === 0;
    if (straight || outlines.boxes.length + outlines.straight.length === 0) {
      context.lineWidth = straight && lineWidth === 1 ? hair : lineWidth;
      context.stroke();
      return;
    }
    const subpaths = (list) => {
      for (const { points, closed } of list) {
        context.moveTo(points[0], points[1]);
        for (let k = 2; k < points.length; k += 2) {
          context.lineTo(points[k], points[k + 1]);
        }
        if (closed) context.closePath();
      }
    };
    context.beginPath();
    const boxes = outlines.boxes;
    for (let k = 0; k < boxes.length; k += 4) {
      context.rect(boxes[k], boxes[k + 1], boxes[k + 2], boxes[k + 3]);
    }
    subpaths(outlines.straight);
    context.lineWidth = hair;
    context.stroke();
    context.beginPath();
    subpaths(outlines.turned);
    context.lineWidth = 1;
    context.stroke();
  }

  // `value` modulo `period`, from 0 up to the period.
  function modulo(value, period) {
    return ((value % period) + period) % period;
  }

  // The canvas pattern of stipple `index` in `colour`, a bit to a pixel of
  // its source, which the fill scales to the screen's density, made once for
  // each, with its period in bits.
  function stipplePattern(view, index, colour) {
    const pixel = 1;
    const key = `${index} ${colour}`;
    let pattern = view.patterns.get(key);
    if (pattern) return pattern;
    const rows = view.data.stipples[index];
    const source = view.canvas.ownerDocument.createElement("canvas");
    source.width = rows[0].length * pixel;
    source.height = rows.length * pixel;
    const context = source.getContext("2d");
    context.fillStyle = colour;
    rows.forEach((row, y) => {
      for (let x = 0; x < row.length; x++) {
        if (row[x] === "*")
          context.fillRect(x * pixel, y * pixel, pixel, pixel);
      }
    });
    pattern = {
      canvasPattern: view.context.createPattern(source, "repeat"),
      period: [rows[0].length, rows.length],
    };
    view.patterns.set(key, pattern);
    return pattern;
  }

  // The data as the script draws it: each structure's shapes by layer, and
  // which layers it or a structure that it places draws on, each held
  // sparsely, by what the structure has.
  function decode(data) {
    if (!data) return null;
    const layers = data.layers.map(
      ([
        layer,
        datatype,
        name,
        fill,
        frame,
        visible,
        stipple,
        width,
        dash,
        transparent,
        xfill,
        group,
        sources,
        offset,
      ]) => ({
        layer,
        datatype,
        name,
        fill,
        frame,
        visible: visible === 1,
        stipple,
        width,
        dash,
        transparent: transparent === 1,
        xfill: xfill === 1,
        group,
        sources,
        offset,
      }),
    );
    // For each of the file's layers, the entries that draw it, which draw
    // its labels.
    const entriesOf = new Map();
    layers.forEach((layer, index) => {
      for (const source of layer.sources) {
        if (!entriesOf.has(source)) entriesOf.set(source, []);
        entriesOf.get(source).push(index);
      }
    });
    const structures = data.structures.map(
      ([name, bounds, inside, labelled, shapes, references, labels]) => {
        const byLayer = new Map();
        for (const [layer, rectangles, polygons, absolute] of shapes) {
          byLayer.set(layer, {
            rectangles: corners(rectangles),
            polygons,
            absolute: absolute || [],
          });
        }
        return {
          name,
          bounds: bounds && bounds.slice(0, 4),
          // How far its paths of absolute width reach past its bounds, in
          // database units that no magnification scales.
          margin: bounds && bounds.length > 4 ? bounds[4] : 0,
          has: new Set(inside),
          labelled: labelled === 1,
          byLayer,
          references: references.map(placement),
          labels: labels.map(([layer, x, y, text, horizontal, vertical]) => ({
            layer,
            x,
            y,
            text,
            horizontal,
            vertical,
          })),
        };
      },
    );
    return {
      unit: data.unit,
      // The longest label's characters, which its text may reach past its
      // structure's box.
      labelLength: structures.reduce(
        (longest, structure) =>
          structure.labels.reduce(
            (most, label) => Math.max(most, label.text.length),
            longest,
          ),
        1,
      ),
      style: STYLES[data.style] || STYLES.klayout,
      extent: data.extent,
      layers,
      entriesOf,
      stipples: data.stipples,
      groups: data.groups || [],
      structures,
      tops: data.tops,
    };
  }

  // Rectangles as the data writes them, each its least corner less the one
  // before it, then its width and height (ledare/view/layout/gds/json.rs), as
  // their least and greatest x and y.
  function corners(values) {
    const result = new Float64Array(values.length);
    let x = 0;
    let y = 0;
    for (let k = 0; k < values.length; k += 4) {
      x += values[k];
      y += values[k + 1];
      result[k] = x;
      result[k + 1] = y;
      result[k + 2] = x + values[k + 2];
      result[k + 3] = y + values[k + 3];
    }
    return result;
  }

  // A placement as the data writes it (ledare/view/layout/gds/json.rs).
  function placement(values) {
    const [structure, e, f] = values;
    const [a, b, c, d] = values.length > 3 ? values.slice(3, 7) : [1, 0, 0, 1];
    const lattice =
      values.length > 7
        ? {
            columns: values[7],
            rows: values[8],
            column: [values[9], values[10]],
            row: [values[11], values[12]],
          }
        : null;
    return { structure, matrix: [a, b, c, d, e, f], lattice };
  }

  // The matrix that applies `inner`, then `outer`.
  function compose(outer, inner) {
    const [a, b, c, d, e, f] = outer;
    const [p, q, r, s, t, u] = inner;
    return [
      a * p + c * q,
      b * p + d * q,
      a * r + c * s,
      b * r + d * s,
      a * t + c * u + e,
      b * t + d * u + f,
    ];
  }

  // `matrix` with the move (x, y), in the coordinates that it takes, before
  // it.
  function moved(matrix, x, y) {
    const [a, b, c, d, e, f] = matrix;
    return [a, b, c, d, a * x + c * y + e, b * x + d * y + f];
  }

  // The device matrix of the view: its scale, in device pixels per database
  // unit, and where the origin is, the layout's y upward.
  function viewMatrix(view) {
    return [view.scale, 0, 0, -view.scale, view.x, view.y];
  }

  // A structure's device box under `matrix`, `[left, top, right, bottom]`,
  // its paths of absolute width's reach included; none where it has no
  // bounds.
  function deviceBox(view, structure, matrix) {
    if (!structure.bounds) return null;
    const [a, b, c, d, e, f] = matrix;
    const [x0, y0, x1, y1] = structure.bounds;
    let left = Infinity;
    let right = -Infinity;
    let top = Infinity;
    let bottom = -Infinity;
    for (const [x, y] of [
      [x0, y0],
      [x1, y0],
      [x0, y1],
      [x1, y1],
    ]) {
      const u = a * x + c * y + e;
      const v = b * x + d * y + f;
      left = Math.min(left, u);
      right = Math.max(right, u);
      top = Math.min(top, v);
      bottom = Math.max(bottom, v);
    }
    const margin = structure.margin * view.scale;
    return [left - margin, top - margin, right + margin, bottom + margin];
  }

  // Whether a device box, widened by `reach` device pixels, meets the
  // canvas.
  function onCanvas(view, box, reach) {
    return (
      box !== null &&
      box[2] + reach >= 0 &&
      box[3] + reach >= 0 &&
      box[0] - reach <= view.canvas.width &&
      box[1] - reach <= view.canvas.height
    );
  }

  // The members `[i, j]` of an array, `counts` columns and rows, whose
  // device boxes, widened by `reach`, meet the canvas: its first member's
  // box, moved by whole device steps `column` and `row`. For each index of
  // the smaller count, the range of the other is solved from the canvas's
  // edges, so that no member off the canvas is visited.
  function* visibleMembers(view, member, reach, column, row, counts) {
    const box = [
      member[0] - reach,
      member[1] - reach,
      member[2] + reach,
      member[3] + reach,
    ];
    const size = [view.canvas.width, view.canvas.height];
    const swap = counts[0] > counts[1];
    const [outerStep, innerStep] = swap ? [row, column] : [column, row];
    const [outerCount, innerCount] = swap ? [counts[1], counts[0]] : counts;
    for (let i = 0; i < outerCount; i++) {
      let low = 0;
      let high = innerCount - 1;
      for (const axis of [0, 1]) {
        const shift = i * outerStep[axis];
        // The inner index j with box[axis] + shift + j step <= size and
        // box[axis + 2] + shift + j step >= 0.
        const least = -box[axis + 2] - shift;
        const most = size[axis] - box[axis] - shift;
        const step = innerStep[axis];
        if (step === 0) {
          if (least > 0 || most < 0) high = -1;
          continue;
        }
        const [from, to] =
          step > 0 ? [least / step, most / step] : [most / step, least / step];
        low = Math.max(low, Math.ceil(from - 1e-9));
        high = Math.min(high, Math.floor(to + 1e-9));
      }
      for (let j = low; j <= high; j++) yield swap ? [j, i] : [i, j];
    }
  }

  // Calls `visit(structure, matrix)` for each placement of a structure, the
  // tops' and those below them, under its device matrix, that may draw on
  // the canvas, what it draws reaching `reach` device pixels past its box,
  // and of which it or a structure that it places is `wanted`. With
  // `block`, calls `block(box)` with the device box of the whole array for
  // an array whose members are each less than TINY pixels across, in place
  // of visiting them; without, it leaves out an array whose members are
  // less than TINY pixels apart, as for labels, which would lie on each
  // other. Through a stack of its own, so that no depth of the hierarchy
  // overflows the script's.
  function walk(view, wanted, visit, reach, block) {
    const { structures, tops } = view.data;
    const root = viewMatrix(view);
    const stack = tops.map((top) => [top, root]).reverse();
    while (stack.length > 0) {
      const [index, matrix] = stack.pop();
      const structure = structures[index];
      if (!wanted(structure)) continue;
      if (!onCanvas(view, deviceBox(view, structure, matrix), reach)) continue;
      visit(structure, matrix);
      for (const {
        structure: child,
        matrix: own,
        lattice,
      } of structure.references) {
        const first = compose(matrix, own);
        if (!lattice) {
          stack.push([child, first]);
          continue;
        }
        const member = deviceBox(view, structures[child], first);
        if (member === null || !wanted(structures[child])) continue;
        // An array's steps, in device pixels.
        const [a, b, c, d] = matrix;
        const step = ([x, y]) => [a * x + c * y, b * x + d * y];
        const column = step(lattice.column);
        const row = step(lattice.row);
        const counts = [lattice.columns, lattice.rows];
        if (
          !block &&
          counts[0] * counts[1] > 1 &&
          Math.min(
            counts[0] > 1 ? Math.hypot(...column) : Infinity,
            counts[1] > 1 ? Math.hypot(...row) : Infinity,
          ) < TINY
        ) {
          continue;
        }
        if (
          block &&
          counts[0] * counts[1] > 1 &&
          member[2] - member[0] < TINY &&
          member[3] - member[1] < TINY
        ) {
          const last = [counts[0] - 1, counts[1] - 1];
          const xs = [0, 1].flatMap((i) =>
            [0, 1].map((j) => i * last[0] * column[0] + j * last[1] * row[0]),
          );
          const ys = [0, 1].flatMap((i) =>
            [0, 1].map((j) => i * last[0] * column[1] + j * last[1] * row[1]),
          );
          const whole = [
            member[0] + Math.min(...xs),
            member[1] + Math.min(...ys),
            member[2] + Math.max(...xs),
            member[3] + Math.max(...ys),
          ];
          if (onCanvas(view, whole, reach)) block(whole);
          continue;
        }
        // Each of an array's placements is its first moved by whole steps,
        // in the parent's coordinates.
        for (const [i, j] of visibleMembers(
          view,
          member,
          reach,
          column,
          row,
          counts,
        )) {
          const x = i * lattice.column[0] + j * lattice.row[0];
          const y = i * lattice.column[1] + j * lattice.row[1];
          stack.push([child, compose(moved(matrix, x, y), own)]);
        }
      }
    }
  }

  // Adds a structure's shapes on one layer to the canvas's path, in device
  // pixels, their corners snapped as the style says, as `record` says.
  function addShapes(view, context, shapes, matrix, crossed, record) {
    const snapX = (value) => view.data.style.snap(value, 0);
    const snapY = (value) => view.data.style.snap(value, 1);
    const [a, b, c, d, e, f] = matrix;
    const straight = (b === 0 && c === 0) || (a === 0 && d === 0);
    const rectangles = shapes.rectangles;
    for (let k = 0; k < rectangles.length; k += 4) {
      const x0 = rectangles[k];
      const y0 = rectangles[k + 1];
      const x1 = rectangles[k + 2];
      const y1 = rectangles[k + 3];
      if (straight) {
        const u0 = snapX(a * x0 + c * y0 + e);
        const v0 = snapY(b * x0 + d * y0 + f);
        const u1 = snapX(a * x1 + c * y1 + e);
        const v1 = snapY(b * x1 + d * y1 + f);
        const left = Math.min(u0, u1);
        const top = Math.min(v0, v1);
        const right = Math.max(u0, u1);
        const bottom = Math.max(v0, v1);
        addBox(context, left, top, right, bottom, record);
        if (crossed) {
          addLine(context, left, top, right, bottom, record);
          addLine(context, right, top, left, bottom, record);
        }
      } else {
        addPolygon(
          context,
          [x0, y0, x1, y0, x1, y1, x0, y1],
          matrix,
          [snapX, snapY],
          record,
        );
        if (crossed) {
          const corner = (x, y) => [
            snapX(a * x + c * y + e),
            snapY(b * x + d * y + f),
          ];
          addLine(context, ...corner(x0, y0), ...corner(x1, y1), record);
          addLine(context, ...corner(x1, y0), ...corner(x0, y1), record);
        }
      }
    }
    for (const polygon of shapes.polygons) {
      addPolygon(context, polygon, matrix, [snapX, snapY], record);
    }
    if (shapes.absolute.length > 0) {
      const magnification = Math.sqrt(Math.abs(a * d - b * c)) / view.scale;
      for (const path of shapes.absolute) {
        addPolygon(
          context,
          absoluteOutline(path, magnification),
          matrix,
          [snapX, snapY],
          record,
        );
      }
    }
  }

  // A path of absolute width's outline, in its structure's coordinates, at
  // `magnification`.
  function absoluteOutline(path, magnification) {
    const half = path[0] / magnification;
    const begin = path[1] / magnification;
    const end = path[2] / magnification;
    const count = (path.length - 3) / 4;
    const point = (k) => [path[3 + 4 * k], path[4 + 4 * k]];
    const offset = (k) => [path[5 + 4 * k], path[6 + 4 * k]];
    const unit = ([x0, y0], [x1, y1]) => {
      const length = Math.hypot(x1 - x0, y1 - y0);
      return [(x1 - x0) / length, (y1 - y0) / length];
    };
    const first = unit(point(0), point(1));
    const last = unit(point(count - 2), point(count - 1));
    const left = [];
    const right = [];
    for (let k = 0; k < count; k++) {
      let [x, y] = point(k);
      if (k === 0) [x, y] = [x - first[0] * begin, y - first[1] * begin];
      if (k === count - 1) [x, y] = [x + last[0] * end, y + last[1] * end];
      const [u, v] = offset(k);
      left.push(x + u * half, y + v * half);
      right.unshift(x - u * half, y - v * half);
    }
    return left.concat(right);
  }

  function addBox(context, left, top, right, bottom, record) {
    const middle = record.middle;
    if (middle === null) {
      context.rect(left, top, right - left + 1, bottom - top + 1);
    } else {
      context.rect(left + middle, top + middle, right - left, bottom - top);
    }
    if (record.outlines) {
      record.outlines.boxes.push(
        left + middle,
        top + middle,
        right - left,
        bottom - top,
      );
    }
    if (record.extent) {
      grow(record.extent, left, top);
      grow(record.extent, right + 1, bottom + 1);
    }
    if (record.edges) {
      record.edges.push(
        ...[left, top, right, top, right, top, right, bottom],
        ...[right, bottom, left, bottom, left, bottom, left, top],
      );
    }
  }

  function addLine(context, x0, y0, x1, y1, record) {
    const middle = record.middle;
    if (middle !== null) {
      context.moveTo(x0 + middle, y0 + middle);
      context.lineTo(x1 + middle, y1 + middle);
    }
    if (record.outlines) {
      record.outlines.turned.push({
        points: [x0 + middle, y0 + middle, x1 + middle, y1 + middle],
        closed: false,
      });
    }
    if (record.edges) record.edges.push(x0, y0, x1, y1);
  }

  function grow(extent, x, y) {
    extent[0] = Math.min(extent[0], x);
    extent[1] = Math.min(extent[1], y);
    extent[2] = Math.max(extent[2], x);
    extent[3] = Math.max(extent[3], y);
  }

  function addPolygon(context, points, matrix, [snapX, snapY], record) {
    const [a, b, c, d, e, f] = matrix;
    const count = points.length / 2;
    const us = new Array(count);
    const vs = new Array(count);
    for (let k = 0; k < count; k++) {
      const x = points[2 * k];
      const y = points[2 * k + 1];
      us[k] = snapX(a * x + c * y + e);
      vs[k] = snapY(b * x + d * y + f);
      if (record.extent) grow(record.extent, us[k], vs[k]);
    }
    let area = 0;
    for (let k = 0; k < count; k++) {
      const next = (k + 1) % count;
      area += us[k] * vs[next] - us[next] * vs[k];
    }
    const at = (n) => (area < 0 ? count - 1 - n : n);
    const normal = (n) => {
      const k = at(n);
      const next = at((n + 1) % count);
      const dx = us[next] - us[k];
      const dy = vs[next] - vs[k];
      const length = Math.hypot(dx, dy);
      return length === 0 ? [0, 0] : [dy / length, -dx / length];
    };
    const middle = record.middle;
    const outline = record.outlines ? [] : null;
    let before = normal(count - 1);
    for (let n = 0; n < count; n++) {
      const k = at(n);
      const after = normal(n);
      const x =
        middle === null
          ? us[k] + (before[0] + after[0] > 1e-9 ? 1 : 0)
          : us[k] + middle;
      const y =
        middle === null
          ? vs[k] + (before[1] + after[1] > 1e-9 ? 1 : 0)
          : vs[k] + middle;
      if (record.extent) grow(record.extent, x, y);
      if (outline) outline.push(x, y);
      if (n === 0) context.moveTo(x, y);
      else context.lineTo(x, y);
      before = after;
    }
    context.closePath();
    if (outline) {
      let straight = true;
      for (let k = 0; k < count; k++) {
        const next = (k + 1) % count;
        if (us[k] !== us[next] && vs[k] !== vs[next]) straight = false;
      }
      const list = straight ? record.outlines.straight : record.outlines.turned;
      list.push({ points: outline, closed: true });
    }
    if (record.edges) {
      for (let k = 0; k < count; k++) {
        const next = (k + 1) % count;
        record.edges.push(us[k], vs[k], us[next], vs[next]);
      }
    }
  }

  // A canvas of the view's size, cleared, for a transparent layer to draw
  // on apart, its 2D context.
  function scratch(view) {
    const { canvas } = view;
    if (!view.scratch) {
      view.scratch = canvas.ownerDocument.createElement("canvas");
    }
    const scratchCanvas = view.scratch;
    if (scratchCanvas.width !== canvas.width)
      scratchCanvas.width = canvas.width;
    if (scratchCanvas.height !== canvas.height)
      scratchCanvas.height = canvas.height;
    return scratchCanvas.getContext("2d", { willReadFrequently: true });
  }

  // The whole device pixels `[x, y, width, height]` of a device extent
  // widened by `reach` and clipped to the canvas; none where that is empty.
  function region(view, extent, reach) {
    const left = Math.max(0, Math.floor(extent[0] - reach));
    const top = Math.max(0, Math.floor(extent[1] - reach));
    const right = Math.min(view.canvas.width, Math.ceil(extent[2] + reach));
    const bottom = Math.min(view.canvas.height, Math.ceil(extent[3] + reach));
    if (right <= left || bottom <= top) return null;
    return [left, top, right - left, bottom - top];
  }

  // Combines what a transparent layer drew apart with the view: where it
  // drew, each channel of the colour under it ORed with its own, as KLayout
  // draws a transparent layer.
  function combine(view, layerContext, box) {
    const [x, y, width, height] = box;
    const under = view.context.getImageData(x, y, width, height);
    const over = layerContext.getImageData(x, y, width, height);
    for (let k = 0; k < under.data.length; k += 4) {
      const coverage = over.data[k + 3] / 255;
      if (coverage === 0) continue;
      for (let channel = k; channel < k + 3; channel++) {
        const below = under.data[channel];
        under.data[channel] =
          below + ((below | over.data[channel]) - below) * coverage;
      }
    }
    view.context.putImageData(under, x, y);
  }

  // Draws the GDS view: its background, each shown layer's shapes in the
  // layers' order, filled and outlined, then each shown layer's labels. When
  // `view.highlighted` names a visible layer, the rest of the view is gently
  // dimmed and the highlighted layer and its labels are drawn on top.
  function draw(view) {
    const { context, canvas, data } = view;
    const style = data.style;
    const lineWidth = style.lineWidth(view.ratio, 1);
    const character = LABEL_SIZE * view.ratio;
    context.fillStyle = style.background;
    context.fillRect(0, 0, canvas.width, canvas.height);
    const drawLayer = (layer) => {
      const frame = style.lineWidth(view.ratio, layer.width);
      const target = layer.transparent ? scratch(view) : context;
      const extent = layer.transparent
        ? [Infinity, Infinity, -Infinity, -Infinity]
        : null;
      const record = {
        extent,
        middle: frame && !layer.dash ? style.middle(frame) : null,
        edges: frame && layer.dash ? [] : null,
        outlines:
          frame === 1 && !layer.dash
            ? { boxes: [], straight: [], turned: [] }
            : null,
      };
      target.beginPath();
      let drawn = false;
      walk(
        view,
        (structure) =>
          layer.sources.some((source) => structure.has.has(source)),
        (structure, matrix) => {
          for (const source of layer.sources) {
            const shapes = structure.byLayer.get(source);
            if (!shapes) continue;
            addShapes(view, target, shapes, matrix, layer.xfill, record);
            drawn = true;
          }
        },
        frame + 1,
        ([left, top, right, bottom]) => {
          const snapX = (value) => style.snap(value, 0);
          const snapY = (value) => style.snap(value, 1);
          addBox(
            target,
            snapX(left),
            snapY(top),
            Math.max(snapX(right), snapX(left) + 1),
            Math.max(snapY(bottom), snapY(top) + 1),
            record,
          );
          drawn = true;
        },
      );
      if (!drawn) return;
      const box = extent && region(view, extent, frame + 1);
      if (extent && !box) return;
      if (box) target.clearRect(...box);
      style.fill(view, target, layer);
      style.stroke(view, target, layer, frame, record);
      if (box) combine(view, target, box);
    };
    const drawLabels = (keep) => {
      walk(
        view,
        (structure) => structure.labelled,
        (structure, matrix) => {
          for (const label of structure.labels) {
            const entries = (data.entriesOf.get(label.layer) || [])
              .filter((entry) => keep(entry) && data.layers[entry].visible)
              .map((entry) => data.layers[entry]);
            if (entries.length === 0) continue;
            const [a, b, c, d, e, f] = matrix;
            const x = a * label.x + c * label.y + e;
            const y = b * label.x + d * label.y + f;
            const across = label.text.length * character;
            if (
              x + across < 0 ||
              y + character < 0 ||
              x - across > canvas.width ||
              y - character > canvas.height
            ) {
              continue;
            }
            for (const layer of entries) {
              style.label(
                context,
                layer,
                label,
                style.snap(x, 0) + lineWidth / 2,
                style.snap(y, 1) + lineWidth / 2,
                view.ratio,
              );
            }
          }
        },
        data.labelLength * character,
      );
    };
    const highlight =
      view.highlighted !== null && data.layers[view.highlighted]?.visible
        ? view.highlighted
        : null;
    if (highlight === null) {
      data.layers.forEach((layer) => {
        if (layer.visible) drawLayer(layer);
      });
      drawLabels(() => true);
      return;
    }
    data.layers.forEach((layer, index) => {
      if (layer.visible && index !== highlight) drawLayer(layer);
    });
    drawLabels((index) => index !== highlight);
    context.save();
    context.globalAlpha = HOVER_DIM;
    context.fillStyle = style.background;
    context.fillRect(0, 0, canvas.width, canvas.height);
    context.restore();
    drawLayer(data.layers[highlight]);
    drawLabels((index) => index === highlight);
  }

  // Patterned KLayout layer swatch SVG (22x14) with stipple, frame width/dash,
  // X-fill diagonals, and hidden diagonal slash.
  function swatchSvg(doc, layer, stipples, background) {
    const el = (tag, attrs) => {
      const node = doc.createElementNS(SVG_NS, tag);
      for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, v);
      return node;
    };
    const svg = el("svg", {
      viewBox: `0 0 ${SWATCH_W} ${SWATCH_H}`,
      width: String(SWATCH_W),
      height: String(SWATCH_H),
      "aria-hidden": "true",
      "shape-rendering": "crispEdges",
    });
    svg.append(
      el("rect", {
        width: String(SWATCH_W),
        height: String(SWATCH_H),
        fill: background,
      }),
    );
    const pattern = el("g", { class: "pattern" });
    const strokeWidth = layer.width > 0 ? Math.min(layer.width, 3) : 0;
    const inset = strokeWidth > 0 ? 1 : 0;
    const innerW = SWATCH_W - 2 * inset;
    const innerH = SWATCH_H - 2 * inset;
    if (layer.stipple === null) {
      pattern.append(
        el("rect", {
          x: String(inset),
          y: String(inset),
          width: String(innerW),
          height: String(innerH),
          fill: layer.fill,
          "fill-opacity": "0.35",
        }),
      );
    } else if (layer.stipple >= 0) {
      const rows = stipples[layer.stipple];
      if (rows && rows.length > 0) {
        const periodY = rows.length;
        const periodX = rows[0].length;
        let d = "";
        for (let y = 0; y < innerH; y++) {
          const row = rows[y % periodY];
          let x = 0;
          while (x < innerW) {
            if (row[x % periodX] !== "*") {
              x++;
              continue;
            }
            const start = x;
            while (x < innerW && row[x % periodX] === "*") x++;
            d += `M${inset + start} ${inset + y}h${x - start}v1h${start - x}z`;
          }
        }
        if (d) pattern.append(el("path", { d, fill: layer.fill }));
      }
    }
    if (strokeWidth > 0) {
      const half = strokeWidth / 2;
      const dashRuns = layer.dash ? dashes(layer.dash, strokeWidth) : [];
      const dashArray = dashRuns.length > 0 ? dashRuns.join(" ") : null;
      if (layer.xfill) {
        for (const [x1, y1, x2, y2] of [
          [half, half, SWATCH_W - half, SWATCH_H - half],
          [SWATCH_W - half, half, half, SWATCH_H - half],
        ]) {
          const lineAttrs = {
            x1: String(x1),
            y1: String(y1),
            x2: String(x2),
            y2: String(y2),
            stroke: layer.frame,
            "stroke-width": String(strokeWidth),
            "shape-rendering": "auto",
          };
          if (dashArray) lineAttrs["stroke-dasharray"] = dashArray;
          pattern.append(el("line", lineAttrs));
        }
      }
      const attrs = {
        x: String(half),
        y: String(half),
        width: String(SWATCH_W - strokeWidth),
        height: String(SWATCH_H - strokeWidth),
        fill: "none",
        stroke: layer.frame,
        "stroke-width": String(strokeWidth),
      };
      if (dashArray) attrs["stroke-dasharray"] = dashArray;
      pattern.append(el("rect", attrs));
    }
    svg.append(pattern);
    const slash = el("g", { class: "slash", "shape-rendering": "auto" });
    slash.append(
      el("line", {
        x1: "3",
        y1: "2",
        x2: String(SWATCH_W - 3),
        y2: String(SWATCH_H - 2),
        stroke: "#000000",
        "stroke-opacity": "0.85",
        "stroke-width": "3.2",
        "stroke-linecap": "round",
      }),
      el("line", {
        x1: "3",
        y1: "2",
        x2: String(SWATCH_W - 3),
        y2: String(SWATCH_H - 2),
        stroke: "#ffffff",
        "stroke-opacity": "0.9",
        "stroke-width": "1.4",
        "stroke-linecap": "round",
      }),
    );
    svg.append(slash);
    return svg;
  }

  return {
    HOVER_DIM,
    STYLES,
    dashes,
    modulo,
    decode,
    draw,
    scratch,
    combine,
    swatchSvg,
  };
});
