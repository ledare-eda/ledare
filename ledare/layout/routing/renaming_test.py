# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests `ledare/layout/routing/renaming.py`: `fingerprints` through the shared
lowering stand-in (`lower_stand_in.proxy(..., rename="reversed")`) on a real
`gf180mcuD` lowering (including `single_cuts` stated vias), plus seed tests for
zero interception, unrenamed requests, dropped `vias_found`, mismatched drawn
counts, differing fingerprints, and two-round `First -> Decision -> Drawing`."""

from __future__ import annotations

import hashlib
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import parameters_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, statements_pb2
from ledare.layout.routing import graph_pb2, renaming
from ledare.layout.routing.lowering import lower_stand_in, lowering_pb2
from ledare.layout.rows import placed_pb2
from ledare.pdk import pdk_pb2


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _rect(x0: int, y0: int, x1: int, y1: int) -> cell_pb2.Rect:
    return cell_pb2.Rect(x0=x0, y0=y0, x1=x1, y1=y1)


def _shape(layer: str, net: str, rect: cell_pb2.Rect) -> cell_pb2.Shape:
    return cell_pb2.Shape(
        layer=layer,
        rect=rect,
        net=net,
        source=cell_pb2.Shape.GENERATED,
    )


def _real_pair_request() -> lowering_pb2.LoweringRequest:
    """Two mirrored m1->m2 vias wired between anchored pins on `gf180mcuD`,
    both named in `single_cuts` so real `lower` populates `vias_found` and
    `named_cuts`."""
    pdk = pdk_pb2.Pdk.FromString(_runfile(os.environ["GF180MCUD"]).read_bytes())
    pin_specs = (
        ("src_a_bot", "m1", "a", _rect(0, 0, 600, 600)),
        ("src_a_top", "m2", "a", _rect(0, 3000, 600, 3600)),
        ("src_b_bot", "m1", "b", _rect(4000, 0, 4600, 600)),
        ("src_b_top", "m2", "b", _rect(4000, 3000, 4600, 3600)),
    )
    return lowering_pb2.LoweringRequest(
        first=lowering_pb2.Request(
            rules=pdk,
            circuit=lowering_pb2.Circuit(
                name="pair",
                module=circuit_pb2.Module(
                    name="pair",
                    ports=[circuit_pb2.Port(name="a"), circuit_pb2.Port(name="b")],
                    netlist=circuit_pb2.Netlist(nets=["a", "b"]),
                ),
            ),
            stated=[
                statements_pb2.Statement(
                    single_cuts=parameters_pb2.SingleCuts(
                        nets=["a", "b"],
                        at=["v_alpha", "v_zeta"],
                        why="keep mirror pair at one cut",
                    )
                )
            ],
            placed=lowering_pb2.Placed(
                shapes=[_shape(layer, net, r) for _, layer, net, r in pin_specs],
                extent=_rect(0, 0, 4600, 3600),
            ),
            pins=[
                placed_pb2.Pin(name=name, shape=_shape(layer, net, r))
                for name, layer, net, r in pin_specs
            ],
            graph=graph_pb2.Graph(
                nodes=[
                    graph_pb2.Node(
                        pin=graph_pb2.Pin(
                            name="p_alpha_bot",
                            source="src_a_bot",
                            native_area=graph_pb2.Pin.OFF,
                        )
                    ),
                    graph_pb2.Node(
                        pin=graph_pb2.Pin(
                            name="p_alpha_top",
                            source="src_a_top",
                            native_area=graph_pb2.Pin.OFF,
                        )
                    ),
                    graph_pb2.Node(
                        pin=graph_pb2.Pin(
                            name="p_zeta_bot",
                            source="src_b_bot",
                            native_area=graph_pb2.Pin.OFF,
                        )
                    ),
                    graph_pb2.Node(
                        pin=graph_pb2.Pin(
                            name="p_zeta_top",
                            source="src_b_top",
                            native_area=graph_pb2.Pin.OFF,
                        )
                    ),
                    graph_pb2.Node(
                        via=graph_pb2.Via(
                            name="v_alpha",
                            bottom="m1",
                            top="m2",
                            at="p_alpha_bot",
                        )
                    ),
                    graph_pb2.Node(
                        via=graph_pb2.Via(
                            name="v_zeta",
                            bottom="m1",
                            top="m2",
                            at="p_zeta_bot",
                        )
                    ),
                ],
                segments=[
                    graph_pb2.Segment(
                        name="s_alpha",
                        layer="m2",
                        start="v_alpha",
                        end="p_alpha_top",
                        direction=graph_pb2.Segment.UP,
                    ),
                    graph_pb2.Segment(
                        name="s_zeta",
                        layer="m2",
                        start="v_zeta",
                        end="p_zeta_top",
                        direction=graph_pb2.Segment.UP,
                    ),
                ],
                correspondences=[
                    graph_pb2.Correspondence(
                        name="mirror",
                        pairs=[graph_pb2.Pair(first="v_alpha", second="v_zeta")],
                        about=graph_pb2.Pair(first="p_alpha_bot", second="p_zeta_bot"),
                        transform=graph_pb2.Correspondence.MIRROR_X,
                    )
                ],
            ),
            completion=lowering_pb2.Request.RULE,
        )
    )


def _write_draw_script(path: Path, body: str) -> Path:
    path.write_text(f"#!/bin/sh\nset -eu\n{body}\n")
    path.chmod(0o755)
    return path


def _invoke_draw(
    wrapped: Path,
    request_bytes: bytes,
    *,
    vias_out: list[list[str]] | None = None,
) -> str:
    """Runs `wrapped` with `request_bytes` on stdin and hashes its stdout
    `Result.drawn.shapes` as a sorted multiset (ignoring owner names and raw
    lowering order, as `Cell.fingerprint()` does). When `vias_out` is given,
    appends `list(result.drawn.vias_found)` for that run."""
    ran = subprocess.run(
        [wrapped],
        input=request_bytes,
        capture_output=True,
        check=True,
    )
    result = lowering_pb2.Result.FromString(ran.stdout)
    assert result.WhichOneof("result") == "drawn", result
    if vias_out is not None:
        vias_out.append(list(result.drawn.vias_found))
    digest = hashlib.sha256()
    for shape_bytes in sorted(
        owned.shape.SerializeToString(deterministic=True)
        for owned in result.drawn.shapes
    ):
        digest.update(shape_bytes)
    return digest.hexdigest()


class FingerprintsTest(unittest.TestCase):
    def test_real_lower_draws_identically_with_reversed_names_and_stated_vias(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            # Fake `draw` that locates `lower` via $RUNFILES_DIR just as real
            # `draw` does, and writes `Result` to stdout.
            fake_draw = _write_draw_script(
                work / "fake_draw.sh",
                f'exec "$RUNFILES_DIR/{lower_stand_in.LOWER_RLOCATION}" - -',
            )
            request_bytes = _real_pair_request().SerializeToString()

            seen_vias: list[list[str]] = []
            first, renamed = renaming.fingerprints(
                lambda wrapped: _invoke_draw(
                    wrapped, request_bytes, vias_out=seen_vias
                ),
                draw_bin=fake_draw,
            )
            self.assertEqual(renamed, first)
            self.assertEqual(seen_vias, [["v_alpha", "v_zeta"], ["v_alpha", "v_zeta"]])

    def test_collision_avoidance_with_lower_proxy(self) -> None:
        """When the request holds an absent `single_cuts` target `"n000008"` and
        a live pin `"n000001"`, `lower_proxy` shifts aliases upward so both
        runs still draw identically with strictly reversed tokens."""
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            fake_draw = _write_draw_script(
                work / "fake_draw.sh",
                f'exec "$RUNFILES_DIR/{lower_stand_in.LOWER_RLOCATION}" - -',
            )
            req = _real_pair_request()
            req.first.stated[0].single_cuts.at.append("n000008")
            req.first.pins[0].name = "n000001"
            req.first.graph.nodes[0].pin.source = "n000001"
            request_bytes = req.SerializeToString()

            seen_vias: list[list[str]] = []
            first, renamed = renaming.fingerprints(
                lambda wrapped: _invoke_draw(
                    wrapped, request_bytes, vias_out=seen_vias
                ),
                draw_bin=fake_draw,
            )
            self.assertEqual(renamed, first)
            self.assertEqual(seen_vias, [["v_alpha", "v_zeta"], ["v_alpha", "v_zeta"]])

    def test_non_reversed_order_is_refused(self) -> None:
        """A broken proxy that maps routing names to `n<6 digits>` tokens in
        forward order instead of reversed order is refused loudly."""
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            fake_draw = _write_draw_script(
                work / "fake_draw.sh",
                f'exec "$RUNFILES_DIR/{lower_stand_in.LOWER_RLOCATION}" - -',
            )
            shape_bytes = _shape("m1", "a", _rect(0, 0, 200, 200)).SerializeToString()
            forward_proxy = work / "forward_proxy.py"
            forward_proxy.write_text(
                "import pathlib, sys\n"
                f"sys.path = {sys.path!r}\n"
                "from ledare.layout import cell_pb2\n"
                "from ledare.layout.routing.lowering import lowering_pb2\n"
                "rec = None; rename = False\n"
                "sep = sys.argv.index('--')\n"
                "for arg in sys.argv[1:sep]:\n"
                "    if arg.startswith('--record-dir='): rec = pathlib.Path(arg.split('=', 1)[1])\n"
                "    if arg == '--rename=reversed': rename = True\n"
                "req = lowering_pb2.LoweringRequest.FromString(sys.stdin.buffer.read())\n"
                "if rename:\n"
                "    # Forward order (`n000001` < `n000002`), NOT reversed.\n"
                "    req.first.graph.nodes[0].via.name = 'n000001'\n"
                "    req.first.graph.nodes[1].via.name = 'n000002'\n"
                f"s = cell_pb2.Shape.FromString({shape_bytes!r})\n"
                "res = lowering_pb2.Result(\n"
                "    drawn=lowering_pb2.Drawn(\n"
                "        shapes=[lowering_pb2.Owned(owner='', shape=s)],\n"
                "        vias_found=[n.via.name for n in req.first.graph.nodes],\n"
                "    )\n"
                ")\n"
                "rec.mkdir(parents=True, exist_ok=True)\n"
                "(rec / '0.request.binpb').write_bytes(req.SerializeToString())\n"
                "(rec / '0.flags.txt').write_text('')\n"
                "(rec / '0.result.binpb').write_bytes(res.SerializeToString())\n"
                "sys.stdout.buffer.write(res.SerializeToString())\n"
            )
            forward_launcher = _write_draw_script(
                work / "forward_proxy.sh",
                f'exec "{sys.executable}" "{forward_proxy}" "$@"',
            )
            req = lowering_pb2.LoweringRequest(
                first=lowering_pb2.Request(
                    graph=graph_pb2.Graph(
                        nodes=[
                            graph_pb2.Node(
                                via=graph_pb2.Via(name="v_alpha", bottom="m1", top="m2")
                            ),
                            graph_pb2.Node(
                                via=graph_pb2.Via(name="v_zeta", bottom="m1", top="m2")
                            ),
                        ]
                    )
                )
            ).SerializeToString()
            with self.assertRaisesRegex(
                AssertionError, "did not reverse routing name order"
            ):
                renaming.fingerprints(
                    lambda wrapped: _invoke_draw(wrapped, req),
                    draw_bin=fake_draw,
                    proxy_bin=forward_launcher,
                )

    def test_zero_interception_is_refused(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            noop_draw = _write_draw_script(work / "noop.sh", "cat >/dev/null")
            with self.assertRaisesRegex(
                AssertionError, "intercepted no lowering requests for the baseline draw"
            ):
                renaming.fingerprints(
                    lambda wrapped: (
                        subprocess.run([wrapped], input=b"", check=True),
                        "static-fp",
                    )[1],
                    draw_bin=noop_draw,
                )

    def test_unrenamed_request_is_refused(self) -> None:
        """If the proxy does not actually rename requests (simulated by a
        pass-through stand-in proxy), `fingerprints` refuses the unrenamed
        names."""
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            fake_draw = _write_draw_script(
                work / "fake_draw.sh",
                f'exec "$RUNFILES_DIR/{lower_stand_in.LOWER_RLOCATION}" - -',
            )
            # A broken proxy that ignores `--rename=reversed` and records the
            # original request untouched.
            broken_proxy = work / "broken_proxy.py"
            broken_proxy.write_text(
                "import pathlib, subprocess, sys\n"
                "real = None; rec = None; sep = sys.argv.index('--')\n"
                "for arg in sys.argv[1:sep]:\n"
                "    if arg.startswith('--real-lower='): real = arg.split('=', 1)[1]\n"
                "    if arg.startswith('--record-dir='): rec = pathlib.Path(arg.split('=', 1)[1])\n"
                "data = sys.stdin.buffer.read()\n"
                "ran = subprocess.run([real, *sys.argv[sep+1:]], input=data, capture_output=True, check=True)\n"
                "rec.mkdir(parents=True, exist_ok=True)\n"
                "(rec / '0.request.binpb').write_bytes(data)\n"
                "(rec / '0.flags.txt').write_text('')\n"
                "(rec / '0.result.binpb').write_bytes(ran.stdout)\n"
                "sys.stdout.buffer.write(ran.stdout)\n"
            )
            broken_launcher = _write_draw_script(
                work / "broken_proxy.sh",
                f'exec "{sys.executable}" "{broken_proxy}" "$@"',
            )
            request_bytes = _real_pair_request().SerializeToString()
            with self.assertRaisesRegex(AssertionError, "kept unrenamed names"):
                renaming.fingerprints(
                    lambda wrapped: _invoke_draw(wrapped, request_bytes),
                    draw_bin=fake_draw,
                    proxy_bin=broken_launcher,
                )

    def test_missing_stated_vias_in_renamed_lowering_is_refused(self) -> None:
        """A renamed lowering that draws the same shapes/fingerprint but drops
        `vias_found` (as when a statement's via names were left unrenamed) is
        refused with the expected message."""
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            fake_draw = _write_draw_script(
                work / "fake_draw.sh",
                f'exec "$RUNFILES_DIR/{lower_stand_in.LOWER_RLOCATION}" - -',
            )
            # Fake `lower`: returns identical shapes either way, populates
            # `vias_found` on the original names, and drops `vias_found` on
            # renamed tokens (`n000001`...).
            shape_bytes = _shape("m1", "a", _rect(0, 0, 200, 200)).SerializeToString()
            fake_lower_py = work / "fake_lower.py"
            fake_lower_py.write_text(
                "import sys\n"
                f"sys.path = {sys.path!r}\n"
                "from ledare.layout import cell_pb2\n"
                "from ledare.layout.routing.lowering import lowering_pb2\n"
                "req = lowering_pb2.LoweringRequest.FromString(sys.stdin.buffer.read())\n"
                "via = req.first.graph.nodes[0].via.name\n"
                f"s = cell_pb2.Shape.FromString({shape_bytes!r})\n"
                "found = [] if via.startswith('n') else [via]\n"
                "res = lowering_pb2.Result(\n"
                "    drawn=lowering_pb2.Drawn(\n"
                "        shapes=[lowering_pb2.Owned(owner=via, shape=s)],\n"
                "        vias_found=found,\n"
                "    )\n"
                ")\n"
                "sys.stdout.buffer.write(res.SerializeToString())\n"
            )
            fake_lower = _write_draw_script(
                work / "fake_lower.sh",
                f'exec "{sys.executable}" "{fake_lower_py}" "$@"',
            )
            req = lowering_pb2.LoweringRequest(
                first=lowering_pb2.Request(
                    graph=graph_pb2.Graph(
                        nodes=[
                            graph_pb2.Node(
                                via=graph_pb2.Via(name="vp", bottom="m1", top="m2")
                            )
                        ]
                    )
                )
            ).SerializeToString()
            with self.assertRaisesRegex(
                AssertionError,
                r"the renamed lowering found \[\] of the vias that the statements name, not \['n000001'\]",
            ):
                renaming.fingerprints(
                    lambda wrapped: _invoke_draw(wrapped, req),
                    draw_bin=fake_draw,
                    real_lower=fake_lower,
                )

    def test_two_round_decision_to_drawing_and_mismatch_detection(self) -> None:
        """Supports two-round `First -> Decision -> Drawing -> Drawn` draws,
        detects differing fingerprints, and refuses mismatched drawn counts."""
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            shape_a = _shape("m1", "a", _rect(0, 0, 200, 200)).SerializeToString()
            shape_b = _shape("m1", "a", _rect(0, 0, 400, 200)).SerializeToString()
            # Fake `lower` that returns `Decision` on `First` and `Drawn` on
            # `Drawing`. When `SHIFT=1` and the request is renamed, shifts the
            # drawn shape so the fingerprint differs.
            fake_lower_py = work / "fake_lower_2r.py"
            fake_lower_py.write_text(
                "import os, sys\n"
                f"sys.path = {sys.path!r}\n"
                "from ledare.layout import cell_pb2\n"
                "from ledare.layout.routing.lowering import lowering_pb2\n"
                "req = lowering_pb2.LoweringRequest.FromString(sys.stdin.buffer.read())\n"
                "if req.WhichOneof('request') == 'first':\n"
                "    out = lowering_pb2.Result(decision=lowering_pb2.Decision())\n"
                "else:\n"
                "    via = req.drawing.first.graph.nodes[0].via.name\n"
                f"    raw = {shape_b!r} if (os.environ.get('SHIFT') == '1' and via.startswith('n')) else {shape_a!r}\n"
                "    out = lowering_pb2.Result(\n"
                "        drawn=lowering_pb2.Drawn(\n"
                "            shapes=[lowering_pb2.Owned(owner=via, shape=cell_pb2.Shape.FromString(raw))],\n"
                "            vias_found=[via],\n"
                "        )\n"
                "    )\n"
                "sys.stdout.buffer.write(out.SerializeToString())\n"
            )
            fake_lower = _write_draw_script(
                work / "fake_lower_2r.sh",
                f'exec "{sys.executable}" "{fake_lower_py}" "$@"',
            )
            # Fake `draw` that runs round 1 (`First -> Decision`), then round 2
            # (`Drawing -> Drawn`), and prints the final `Result`.
            fake_draw_py = work / "fake_draw_2r.py"
            fake_draw_py.write_text(
                "import os, pathlib, subprocess, sys\n"
                f"sys.path = {sys.path!r}\n"
                "from ledare.layout.routing.lowering import lowering_pb2\n"
                f"lower = pathlib.Path(os.environ['RUNFILES_DIR']) / {lower_stand_in.LOWER_RLOCATION!r}\n"
                "first_req = lowering_pb2.LoweringRequest.FromString(sys.stdin.buffer.read())\n"
                "r1 = subprocess.run([lower, '-', '-'], input=first_req.SerializeToString(), capture_output=True, check=True)\n"
                "dec = lowering_pb2.Result.FromString(r1.stdout).decision\n"
                "draw_req = lowering_pb2.LoweringRequest(\n"
                "    drawing=lowering_pb2.Drawing(first=first_req.first, decision=dec)\n"
                ")\n"
                "r2 = subprocess.run([lower, '-', '-'], input=draw_req.SerializeToString(), capture_output=True, check=True)\n"
                "sys.stdout.buffer.write(r2.stdout)\n"
            )
            fake_draw = _write_draw_script(
                work / "fake_draw_2r.sh",
                f'exec "{sys.executable}" "{fake_draw_py}" "$@"',
            )
            req = lowering_pb2.LoweringRequest(
                first=lowering_pb2.Request(
                    graph=graph_pb2.Graph(
                        nodes=[
                            graph_pb2.Node(
                                via=graph_pb2.Via(name="vp", bottom="m1", top="m2")
                            )
                        ]
                    )
                )
            ).SerializeToString()

            first, renamed = renaming.fingerprints(
                lambda wrapped: _invoke_draw(wrapped, req),
                draw_bin=fake_draw,
                real_lower=fake_lower,
            )
            self.assertEqual(renamed, first)

            # With SHIFT=1, renamed run draws a different shape -> distinct fingerprints.
            old_shift = os.environ.get("SHIFT")
            try:
                os.environ["SHIFT"] = "1"
                first_s, renamed_s = renaming.fingerprints(
                    lambda wrapped: _invoke_draw(wrapped, req),
                    draw_bin=fake_draw,
                    real_lower=fake_lower,
                )
            finally:
                if old_shift is None:
                    os.environ.pop("SHIFT", None)
                else:
                    os.environ["SHIFT"] = old_shift
            self.assertNotEqual(renamed_s, first_s)

            # Mismatched request count between baseline (2) and renamed (4) is refused.
            calls = [0]

            def mismatch_run(wrapped: Path) -> str:
                calls[0] += 1
                fp = _invoke_draw(wrapped, req)
                if calls[0] == 2:
                    _invoke_draw(wrapped, req)
                return fp

            with self.assertRaisesRegex(
                AssertionError,
                "the renamed run issued 4 lowering request\\(s\\), not 2",
            ):
                renaming.fingerprints(
                    mismatch_run,
                    draw_bin=fake_draw,
                    real_lower=fake_lower,
                )

    def test_two_round_first_request_non_reversed_order_is_refused(self) -> None:
        """In a two-round `First -> Decision -> Drawing -> Drawn` draw, a
        broken proxy that maps round 1 (`First`) in forward order (`n000001`,
        `n000002`) while properly reversing round 2 (`Drawing`) is refused
        even though round 1 only returns `Decision`."""
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            shape_bytes = _shape("m1", "a", _rect(0, 0, 200, 200)).SerializeToString()
            bad_first_proxy = work / "bad_first_proxy.py"
            bad_first_proxy.write_text(
                "import pathlib, sys\n"
                f"sys.path = {sys.path!r}\n"
                "from ledare.layout import cell_pb2\n"
                "from ledare.layout.routing.lowering import lowering_pb2\n"
                "rec = None; rename = False\n"
                "sep = sys.argv.index('--')\n"
                "for arg in sys.argv[1:sep]:\n"
                "    if arg.startswith('--record-dir='): rec = pathlib.Path(arg.split('=', 1)[1])\n"
                "    if arg == '--rename=reversed': rename = True\n"
                "req = lowering_pb2.LoweringRequest.FromString(sys.stdin.buffer.read())\n"
                "rec.mkdir(parents=True, exist_ok=True)\n"
                "idx = len(list(rec.glob('*.request.binpb')))\n"
                "if req.WhichOneof('request') == 'first':\n"
                "    if rename:\n"
                "        # Forward order (`n000001` < `n000002`), NOT reversed.\n"
                "        req.first.graph.nodes[0].via.name = 'n000001'\n"
                "        req.first.graph.nodes[1].via.name = 'n000002'\n"
                "    raw_res = lowering_pb2.Result(decision=lowering_pb2.Decision())\n"
                "    out_res = raw_res\n"
                "else:\n"
                "    orig_vias = [n.via.name for n in req.drawing.first.graph.nodes]\n"
                "    if rename:\n"
                "        # Properly reversed order on round 2 (`n000002` > `n000001`).\n"
                "        req.drawing.first.graph.nodes[0].via.name = 'n000002'\n"
                "        req.drawing.first.graph.nodes[1].via.name = 'n000001'\n"
                f"    s = cell_pb2.Shape.FromString({shape_bytes!r})\n"
                "    raw_res = lowering_pb2.Result(\n"
                "        drawn=lowering_pb2.Drawn(\n"
                "            shapes=[lowering_pb2.Owned(owner='', shape=s)],\n"
                "            vias_found=[n.via.name for n in req.drawing.first.graph.nodes],\n"
                "        )\n"
                "    )\n"
                "    out_res = lowering_pb2.Result(\n"
                "        drawn=lowering_pb2.Drawn(\n"
                "            shapes=[lowering_pb2.Owned(owner='', shape=s)],\n"
                "            vias_found=orig_vias,\n"
                "        )\n"
                "    )\n"
                "(rec / f'{idx}.request.binpb').write_bytes(req.SerializeToString())\n"
                "(rec / f'{idx}.flags.txt').write_text('')\n"
                "(rec / f'{idx}.result.binpb').write_bytes(raw_res.SerializeToString())\n"
                "sys.stdout.buffer.write(out_res.SerializeToString())\n"
            )
            bad_first_launcher = _write_draw_script(
                work / "bad_first_proxy.sh",
                f'exec "{sys.executable}" "{bad_first_proxy}" "$@"',
            )
            fake_draw_py = work / "fake_draw_2r.py"
            fake_draw_py.write_text(
                "import os, pathlib, subprocess, sys\n"
                f"sys.path = {sys.path!r}\n"
                "from ledare.layout.routing.lowering import lowering_pb2\n"
                f"lower = pathlib.Path(os.environ['RUNFILES_DIR']) / {lower_stand_in.LOWER_RLOCATION!r}\n"
                "first_req = lowering_pb2.LoweringRequest.FromString(sys.stdin.buffer.read())\n"
                "r1 = subprocess.run([lower, '-', '-'], input=first_req.SerializeToString(), capture_output=True, check=True)\n"
                "dec = lowering_pb2.Result.FromString(r1.stdout).decision\n"
                "draw_req = lowering_pb2.LoweringRequest(\n"
                "    drawing=lowering_pb2.Drawing(first=first_req.first, decision=dec)\n"
                ")\n"
                "r2 = subprocess.run([lower, '-', '-'], input=draw_req.SerializeToString(), capture_output=True, check=True)\n"
                "sys.stdout.buffer.write(r2.stdout)\n"
            )
            fake_draw = _write_draw_script(
                work / "fake_draw_2r.sh",
                f'exec "{sys.executable}" "{fake_draw_py}" "$@"',
            )
            req = lowering_pb2.LoweringRequest(
                first=lowering_pb2.Request(
                    graph=graph_pb2.Graph(
                        nodes=[
                            graph_pb2.Node(
                                via=graph_pb2.Via(name="v_alpha", bottom="m1", top="m2")
                            ),
                            graph_pb2.Node(
                                via=graph_pb2.Via(name="v_zeta", bottom="m1", top="m2")
                            ),
                        ]
                    )
                )
            ).SerializeToString()
            with self.assertRaisesRegex(
                AssertionError,
                r"renamed lowering #0 did not reverse routing name order",
            ):
                renaming.fingerprints(
                    lambda wrapped: _invoke_draw(wrapped, req),
                    draw_bin=fake_draw,
                    proxy_bin=bad_first_launcher,
                )

    def test_mismatched_drawn_count_with_equal_request_count_is_refused(self) -> None:
        """Even when both runs issue the same number of lowering requests, a
        different number of `Drawn` results is refused."""
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            shape_bytes = _shape("m1", "a", _rect(0, 0, 200, 200)).SerializeToString()
            fake_lower_py = work / "fake_lower_mismatch_drawn.py"
            fake_lower_py.write_text(
                "import pathlib, sys\n"
                f"sys.path = {sys.path!r}\n"
                "from ledare.layout import cell_pb2\n"
                "from ledare.layout.routing.lowering import lowering_pb2\n"
                "req = lowering_pb2.LoweringRequest.FromString(sys.stdin.buffer.read())\n"
                "via = req.first.graph.nodes[0].via.name\n"
                f"counter = pathlib.Path({str(work / 'count')!r})\n"
                "n = int(counter.read_text()) if counter.exists() else 0\n"
                "counter.write_text(str(n + 1))\n"
                f"s = cell_pb2.Shape.FromString({shape_bytes!r})\n"
                "# Baseline calls 0 and 1 both return Drawn; renamed call 2 returns Decision, call 3 returns Drawn.\n"
                "if via.startswith('n') and n == 2:\n"
                "    out = lowering_pb2.Result(decision=lowering_pb2.Decision())\n"
                "else:\n"
                "    out = lowering_pb2.Result(\n"
                "        drawn=lowering_pb2.Drawn(\n"
                "            shapes=[lowering_pb2.Owned(owner=via, shape=s)],\n"
                "            vias_found=[via],\n"
                "        )\n"
                "    )\n"
                "sys.stdout.buffer.write(out.SerializeToString())\n"
            )
            fake_lower = _write_draw_script(
                work / "fake_lower_mismatch_drawn.sh",
                f'exec "{sys.executable}" "{fake_lower_py}" "$@"',
            )
            fake_draw_py = work / "fake_draw_two_calls.py"
            fake_draw_py.write_text(
                "import os, pathlib, subprocess, sys\n"
                f"lower = pathlib.Path(os.environ['RUNFILES_DIR']) / {lower_stand_in.LOWER_RLOCATION!r}\n"
                "raw = sys.stdin.buffer.read()\n"
                "subprocess.run([lower, '-', '-'], input=raw, capture_output=True, check=True)\n"
                "r2 = subprocess.run([lower, '-', '-'], input=raw, capture_output=True, check=True)\n"
                "sys.stdout.buffer.write(r2.stdout)\n"
            )
            fake_draw = _write_draw_script(
                work / "fake_draw_two_calls.sh",
                f'exec "{sys.executable}" "{fake_draw_py}" "$@"',
            )
            req = lowering_pb2.LoweringRequest(
                first=lowering_pb2.Request(
                    graph=graph_pb2.Graph(
                        nodes=[
                            graph_pb2.Node(
                                via=graph_pb2.Via(name="vp", bottom="m1", top="m2")
                            )
                        ]
                    )
                )
            ).SerializeToString()
            with self.assertRaisesRegex(
                AssertionError, r"the renamed run drew 1 lowering\(s\), not 2"
            ):
                renaming.fingerprints(
                    lambda wrapped: _invoke_draw(wrapped, req),
                    draw_bin=fake_draw,
                    real_lower=fake_lower,
                )


if __name__ == "__main__":
    unittest.main()
