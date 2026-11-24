// The GDS view's script (docs/proposals/layout_in_rust.md, "The GDS view"): a
// plain browser script, with no build step, that gds_view puts inline in its
// page or fragment, as the last child of the view's root element, after its
// controls, its canvas, its layers' list and its data.
//
// It draws what the data says, every decision made in Rust (ledare/layout/
// view/data.rs): the GDS's hierarchy, each structure once with its
// placements, which it draws through, on a canvas at the screen's pixel
// density, again at each pan and zoom. It defines no global name, so that it
// stands beside a host page's own script, and finds its root element from
// where it stands, so that two views in one page each answer to their own.
(function () {
  "use strict";

  // How a view looks: how an edge, a line, a fill and a label are drawn, by
  // the style's name, which the data names (gds_view's --style). Nothing
  // else in the script decides a look, so that a second style, smoother, is
  // an addition here.
  const STYLES = {
    // KLayout's: edges on whole pixels, outlines a pixel wide at any zoom,
    // a layer's fill translucent under its frame.
    klayout: {
      background: "#ffffff",
      // A CSS pixel, in whole device pixels.
      lineWidth: (ratio) => Math.max(1, Math.round(ratio)),
      // A coordinate on the nearest pixel edge, moved to the middle of the
      // pixel after it where the line is of an odd width, so that a line
      // covers whole pixels.
      snap: (value, lineWidth) =>
        Math.round(value) + (lineWidth % 2 === 1 ? 0.5 : 0),
      fill(context, layer) {
        context.globalAlpha = 0.35;
        context.fillStyle = layer.fill;
        context.fill();
        context.globalAlpha = 1;
      },
      stroke(context, layer, lineWidth) {
        context.lineWidth = lineWidth;
        context.strokeStyle = layer.frame;
        context.stroke();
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

  // The space that a fit leaves around the layout on each side, in CSS
  // pixels.
  const MARGIN = 10;

  // An array's members each less than this many device pixels across are
  // drawn as one box, the array's, in place of each; its labels, where they
  // are less than this far apart, not at all.
  const TINY = 2;

  // A label's size on the screen, in CSS pixels.
  const LABEL_SIZE = 12;

  // The data as the script draws it: each structure's shapes by layer, and
  // which layers it or a structure that it places draws on, each held
  // sparsely, by what the structure has.
  function decode(data) {
    const layers = data.layers.map(
      ([layer, datatype, name, fill, frame, visible]) => ({
        layer,
        datatype,
        name,
        fill,
        frame,
        visible: visible === 1,
      }),
    );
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
      structures,
      tops: data.tops,
    };
  }

  // Rectangles as the data writes them, each its least corner less the one
  // before it, then its width and height (ledare/layout/view/json.rs), as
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

  // A placement as the data writes it (ledare/layout/view/json.rs).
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
  // pixels, snapped as the style says.
  function addShapes(view, shapes, matrix, lineWidth) {
    const { context } = view;
    const snap = (value) => view.data.style.snap(value, lineWidth);
    const [a, b, c, d, e, f] = matrix;
    const straight = (b === 0 && c === 0) || (a === 0 && d === 0);
    const rectangles = shapes.rectangles;
    for (let k = 0; k < rectangles.length; k += 4) {
      const x0 = rectangles[k];
      const y0 = rectangles[k + 1];
      const x1 = rectangles[k + 2];
      const y1 = rectangles[k + 3];
      if (straight) {
        const u0 = snap(a * x0 + c * y0 + e);
        const v0 = snap(b * x0 + d * y0 + f);
        const u1 = snap(a * x1 + c * y1 + e);
        const v1 = snap(b * x1 + d * y1 + f);
        const left = Math.min(u0, u1);
        const top = Math.min(v0, v1);
        context.rect(
          left,
          top,
          Math.max(u0, u1) - left,
          Math.max(v0, v1) - top,
        );
      } else {
        addPolygon(context, [x0, y0, x1, y0, x1, y1, x0, y1], matrix, snap);
      }
    }
    for (const polygon of shapes.polygons) {
      addPolygon(context, polygon, matrix, snap);
    }
    if (shapes.absolute.length > 0) {
      // The placement's magnification, which a path of absolute width
      // undoes.
      const magnification = Math.sqrt(Math.abs(a * d - b * c)) / view.scale;
      for (const path of shapes.absolute) {
        addPolygon(context, absoluteOutline(path, magnification), matrix, snap);
      }
    }
  }

  // A path of absolute width's outline, in its structure's coordinates, at
  // `magnification`: its spine's points moved by its offsets times its half
  // width, and its ends past its first and last points, each undone by the
  // magnification (ledare/layout/view/json.rs).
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
      // The other side's points back from the last, each pair in order.
      right.unshift(x - u * half, y - v * half);
    }
    return left.concat(right);
  }

  // Adds a polygon, its points under `matrix`, snapped, wound as rect()
  // winds, positive in device coordinates, so that under the nonzero rule
  // where two shapes of a layer overlap neither cancels the other.
  function addPolygon(context, points, matrix, snap) {
    const [a, b, c, d, e, f] = matrix;
    const count = points.length / 2;
    const us = new Array(count);
    const vs = new Array(count);
    for (let k = 0; k < count; k++) {
      const x = points[2 * k];
      const y = points[2 * k + 1];
      us[k] = snap(a * x + c * y + e);
      vs[k] = snap(b * x + d * y + f);
    }
    let area = 0;
    for (let k = 0; k < count; k++) {
      const next = (k + 1) % count;
      area += us[k] * vs[next] - us[next] * vs[k];
    }
    for (let n = 0; n < count; n++) {
      const k = area < 0 ? count - 1 - n : n;
      if (n === 0) context.moveTo(us[k], vs[k]);
      else context.lineTo(us[k], vs[k]);
    }
    context.closePath();
  }

  // Draws the view: its background, each shown layer's shapes in the
  // layers' order, filled and outlined, then each shown layer's labels.
  function draw(view) {
    const { context, canvas, data } = view;
    const style = data.style;
    const lineWidth = style.lineWidth(view.ratio);
    context.fillStyle = style.background;
    context.fillRect(0, 0, canvas.width, canvas.height);
    data.layers.forEach((layer, index) => {
      if (!layer.visible) return;
      context.beginPath();
      let drawn = false;
      walk(
        view,
        (structure) => structure.has.has(index),
        (structure, matrix) => {
          const shapes = structure.byLayer.get(index);
          if (!shapes) return;
          addShapes(view, shapes, matrix, lineWidth);
          drawn = true;
        },
        // A shape's outline reaches half the line past its edge, which the
        // snap moves by up to a pixel.
        lineWidth / 2 + 1,
        // An array too small to tell its members apart, as one box.
        ([left, top, right, bottom]) => {
          const snap = (value) => style.snap(value, lineWidth);
          context.rect(
            snap(left),
            snap(top),
            Math.max(snap(right) - snap(left), 1),
            Math.max(snap(bottom) - snap(top), 1),
          );
          drawn = true;
        },
      );
      // A layer of labels alone, or of nothing on the canvas, has no path.
      if (!drawn) return;
      style.fill(context, layer);
      style.stroke(context, layer, lineWidth);
    });
    // A label's text, at a fixed size on the screen whatever the zoom, may
    // reach a character's width for each of its characters from its anchor,
    // and a line's height.
    const character = LABEL_SIZE * view.ratio;
    walk(
      view,
      (structure) => structure.labelled,
      (structure, matrix) => {
        for (const label of structure.labels) {
          const layer = data.layers[label.layer];
          if (!layer.visible) continue;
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
          style.label(
            context,
            layer,
            label,
            style.snap(x, lineWidth),
            style.snap(y, lineWidth),
            view.ratio,
          );
        }
      },
      data.labelLength * character,
    );
  }

  // Scales and centres the view so that the whole layout shows, with a
  // margin.
  function fit(view) {
    const { canvas, data } = view;
    const margin = MARGIN * view.ratio;
    const [x0, y0, x1, y1] = data.extent || [0, 0, 0, 0];
    const width = Math.max(x1 - x0, 1);
    const height = Math.max(y1 - y0, 1);
    view.scale = Math.max(
      Math.min(
        (canvas.width - 2 * margin) / width,
        (canvas.height - 2 * margin) / height,
      ),
      Number.MIN_VALUE,
    );
    view.x = canvas.width / 2 - ((x0 + x1) / 2) * view.scale;
    view.y = canvas.height / 2 + ((y0 + y1) / 2) * view.scale;
  }

  // Scales the view by `factor` about the device point (px, py), which
  // stays where it is.
  function zoom(view, factor, px, py) {
    view.x = px - (px - view.x) * factor;
    view.y = py - (py - view.y) * factor;
    view.scale *= factor;
  }

  // The layout's point, in µm, under the device point (px, py).
  function micrometres(view, px, py) {
    const unit = view.data.unit;
    return [
      ((px - view.x) / view.scale) * unit,
      ((view.y - py) / view.scale) * unit,
    ];
  }

  // Sizes the canvas to its box at the screen's pixel density, keeping the
  // layout's point at its centre where it was.
  function resize(view) {
    const { canvas } = view;
    const ratio = view.window.devicePixelRatio || 1;
    const width = Math.max(1, Math.round(canvas.clientWidth * ratio));
    const height = Math.max(1, Math.round(canvas.clientHeight * ratio));
    if (
      canvas.width === width &&
      canvas.height === height &&
      view.ratio === ratio
    ) {
      return;
    }
    const centre = [
      (canvas.width / 2 - view.x) / view.scale,
      (canvas.height / 2 - view.y) / view.scale,
    ];
    const scale = view.scale * (ratio / view.ratio);
    canvas.width = width;
    canvas.height = height;
    view.ratio = ratio;
    if (view.fitted) {
      fit(view);
    } else {
      view.scale = scale;
      view.x = width / 2 - centre[0] * scale;
      view.y = height / 2 - centre[1] * scale;
    }
  }

  // Draws the view at the next frame, once however often it is asked.
  function request(view) {
    const frame = view.window.requestAnimationFrame;
    if (!frame) {
      draw(view);
      return;
    }
    if (view.pending) return;
    view.pending = true;
    frame.call(view.window, () => {
      view.pending = false;
      draw(view);
    });
  }

  // The device point of a mouse event on the canvas.
  function devicePoint(view, event) {
    const box = view.canvas.getBoundingClientRect();
    return [
      (event.clientX - box.left) * view.ratio,
      (event.clientY - box.top) * view.ratio,
    ];
  }

  // The layers' list: a checkbox for each layer, with its colours and its
  // name, which shows and hides it.
  function listLayers(view, list) {
    const document = list.ownerDocument;
    view.data.layers.forEach((layer) => {
      const item = document.createElement("li");
      const label = document.createElement("label");
      const box = document.createElement("input");
      box.type = "checkbox";
      box.checked = layer.visible;
      box.addEventListener("change", () => {
        layer.visible = box.checked;
        request(view);
      });
      const swatch = document.createElement("span");
      swatch.className = "swatch";
      swatch.style.background = layer.fill;
      swatch.style.borderColor = layer.frame;
      label.append(box, swatch, document.createTextNode(layer.name));
      item.append(label);
      list.append(item);
    });
  }

  // Starts the view whose root element holds the script element given.
  function start(script) {
    const root = script.parentElement;
    const own = (selector) => root.querySelector(`:scope > ${selector}`);
    const canvas = own(".frame > canvas");
    const readout = own(".bar > .readout");
    const document = root.ownerDocument;
    const view = {
      window: document.defaultView,
      canvas,
      context: canvas.getContext("2d"),
      data: decode(
        JSON.parse(own('script[type="application/json"]').textContent),
      ),
      ratio: 1,
      scale: 1,
      x: 0,
      y: 0,
      fitted: true,
      pending: false,
    };
    listLayers(view, own(".layers"));

    own(".bar > .fit").addEventListener("click", () => {
      view.fitted = true;
      fit(view);
      request(view);
    });
    canvas.addEventListener(
      "wheel",
      (event) => {
        event.preventDefault();
        const lines = event.deltaMode === 1 ? 16 : 1;
        const [px, py] = devicePoint(view, event);
        view.fitted = false;
        zoom(view, Math.exp(-event.deltaY * lines * 0.002), px, py);
        request(view);
      },
      { passive: false },
    );
    let drag = null;
    canvas.addEventListener("mousedown", (event) => {
      drag = [event.clientX, event.clientY];
      canvas.style.cursor = "grabbing";
      event.preventDefault();
    });
    // Pans by a move of the pointer while it drags, once for each event,
    // which the canvas sees before the window.
    let panned = null;
    const pan = (event) => {
      if (!drag || event === panned) return;
      panned = event;
      view.x += (event.clientX - drag[0]) * view.ratio;
      view.y += (event.clientY - drag[1]) * view.ratio;
      drag = [event.clientX, event.clientY];
      view.fitted = false;
      request(view);
    };
    view.window.addEventListener("mousemove", pan);
    view.window.addEventListener("mouseup", () => {
      drag = null;
      canvas.style.cursor = "";
    });
    canvas.addEventListener("mousemove", (event) => {
      // The pan first, so that the readout is of where the layout now is.
      pan(event);
      const [x, y] = micrometres(view, ...devicePoint(view, event));
      readout.textContent = `x ${x.toFixed(3)} µm, y ${y.toFixed(3)} µm`;
    });
    canvas.addEventListener("mouseleave", () => {
      readout.textContent = "";
    });

    resize(view);
    fit(view);
    draw(view);
    const again = () => {
      resize(view);
      request(view);
    };
    if (view.window.ResizeObserver) {
      new view.window.ResizeObserver(again).observe(canvas);
    } else {
      view.window.addEventListener("resize", again);
    }
    // A change of the screen's pixel density, as when the window moves to
    // another screen or the page zooms, which no box's size need show.
    const watchDensity = () => {
      if (!view.window.matchMedia) return;
      const ratio = view.window.devicePixelRatio || 1;
      const query = view.window.matchMedia(`(resolution: ${ratio}dppx)`);
      const changed = () => {
        query.removeEventListener("change", changed);
        again();
        watchDensity();
      };
      query.addEventListener("change", changed);
    };
    watchDensity();
  }

  if (typeof document !== "undefined" && document.currentScript) {
    start(document.currentScript);
  }
})();
