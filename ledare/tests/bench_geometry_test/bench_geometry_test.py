"""End-to-end parity, invariance, CLI, scene, and golden render tests for bench geometry."""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from python.runfiles import Runfiles

from ledare.spec import data_spec_pb2

_PNG_MAGIC = b"\x89PNG\r\n\x1a\n"


def _rlocation(rf: Runfiles, rpath: str) -> Path:
    resolved = rf.Rlocation(rpath)
    assert resolved is not None, f"missing runfile: {rpath}"
    path = Path(resolved)
    assert path.exists(), f"runfile path does not exist: {path}"
    return path


def _run(
    cmd: list[str],
    *,
    input_bytes: bytes | None = None,
    expect_ok: bool = True,
) -> subprocess.CompletedProcess[bytes]:
    result = subprocess.run(
        cmd,
        input=input_bytes,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=False,
    )
    if expect_ok and result.returncode != 0:
        raise AssertionError(
            f"command failed ({result.returncode}): {cmd}\n"
            f"stdout:\n{result.stdout.decode(errors='replace')}\n"
            f"stderr:\n{result.stderr.decode(errors='replace')}"
        )
    if not expect_ok and result.returncode == 0:
        raise AssertionError(
            f"command unexpectedly succeeded: {cmd}\n"
            f"stdout:\n{result.stdout.decode(errors='replace')}"
        )
    return result


def _plan_requests(
    spec_runner: Path,
    bench: Path,
    spec: Path,
    descriptors: Path,
    block_under_test: Path,
    operating_point_desc: Path,
    out_file: Path,
) -> bytes:
    _run(
        [
            str(spec_runner),
            "plan",
            f"--bench={bench}",
            f"--spec={spec}",
            f"--descriptors={descriptors}",
            "--parameters-type=ledare.tests.bench_geometry_test.InvParameters",
            "--requirements-type=ledare.NoRequirements",
            f"--block={block_under_test}",
            "--stages=1",
            f"--type=operating_point={operating_point_desc}",
            f"--requests=operating_point={out_file}",
        ]
    )
    return out_file.read_bytes()


def _test_request_parity(args: argparse.Namespace, rf: Runfiles, tmp: Path) -> None:
    ascii_manifest = _rlocation(rf, args.ascii_manifest).read_bytes()
    geom_manifest = _rlocation(rf, args.geom_manifest).read_bytes()
    assert ascii_manifest == geom_manifest, (
        "real spec_simulations manifests differ between ASCII and geometry benches"
    )

    spec_runner = _rlocation(rf, args.spec_runner)
    ascii_bench = _rlocation(rf, args.ascii_bench)
    geom_bench = _rlocation(rf, args.geom_bench)
    spec = _rlocation(rf, args.spec)
    descriptors = _rlocation(rf, args.descriptors)
    block = _rlocation(rf, args.block_under_test)
    op_desc = _rlocation(rf, args.operating_point_desc)
    bench_convert = _rlocation(rf, args.bench_convert)
    circuit = _rlocation(rf, args.circuit)
    symbol = _rlocation(rf, args.symbol)

    ascii_req = _plan_requests(
        spec_runner,
        ascii_bench,
        spec,
        descriptors,
        block,
        op_desc,
        tmp / "ascii_req.binpb",
    )
    geom_req = _plan_requests(
        spec_runner,
        geom_bench,
        spec,
        descriptors,
        block,
        op_desc,
        tmp / "geom_req.binpb",
    )
    assert ascii_req == geom_req, (
        "planned operating_point requests differ between ASCII and geometry benches"
    )
    assert len(ascii_req) > 0, "planned requests must be non-empty"
    # Verify both `operating` and `driven` (with `driver(dut())` chain `XDRV`)
    # were planned into the byte-identical requests.
    assert b"operating" in ascii_req, (
        "planned requests did not include operating fixture"
    )
    assert b"driven" in ascii_req and b"XDRV" in ascii_req, (
        "planned requests did not include driven fixture / driver(dut())"
    )

    # Converting the ASCII bench (both with --circuit/--symbol and with inferred
    # DUT pins) must produce byte-identical planned requests too.
    conv_with_circuit = tmp / "converted_circuit.bench"
    conv_with_circuit.write_bytes(
        _run(
            [
                str(bench_convert),
                f"--bench={ascii_bench}",
                f"--circuit={circuit}",
                f"--symbol={symbol}",
            ]
        ).stdout
    )
    conv_req = _plan_requests(
        spec_runner,
        conv_with_circuit,
        spec,
        descriptors,
        block,
        op_desc,
        tmp / "conv_req.binpb",
    )
    assert conv_req == ascii_req, (
        "bench_convert (--circuit) did not preserve byte-identical planned requests"
    )

    conv_inferred = tmp / "converted_inferred.bench"
    conv_inferred.write_bytes(
        _run(
            [
                str(bench_convert),
                f"--bench={ascii_bench}",
            ]
        ).stdout
    )
    inferred_req = _plan_requests(
        spec_runner,
        conv_inferred,
        spec,
        descriptors,
        block,
        op_desc,
        tmp / "inferred_req.binpb",
    )
    assert inferred_req == ascii_req, (
        "bench_convert (inferred DUT ports) did not preserve byte-identical planned requests"
    )


