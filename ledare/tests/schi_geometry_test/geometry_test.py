"""End-to-end tests for geometry `.schi` blocks, renders, and CLI tools."""

from __future__ import annotations

import argparse
import pathlib
import subprocess
import sys
import tempfile

from python.runfiles import runfiles


def _rlocate(rf: runfiles._Runfiles, path: str) -> pathlib.Path:
    resolved = rf.Rlocation(path)
    assert resolved is not None, f"missing runfile: {path}"
    return pathlib.Path(resolved)


def _run(
    cmd: list[str], *, stdin_text: str | None = None
) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        cmd,
        input=stdin_text,
        text=True,
        capture_output=True,
        check=False,
    )


def _find_rendered(files: list[pathlib.Path], suffix: str) -> pathlib.Path:
    matches = [p for p in files if p.name.endswith(suffix)]
    assert len(matches) == 1, (
        f"expected 1 file ending in {suffix}, got {[p.name for p in files]}"
    )
    return matches[0]


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--stage-geom-schi", required=True)
    parser.add_argument("--stage-ascii-schi", required=True)
    parser.add_argument("--chain-geom-schi", required=True)
    parser.add_argument("--chain-ascii-schi", required=True)
    parser.add_argument("--stage-descriptors", required=True)
    parser.add_argument("--chain-descriptors", required=True)
    parser.add_argument("--stage-sky130A-params", required=True)
    parser.add_argument("--chain-sky130A-params", required=True)
    parser.add_argument("--sky130A-pdk-descriptor", required=True)
    parser.add_argument("--stage-sky130A-symbol", required=True)
    parser.add_argument("--stage-sky130A-scene", required=True)
    parser.add_argument("--chain-sky130A-scene", required=True)
    parser.add_argument("--ascii-stage-sky130A-scene", required=True)
    parser.add_argument("--schi-convert", required=True)
    parser.add_argument("--schi-declarations", required=True)
    parser.add_argument("--schi-fmt", required=True)
    parser.add_argument("--schi-places", required=True)
    parser.add_argument("--schi-shift", required=True)
    parser.add_argument("--script-circuit", required=True)
    parser.add_argument("--schematic-svg", required=True)
    parser.add_argument("--stage-render-files", nargs="+", required=True)
    parser.add_argument("--stage-long-render-files", nargs="+", required=True)
    parser.add_argument("--chain-render-files", nargs="+", required=True)
    parser.add_argument("--golden-stage-svg", required=True)
    parser.add_argument("--golden-stage-symbol-svg", required=True)
    parser.add_argument("--golden-chain-svg", required=True)
    parser.add_argument("--golden-chain-symbol-svg", required=True)
    parser.add_argument("--circuit-pair", action="append", default=[])
    parser.add_argument("--images-pair", action="append", default=[])
    args = parser.parse_args(argv)

    rf = runfiles.Create()
    assert rf is not None

    # 1. Byte-identical schematic_circuit.binpb and net_images.binpb between
    # geometry and ASCII forms on both sky130A and gf180mcuD.
    stage_sky130a_circuit: pathlib.Path | None = None
    chain_sky130a_circuit: pathlib.Path | None = None
    for spec in args.circuit_pair:
        block, pdk, geom_rloc, ascii_rloc = spec.split(":", 3)
        geom_path = _rlocate(rf, geom_rloc)
        ascii_path = _rlocate(rf, ascii_rloc)
        geom_bytes = geom_path.read_bytes()
        ascii_bytes = ascii_path.read_bytes()
        assert geom_bytes, f"{block} ({pdk}) geometry circuit is empty"
        assert geom_bytes == ascii_bytes, (
            f"{block} ({pdk}) geometry schematic_circuit.binpb differs from ASCII reference"
        )
        if block == "stage" and pdk == "sky130A":
            stage_sky130a_circuit = geom_path
        elif block == "chain" and pdk == "sky130A":
            chain_sky130a_circuit = geom_path

    for spec in args.images_pair:
        block, pdk, geom_rloc, ascii_rloc = spec.split(":", 3)
        geom_bytes = _rlocate(rf, geom_rloc).read_bytes()
        ascii_bytes = _rlocate(rf, ascii_rloc).read_bytes()
        assert geom_bytes == ascii_bytes, (
            f"{block} ({pdk}) geometry net_images.binpb differs from ASCII reference"
        )

    assert stage_sky130a_circuit is not None
    assert chain_sky130a_circuit is not None

    # 2. Golden SVG tests + valid PNG checks for stage, stage_long, and chain.
    stage_renders = [_rlocate(rf, p) for p in args.stage_render_files]
    stage_long_renders = [_rlocate(rf, p) for p in args.stage_long_render_files]
    chain_renders = [_rlocate(rf, p) for p in args.chain_render_files]

    golden_checks = [
        (
            _find_rendered(stage_renders, "stage_sky130A_schematic.svg"),
            _rlocate(rf, args.golden_stage_svg),
        ),
        (
            _find_rendered(stage_renders, "stage_sky130A_symbol.svg"),
            _rlocate(rf, args.golden_stage_symbol_svg),
        ),
        (
            _find_rendered(chain_renders, "chain_sky130A_schematic.svg"),
            _rlocate(rf, args.golden_chain_svg),
        ),
        (
            _find_rendered(chain_renders, "chain_sky130A_symbol.svg"),
            _rlocate(rf, args.golden_chain_symbol_svg),
        ),
    ]
    for actual_path, golden_path in golden_checks:
        actual = actual_path.read_text(encoding="utf-8")
        expected = golden_path.read_text(encoding="utf-8")
        assert actual == expected, (
            f"rendered SVG {actual_path.name} differs from golden {golden_path.name}"
        )

    png_magic = b"\x89PNG\r\n\x1a\n"
    for rendered_group in (stage_renders, stage_long_renders, chain_renders):
        pngs = [p for p in rendered_group if p.suffix == ".png"]
        assert len(pngs) == 2, f"expected 2 PNG outputs, got {[p.name for p in pngs]}"
        for png in pngs:
            data = png.read_bytes()
            assert data.startswith(png_magic), f"{png.name} is not a valid PNG"
            assert len(data) > 500, (
                f"{png.name} is suspiciously small ({len(data)} bytes)"
            )

    # 3. schematic_svg fails cleanly on an unported ASCII block's empty Scene.
    schematic_svg = _rlocate(rf, args.schematic_svg)
    ascii_scene = _rlocate(rf, args.ascii_stage_sky130A_scene)
    with tempfile.TemporaryDirectory() as tmpdir:
        tmp = pathlib.Path(tmpdir)
        bad_svg = tmp / "ascii.svg"
        res = _run([str(schematic_svg), f"--scene={ascii_scene}", f"--out={bad_svg}"])
        assert res.returncode == 1, (
            f"expected exit 1 on empty ASCII scene, got {res.returncode}"
        )
        assert "ASCII `drawing`" in res.stderr, f"unexpected stderr: {res.stderr}"

        # 4. schi_fmt confirms canonical formatting of stage.schi and chain.schi.
        schi_fmt = _rlocate(rf, args.schi_fmt)
        for schi_rloc in (args.stage_geom_schi, args.chain_geom_schi):
            schi_path = _rlocate(rf, schi_rloc)
            text = schi_path.read_text(encoding="utf-8")
            fmt_res = _run([str(schi_fmt), f"--name={schi_path.name}"], stdin_text=text)
            assert fmt_res.returncode == 0, (
                f"schi_fmt failed on {schi_path.name}: {fmt_res.stderr}"
            )
            assert fmt_res.stdout == text, (
                f"{schi_path.name} is not canonically formatted"
            )

        # 5. schi_shift moves coordinates >= from cleanly and refuses negative shifts.
        schi_shift = _rlocate(rf, args.schi_shift)
        stage_geom_path = _rlocate(rf, args.stage_geom_schi)
        shift_ok = _run(
            [
                str(schi_shift),
                "--axis=x",
                "--from=10",
                "--by=4",
                f"--file={stage_geom_path}",
            ]
        )
        assert shift_ok.returncode == 0, f"schi_shift failed: {shift_ok.stderr}"
        assert 'inp("vin", at = (4, 14))' in shift_ok.stdout
        assert 'out("vout", at = (22, 10))' in shift_ok.stdout
        assert "at = (14, 14)" in shift_ok.stdout
        assert "at = (14, 6)" in shift_ok.stdout
        # Output is already canonical.
        fmt_shifted = _run([str(schi_fmt)], stdin_text=shift_ok.stdout)
        assert fmt_shifted.returncode == 0 and fmt_shifted.stdout == shift_ok.stdout

        shift_neg = _run(
            [
                str(schi_shift),
                "--axis=x",
                "--from=0",
                "--by=-10",
                f"--file={stage_geom_path}",
            ]
        )
        assert shift_neg.returncode == 1, (
            "expected schi_shift to refuse negative coordinates"
        )
        assert "negative" in shift_neg.stderr

        # 6. schi_places prints symbol, ports, parts, pins, and wire bends for
        # stage and chain (using child symbol).
        schi_places = _rlocate(rf, args.schi_places)
        stage_desc = _rlocate(rf, args.stage_descriptors)
        chain_desc = _rlocate(rf, args.chain_descriptors)
        stage_params = _rlocate(rf, args.stage_sky130A_params)
        chain_params = _rlocate(rf, args.chain_sky130A_params)
        stage_symbol = _rlocate(rf, args.stage_sky130A_symbol)
        chain_geom_path = _rlocate(rf, args.chain_geom_schi)

        places_stage = _run(
            [
                str(schi_places),
                f"--script={stage_geom_path}",
                "--name=stage.schi",
                f"--descriptors={stage_desc}",
                "--message=ledare.tests.schi_geometry_test.StageParameters",
                f"--parameters={stage_params}",
            ]
        )
        assert places_stage.returncode == 0, (
            f"schi_places stage failed: {places_stage.stderr}"
        )
        assert "module stage" in places_stage.stdout
        assert "symbol: box (-3, -3)..(3, 3)" in places_stage.stdout
        assert "M1 (nmos core 2/0.5)" in places_stage.stdout
        assert (
            "box (8, 12)..(10, 16) text_room (10, 12)..(13, 16)" in places_stage.stdout
        )
        assert "wire vout:" in places_stage.stdout

        places_chain = _run(
            [
                str(schi_places),
                f"--script={chain_geom_path}",
                "--name=chain.schi",
                f"--descriptors={chain_desc}",
                "--message=ledare.tests.schi_geometry_test.ChainParameters",
                f"--parameters={chain_params}",
                f"--child=stage={stage_sky130a_circuit}",
                f"--child-symbol=stage={stage_symbol}",
            ]
        )
        assert places_chain.returncode == 0, (
            f"schi_places chain failed: {places_chain.stderr}"
        )
        assert "X1 (instance stage) at (10, 10)" in places_chain.stdout
        assert "X2 (instance stage) at (22, 10)" in places_chain.stdout
        assert "wire mid: (13, 10) -> (19, 10)" in places_chain.stdout

        # 7. schi_convert converts ASCII stage.schi and chain.schi into valid
        # geometry files that pass full scene checks AND compile to
        # byte-identical circuits!
        schi_convert = _rlocate(rf, args.schi_convert)
        schi_decl = _rlocate(rf, args.schi_declarations)
        script_circuit = _rlocate(rf, args.script_circuit)
        pdk_desc = _rlocate(rf, args.sky130A_pdk_descriptor)

        stage_ascii_path = _rlocate(rf, args.stage_ascii_schi)
        conv_stage_schi = tmp / "stage.schi"
        conv_res = _run(
            [
                str(schi_convert),
                f"--script={stage_ascii_path}",
                "--name=stage.schi",
                f"--descriptors={stage_desc}",
                "--message=ledare.tests.schi_geometry_test.StageParameters",
                f"--parameters={stage_params}",
                f"--output={conv_stage_schi}",
            ]
        )
        assert conv_res.returncode == 0, f"schi_convert stage failed: {conv_res.stderr}"
        conv_stage_decl = tmp / "stage_decl.binpb"
        conv_stage_scene = tmp / "stage_scene.binpb"
        conv_stage_sym = tmp / "stage_sym.binpb"
        decl_res = _run(
            [
                str(schi_decl),
                f"--script={conv_stage_schi}",
                "--name=stage.schi",
                f"--descriptors={stage_desc}",
                "--message=ledare.tests.schi_geometry_test.StageParameters",
                f"--parameters={stage_params}",
                f"--output={conv_stage_decl}",
                f"--scene={conv_stage_scene}",
                f"--symbol={conv_stage_sym}",
            ]
        )
        assert decl_res.returncode == 0, (
            f"converted stage failed declare_with_scene: {decl_res.stdout}\n{decl_res.stderr}"
        )
        conv_stage_circ = tmp / "stage_circ.binpb"
        conv_stage_imgs = tmp / "stage_imgs.binpb"
        fin_res = _run(
            [
                str(script_circuit),
                f"--declarations={conv_stage_decl}",
                f"--script={conv_stage_schi}",
                f"--pdk-descriptor={pdk_desc}",
                f"--circuit={conv_stage_circ}",
                f"--images={conv_stage_imgs}",
            ]
        )
        assert fin_res.returncode == 0, (
            f"script_circuit converted stage failed: {fin_res.stderr}"
        )
        assert conv_stage_circ.read_bytes() == stage_sky130a_circuit.read_bytes(), (
            "schi_convert stage circuit differs from original ASCII circuit"
        )

        chain_ascii_path = _rlocate(rf, args.chain_ascii_schi)
        conv_chain_schi = tmp / "chain.schi"
        conv_chain_res = _run(
            [
                str(schi_convert),
                f"--script={chain_ascii_path}",
                "--name=chain.schi",
                f"--descriptors={chain_desc}",
                "--message=ledare.tests.schi_geometry_test.ChainParameters",
                f"--parameters={chain_params}",
                f"--child=stage={stage_sky130a_circuit}",
                f"--child-symbol=stage={stage_symbol}",
                f"--output={conv_chain_schi}",
            ]
        )
        assert conv_chain_res.returncode == 0, (
            f"schi_convert chain failed: {conv_chain_res.stderr}"
        )
        conv_chain_decl = tmp / "chain_decl.binpb"
        conv_chain_scene = tmp / "chain_scene.binpb"
        conv_chain_sym = tmp / "chain_sym.binpb"
        decl_chain_res = _run(
            [
                str(schi_decl),
                f"--script={conv_chain_schi}",
                "--name=chain.schi",
                f"--descriptors={chain_desc}",
                "--message=ledare.tests.schi_geometry_test.ChainParameters",
                f"--parameters={chain_params}",
                f"--child=stage={stage_sky130a_circuit}",
                f"--child-symbol=stage={stage_symbol}",
                f"--output={conv_chain_decl}",
                f"--scene={conv_chain_scene}",
                f"--symbol={conv_chain_sym}",
            ]
        )
        assert decl_chain_res.returncode == 0, (
            f"converted chain failed declare_with_scene: {decl_chain_res.stdout}\n"
            f"{decl_chain_res.stderr}"
        )
        conv_chain_circ = tmp / "chain_circ.binpb"
        conv_chain_imgs = tmp / "chain_imgs.binpb"
        fin_chain_res = _run(
            [
                str(script_circuit),
                f"--declarations={conv_chain_decl}",
                f"--script={conv_chain_schi}",
                f"--pdk-descriptor={pdk_desc}",
                f"--child=stage={stage_sky130a_circuit}",
                f"--circuit={conv_chain_circ}",
                f"--images={conv_chain_imgs}",
            ]
        )
        assert fin_chain_res.returncode == 0, (
            f"script_circuit converted chain failed: {fin_chain_res.stderr}"
        )
        assert conv_chain_circ.read_bytes() == chain_sky130a_circuit.read_bytes(), (
            "schi_convert chain circuit differs from original ASCII circuit"
        )

    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