def _test_hooks_invariance(args: argparse.Namespace, rf: Runfiles, tmp: Path) -> None:
    hooks_spec = _rlocation(rf, args.hooks_spec)
    base_data_path = _rlocation(rf, args.geom_data_spec)
    base_data = data_spec_pb2.DataSpec()
    base_data.ParseFromString(base_data_path.read_bytes())

    def run_hooks(bench_text: str, tag: str) -> bytes:
        modified = data_spec_pb2.DataSpec()
        modified.CopyFrom(base_data)
        modified.bench = bench_text
        in_path = tmp / f"hooks_in_{tag}.binpb"
        out_path = tmp / f"hooks_out_{tag}.binpb"
        in_path.write_bytes(modified.SerializeToString())
        _run([str(hooks_spec), f"--data={in_path}", f"--out={out_path}"])
        return out_path.read_bytes()

    baseline = run_hooks(base_data.bench, "base")

    # Moving coordinates, flipping/turning, rerouting wire tracks, reordering
    # labels, and changing docs must leave hooks_spec byte-identical.
    moved_bench = (
        base_data.bench.replace("(18, 12)", "(30, 20)")
        .replace("at = (4, 6)", "at = (2, 8), flip = True, turn = 180")
        .replace("y(12)", "x(14), y(16)")
        .replace('side = "right"', 'side = "bottom"')
        .replace(
            '        label("vdd", at = "VDD.p"),\n        label("vdd", at = "DUT.vdd"),',
            '        label("vdd", at = "DUT.vdd"),\n        label("vdd", at = "VDD.p"),',
        )
    )
    assert moved_bench != base_data.bench
    moved_hooks = run_hooks(moved_bench, "moved")
    assert moved_hooks == baseline, (
        "hooks_spec changed on coordinate/wire/label-order edit"
    )

    # Changing actual connectivity must change hooks_spec output.
    rewired_bench = base_data.bench.replace('wire("asource",', 'wire("drive_in",')
    rewired_bench = rewired_bench.replace('label("asource",', 'label("drive_in",')
    rewired_hooks = run_hooks(rewired_bench, "rewired")
    assert rewired_hooks != baseline, "hooks_spec failed to detect connectivity change"


def _test_cli_tools(args: argparse.Namespace, rf: Runfiles, tmp: Path) -> None:
    ascii_bench = _rlocation(rf, args.ascii_bench)
    geom_bench = _rlocation(rf, args.geom_bench)
    circuit = _rlocation(rf, args.circuit)
    symbol = _rlocation(rf, args.symbol)
    spec_fmt = _rlocation(rf, args.spec_fmt)
    bench_convert = _rlocation(rf, args.bench_convert)
    bench_places = _rlocation(rf, args.bench_places)
    bench_shift = _rlocation(rf, args.bench_shift)
    bench_scenes = _rlocation(rf, args.bench_scenes)
    bench_render = _rlocation(rf, args.bench_render)

    # 1. bench_convert -> spec_fmt idempotence -> bench_scenes pass.
    conv_bytes = _run(
        [
            str(bench_convert),
            f"--bench={ascii_bench}",
            "--ports=a,y,vdd,vss",
        ]
    ).stdout
    conv = tmp / "cli_conv.bench"
    conv.write_bytes(conv_bytes)
    fmt_out = _run(
        [str(spec_fmt), "--name=cli_conv.bench"], input_bytes=conv_bytes
    ).stdout
    assert fmt_out == conv_bytes, "bench_convert output is not canonical for spec_fmt"
    _run(
        [
            str(bench_scenes),
            f"--bench={conv}",
            f"--circuit={circuit}",
            f"--symbol={symbol}",
            f"--out-dir={tmp / 'conv_scenes'}",
        ]
    )
    assert sorted(os.listdir(tmp / "conv_scenes")) == [
        "driven.scene.binpb",
        "operating.scene.binpb",
    ]

    # 2. bench_places on valid geometry bench & on a bench with a broken wire.
    places_out = _run(
        [
            str(bench_places),
            f"--bench={geom_bench}",
            f"--circuit={circuit}",
            f"--symbol={symbol}",
        ]
    ).stdout.decode()
    assert "fixture operating (ground vss)" in places_out
    assert "fixture driven (ground vss)" in places_out
    assert "XDRV (instance 4×" in places_out
    assert "wire out:" in places_out

    broken_wire = tmp / "broken_wire.bench"
    broken_wire.write_text(
        geom_bench.read_text().replace(
            'wire("y", ["DUT.y", "LF.a"])', 'wire("y", ["DUT.y", y(99), "LF.a"])'
        )
    )
    places_broken = _run(
        [
            str(bench_places),
            f"--bench={broken_wire}",
            f"--circuit={circuit}",
            f"--symbol={symbol}",
            "--fixture=operating",
        ]
    ).stdout.decode()
    assert "fixture operating (ground vss)" in places_broken
    assert "wire y: ERROR:" in places_broken

    # 3. bench_shift on one fixture only -> spec_fmt -> bench_scenes pass.
    shifted_text = _run(
        [
            str(bench_shift),
            f"--bench={geom_bench}",
            "--fixture=operating",
            "--axis=x",
            "--from=18",
            "--by=4",
        ]
    ).stdout.decode()
    shifted = tmp / "shifted.bench"
    shifted.write_text(shifted_text)
    assert '"DUT": dut(at = (22, 12))' in shifted_text
    assert '"CL": capacitor(q("10 fF"), at = (52, 18))' in shifted_text
    assert 'label("out", at = (52, 12), side = "right")' in shifted_text
    # `driven` fixture was not selected so its DUT stayed at (32, 12).
    assert '"DUT": dut(at = (32, 12))' in shifted_text
    fmt_shifted = _run(
        [str(spec_fmt), "--name=shifted.bench"], input_bytes=shifted_text.encode()
    ).stdout.decode()
    assert fmt_shifted == shifted_text
    _run(
        [
            str(bench_scenes),
            f"--bench={shifted}",
            f"--circuit={circuit}",
            f"--symbol={symbol}",
            f"--out-dir={tmp / 'shifted_scenes'}",
        ]
    )

    # 4. bench_scenes on ASCII bench produces empty dir, and bench_render refuses it cleanly.
    ascii_scenes_dir = tmp / "ascii_scenes"
    _run(
        [
            str(bench_scenes),
            f"--bench={ascii_bench}",
            f"--circuit={circuit}",
            f"--symbol={symbol}",
            f"--out-dir={ascii_scenes_dir}",
        ]
    )
    assert os.listdir(ascii_scenes_dir) == []
    render_fail = _run(
        [
            str(bench_render),
            f"--scenes-dir={ascii_scenes_dir}",
            f"--out-dir={tmp / 'ascii_render'}",
        ],
        expect_ok=False,
    )
    assert "no geometry fixture scenes" in render_fail.stderr.decode()
    assert not (tmp / "ascii_render").exists()

    # 5. bench_scenes refuses overlapping elements with file:line:col diagnostics
    #    and writes no output files on failure — even when the first fixture
    #    (`operating`) is valid and the second fixture (`driven`) fails.
    overlap_bench = tmp / "overlap.bench"
    overlap_text = geom_bench.read_text()
    driven_vdd = (
        '        "XDRV": driver(dut(), at = (18, 12)),\n'
        '        "VDD": vsource(condition().vdd, at = (4, 6)),'
    )
    assert driven_vdd in overlap_text
    overlap_bench.write_text(
        overlap_text.replace(
            driven_vdd,
            '        "XDRV": driver(dut(), at = (18, 12)),\n'
            '        "VDD": vsource(condition().vdd, at = (32, 12)),',
            1,
        )
    )
    overlap_dir = tmp / "overlap_scenes"
    overlap_res = _run(
        [
            str(bench_scenes),
            f"--bench={overlap_bench}",
            f"--circuit={circuit}",
            f"--symbol={symbol}",
            f"--out-dir={overlap_dir}",
            "--name=overlap.bench",
        ],
        expect_ok=False,
    )
    stderr = overlap_res.stderr.decode()
    assert "overlap.bench:" in stderr, (
        f"expected file:line:col diagnostic, got:\n{stderr}"
    )
    assert "overlap or stand too close" in stderr, (
        f"expected overlap diagnostic, got:\n{stderr}"
    )
    assert not overlap_dir.exists(), (
        "failing bench_scenes must not create/populate --out-dir"
    )

    # 6. bench_scenes refuses case-only net collisions (`vdd` vs `VDD`) and
    #    pinless floating loops.
    clash_bench = tmp / "clash.bench"
    clash_bench.write_text(
        geom_bench.read_text().replace(
            'label("vdd", at = "DUT.vdd")',
            'label("VDD", at = "DUT.vdd")',
            1,
        )
    )
    clash_res = _run(
        [
            str(bench_scenes),
            f"--bench={clash_bench}",
            f"--circuit={circuit}",
            f"--symbol={symbol}",
            f"--out-dir={tmp / 'clash_scenes'}",
            "--name=clash.bench",
        ],
        expect_ok=False,
    )
    assert "differ only in case" in clash_res.stderr.decode()
    assert not (tmp / "clash_scenes").exists()

    # 7. One valid scene + one corrupt or zero-byte empty scene -> bench_render
    #    fails and leaves --out-dir uncreated.
    valid_scenes = tmp / "conv_scenes"
    mixed_scenes = tmp / "mixed_scenes"
    mixed_scenes.mkdir()
    (mixed_scenes / "a_good.scene.binpb").write_bytes(
        (valid_scenes / "operating.scene.binpb").read_bytes()
    )
    (mixed_scenes / "z_bad.scene.binpb").write_bytes(b"\xff\xff\xff\xff")
    partial_render_dir = tmp / "partial_render"
    bad_render = _run(
        [
            str(bench_render),
            f"--scenes-dir={mixed_scenes}",
            f"--out-dir={partial_render_dir}",
        ],
        expect_ok=False,
    )
    assert "invalid Scene proto" in bad_render.stderr.decode()
    assert not partial_render_dir.exists(), (
        "failing bench_render must not create or write --out-dir"
    )

    empty_mixed_scenes = tmp / "empty_mixed_scenes"
    empty_mixed_scenes.mkdir()
    (empty_mixed_scenes / "a_good.scene.binpb").write_bytes(
        (valid_scenes / "operating.scene.binpb").read_bytes()
    )
    (empty_mixed_scenes / "z_empty.scene.binpb").write_bytes(b"")
    empty_render_dir = tmp / "empty_render"
    empty_render = _run(
        [
            str(bench_render),
            f"--scenes-dir={empty_mixed_scenes}",
            f"--out-dir={empty_render_dir}",
        ],
        expect_ok=False,
    )
    assert "empty scene" in empty_render.stderr.decode()
    assert not empty_render_dir.exists(), (
        "bench_render on zero-byte Scene must not create or write --out-dir"
    )

    # 8. bench_convert refuses standalone `[spare]` and unconnected DUT pins,
    #    writing nothing to stdout; and normalizes legacy `ground = "0"`.
    spare_ascii = tmp / "spare_ascii.bench"
    spare_ascii.write_text(
        ascii_bench.read_text().replace(
            "   [vdd]     [a]     [vdd]",
            "   [vdd]     [a]     [vdd]   [spare]",
            1,
        )
    )
    spare_res = _run(
        [
            str(bench_convert),
            f"--bench={spare_ascii}",
            f"--circuit={circuit}",
        ],
        expect_ok=False,
    )
    assert "standalone labeled net" in spare_res.stderr.decode()
    assert spare_res.stdout == b""

    zero_ascii = tmp / "zero_ascii.bench"
    zero_ascii.write_text(
        ascii_bench.read_text()
        .replace(
            "      DUT([a] [y] [vdd] [vss])",
            "      DUT([a] [y] [vdd] vss)\n                         |\n                        [0]",
        )
        .replace(
            "      XDRV(a y [vdd] [vss])\n           | |\n           | *---[a]\n           |\n        [asource]",
            "      XDRV(a y [vdd] vss)\n           | |        |\n           | *---[a] [0]\n           |\n        [asource]",
        )
        .replace("[vss]", " [0] ")
        .replace('ground = "vss"', 'ground = "0"')
    )
    zero_text = _run(
        [
            str(bench_convert),
            f"--bench={zero_ascii}",
            f"--circuit={circuit}",
            f"--symbol={symbol}",
        ]
    ).stdout.decode()
    zero_out = tmp / "zero_out.bench"
    zero_out.write_text(zero_text)
    assert 'ground = "gnd"' in zero_text
    assert '"0"' not in zero_text
    _run(
        [
            str(bench_scenes),
            f"--bench={zero_out}",
            f"--circuit={circuit}",
            f"--symbol={symbol}",
            f"--out-dir={tmp / 'zero_scenes'}",
        ]
    )

    # Unconnected DUT pin (omitted from ASCII) and dangling unlabelled DUT pin
    # are both refused by bench_convert when --circuit is given, writing no stdout.
    unconn_ascii = tmp / "unconn_ascii.bench"
    unconn_ascii.write_text(
        ascii_bench.read_text().replace(
            "      DUT([a] [y] [vdd] [vss])",
            "      DUT([a] [vdd] [vss])",
            1,
        )
    )
    unconn_res = _run(
        [
            str(bench_convert),
            f"--bench={unconn_ascii}",
            f"--circuit={circuit}",
        ],
        expect_ok=False,
    )
    assert "pin `y` of `DUT` is on no net" in unconn_res.stderr.decode()
    assert unconn_res.stdout == b""

    dangling_ascii = tmp / "dangling_ascii.bench"
    dangling_ascii.write_text(
        ascii_bench.read_text().replace(
            "      DUT([a] [y] [vdd] [vss])",
            "      DUT([a] y [vdd] [vss])",
            1,
        )
    )
    dangling_res = _run(
        [
            str(bench_convert),
            f"--bench={dangling_ascii}",
            f"--circuit={circuit}",
        ],
        expect_ok=False,
    )
    assert "connected to nothing else" in dangling_res.stderr.decode()
    assert dangling_res.stdout == b""

    # Undeclared element drawn in ASCII (`[spare]--aZZb--[out]`) is refused and
    # writes nothing to stdout.
    undeclared_ascii = tmp / "undeclared_ascii.bench"
    undeclared_ascii.write_text(
        ascii_bench.read_text().replace(
            "   [y]--aLFb--[out]",
            "   [y]--aLFb--[out]\n\n   [spare]--aZZb--[out]",
            1,
        )
    )
    undeclared_res = _run(
        [
            str(bench_convert),
            f"--bench={undeclared_ascii}",
            f"--circuit={circuit}",
        ],
        expect_ok=False,
    )
    assert "`ZZ`" in undeclared_res.stderr.decode()
    assert "not declared in `elements`" in undeclared_res.stderr.decode()
    assert undeclared_res.stdout == b""

    # Empty .binpb passed as --circuit is refused (never falls back to inference).
    empty_circuit = tmp / "empty_circuit.binpb"
    empty_circuit.write_bytes(b"")
    empty_circuit_res = _run(
        [
            str(bench_convert),
            f"--bench={ascii_bench}",
            f"--circuit={empty_circuit}",
        ],
        expect_ok=False,
    )
    assert "empty `top` module" in empty_circuit_res.stderr.decode()
    assert empty_circuit_res.stdout == b""

    # bench_convert refuses unlabeled DUT connections without --circuit/--ports,
    # honors explicit `--ports=b,a`, and accepts explicitly labeled `[vss]--aDUTb--[out]`.
    unlabeled_bench = tmp / "unlabeled_dut.bench"
    unlabeled_bench.write_text(
        "two_port = fixture(\n"
        '    drawing = r"""\n'
        "   [vss]---DUT---[out]\n"
        '""",\n'
        '    ground = "vss",\n'
        "    elements = {\n"
        '        "DUT": dut(),\n'
        "    },\n"
        ")\n\n"
        "bench(measurements = {})\n"
    )
    unlabeled_res = _run(
        [
            str(bench_convert),
            f"--bench={unlabeled_bench}",
        ],
        expect_ok=False,
    )
    stderr_unlabeled = unlabeled_res.stderr.decode()
    assert "unlabeled connection" in stderr_unlabeled
    assert "--circuit" in stderr_unlabeled and "--ports" in stderr_unlabeled
    assert unlabeled_res.stdout == b""

    ba_text = _run(
        [
            str(bench_convert),
            f"--bench={unlabeled_bench}",
            "--ports=b,a",
        ]
    ).stdout.decode()
    assert 'label("vss", at = "DUT.b"),' in ba_text
    assert 'label("out", at = "DUT.a"),' in ba_text

    labeled_bench = tmp / "labeled_dut.bench"
    labeled_bench.write_text(
        unlabeled_bench.read_text().replace(
            "[vss]---DUT---[out]", "[vss]--aDUTb--[out]"
        )
    )
    ab_text = _run(
        [
            str(bench_convert),
            f"--bench={labeled_bench}",
        ]
    ).stdout.decode()
    assert 'label("vss", at = "DUT.a"),' in ab_text
    assert 'label("out", at = "DUT.b"),' in ab_text


def _test_renders_and_goldens(args: argparse.Namespace, rf: Runfiles) -> None:
    inv_render_dir = _rlocation(rf, args.inv_render_dir)
    plain_render_dir = _rlocation(rf, args.plain_render_dir)

    assert sorted(os.listdir(inv_render_dir)) == [
        "driven.png",
        "driven.svg",
        "operating.png",
        "operating.svg",
    ]
    assert sorted(os.listdir(plain_render_dir)) == [
        "operating.png",
        "operating.svg",
    ]

    checks: list[tuple[Path, Path, Path]] = [
        (
            inv_render_dir / "operating.svg",
            inv_render_dir / "operating.png",
            _rlocation(rf, args.golden_operating_svg),
        ),
        (
            inv_render_dir / "driven.svg",
            inv_render_dir / "driven.png",
            _rlocation(rf, args.golden_driven_svg),
        ),
        (
            plain_render_dir / "operating.svg",
            plain_render_dir / "operating.png",
            _rlocation(rf, args.golden_plain_svg),
        ),
    ]
    for svg_path, png_path, golden_path in checks:
        png_bytes = png_path.read_bytes()
        assert png_bytes.startswith(_PNG_MAGIC), f"{png_path} is not a valid PNG"
        assert len(png_bytes) > 1024, (
            f"{png_path} PNG unexpectedly tiny ({len(png_bytes)} B)"
        )
        actual_svg = svg_path.read_text()
        expected_svg = golden_path.read_text()
        assert actual_svg == expected_svg, (
            f"rendered SVG {svg_path.name} differs from golden {golden_path.name}"
        )


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--ascii-bench", required=True)
    parser.add_argument("--geom-bench", required=True)
    parser.add_argument("--spec", required=True)
    parser.add_argument("--descriptors", required=True)
    parser.add_argument("--circuit", required=True)
    parser.add_argument("--symbol", required=True)
    parser.add_argument("--block-under-test", required=True)
    parser.add_argument("--ascii-manifest", required=True)
    parser.add_argument("--geom-manifest", required=True)
    parser.add_argument("--geom-data-spec", required=True)
    parser.add_argument("--operating-point-desc", required=True)
    parser.add_argument("--spec-runner", required=True)
    parser.add_argument("--hooks-spec", required=True)
    parser.add_argument("--spec-fmt", required=True)
    parser.add_argument("--bench-convert", required=True)
    parser.add_argument("--bench-places", required=True)
    parser.add_argument("--bench-shift", required=True)
    parser.add_argument("--bench-scenes", required=True)
    parser.add_argument("--bench-render", required=True)
    parser.add_argument("--inv-render-dir", required=True)
    parser.add_argument("--plain-render-dir", required=True)
    parser.add_argument("--golden-operating-svg", required=True)
    parser.add_argument("--golden-driven-svg", required=True)
    parser.add_argument("--golden-plain-svg", required=True)
    args = parser.parse_args(argv)

    rf = Runfiles.Create()
    assert rf is not None
    with tempfile.TemporaryDirectory() as tmp_str:
        tmp = Path(tmp_str)
        _test_request_parity(args, rf, tmp)
        _test_hooks_invariance(args, rf, tmp)
        _test_cli_tools(args, rf, tmp)
        _test_renders_and_goldens(args, rf)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
