# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""End-to-end tests for geometry `.schi` blocks, renders, and CLI tools."""

from __future__ import annotations

import argparse
import hashlib
import pathlib
import subprocess
import sys

from python.runfiles import runfiles

# Pinned SHA-256 digests of the compiled circuits and net images on both PDKs,
# preserving the pre-Step-6 electrical baselines (commit 9162419ee) independently
# of the SVG goldens.
_EXPECTED_CIRCUIT_SHA256 = {
    (
        "stage",
        "gf180mcuD",
    ): "a4be680d4cb7083ea5255abc20c0c04d1e9b9f5dcd1aa388804836b6480812b6",
    (
        "stage",
        "sky130A",
    ): "1c890afaf26618ce0ac045ea88e197baba36e7e7e5836ff1509675d194ba7fa7",
    (
        "chain",
        "gf180mcuD",
    ): "894901474bc39f30ea4d70d48743fdc9f50f6382db1552fffc7a309f2d29ef73",
    (
        "chain",
        "sky130A",
    ): "b5ae9b42631a93f0973fddaf7f5afdfd3fd4e8981ea7f318e027f511c4436125",
}
_EXPECTED_IMAGES_SHA256 = {
    (
        "stage",
        "gf180mcuD",
    ): "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    (
        "stage",
        "sky130A",
    ): "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    (
        "chain",
        "gf180mcuD",
    ): "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    (
        "chain",
        "sky130A",
    ): "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
}


def _check_digests(
    rf: runfiles._Runfiles,
    specs: list[str],
    expected: dict[tuple[str, str], str],
    kind: str,
) -> None:
    seen: set[tuple[str, str]] = set()
    for spec in specs:
        block, pdk, rloc = spec.split(":", 2)
        key = (block, pdk)
        assert key in expected, f"unexpected {kind} baseline key {key}"
        seen.add(key)
        actual = hashlib.sha256(_rlocate(rf, rloc).read_bytes()).hexdigest()
        assert actual == expected[key], (
            f"{kind} SHA-256 mismatch for {block}/{pdk}: "
            f"expected {expected[key]}, got {actual}"
        )
    assert seen == set(expected), (
        f"missing {kind} baseline keys: {set(expected) - seen}"
    )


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
    parser.add_argument("--chain-geom-schi", required=True)
    parser.add_argument("--stage-descriptors", required=True)
    parser.add_argument("--chain-descriptors", required=True)
    parser.add_argument("--stage-sky130A-params", required=True)
    parser.add_argument("--chain-sky130A-params", required=True)
    parser.add_argument("--stage-sky130A-symbol", required=True)
    parser.add_argument("--stage-sky130A-circuit", required=True)
    parser.add_argument("--schi-fmt", required=True)
    parser.add_argument("--schi-places", required=True)
    parser.add_argument("--schi-shift", required=True)
    parser.add_argument("--stage-render-files", nargs="+", required=True)
    parser.add_argument("--stage-long-render-files", nargs="+", required=True)
    parser.add_argument("--chain-render-files", nargs="+", required=True)
    parser.add_argument("--golden-stage-svg", required=True)
    parser.add_argument("--golden-stage-symbol-svg", required=True)
    parser.add_argument("--golden-chain-svg", required=True)
    parser.add_argument("--golden-chain-symbol-svg", required=True)
    parser.add_argument("--circuit", action="append", default=[])
    parser.add_argument("--images", action="append", default=[])
    args = parser.parse_args(argv)

    rf = runfiles.Create()
    assert rf is not None

    # 0. Pinned electrical baselines (circuits and net images) on both PDKs.
    _check_digests(rf, args.circuit, _EXPECTED_CIRCUIT_SHA256, "circuit")
    _check_digests(rf, args.images, _EXPECTED_IMAGES_SHA256, "net_images")

    # 1. Golden SVG tests + valid PNG checks for stage, stage_long, and chain.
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

    # 2. schi_fmt confirms canonical formatting of stage.schi and chain.schi.
    schi_fmt = _rlocate(rf, args.schi_fmt)
    for schi_rloc in (args.stage_geom_schi, args.chain_geom_schi):
        schi_path = _rlocate(rf, schi_rloc)
        text = schi_path.read_text(encoding="utf-8")
        fmt_res = _run([str(schi_fmt), f"--name={schi_path.name}"], stdin_text=text)
        assert fmt_res.returncode == 0, (
            f"schi_fmt failed on {schi_path.name}: {fmt_res.stderr}"
        )
        assert fmt_res.stdout == text, f"{schi_path.name} is not canonically formatted"

    # 3. schi_shift moves coordinates >= from cleanly and refuses negative shifts.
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

    # 4. schi_places prints symbol, ports, parts, pins, and wire bends for
    # stage and chain (using child symbol).
    schi_places = _rlocate(rf, args.schi_places)
    stage_desc = _rlocate(rf, args.stage_descriptors)
    chain_desc = _rlocate(rf, args.chain_descriptors)
    stage_params = _rlocate(rf, args.stage_sky130A_params)
    chain_params = _rlocate(rf, args.chain_sky130A_params)
    stage_symbol = _rlocate(rf, args.stage_sky130A_symbol)
    stage_circuit = _rlocate(rf, args.stage_sky130A_circuit)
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
    assert "box (8, 12)..(10, 16) text_room (10, 12)..(13, 16)" in places_stage.stdout
    assert "wire vout:" in places_stage.stdout

    places_chain = _run(
        [
            str(schi_places),
            f"--script={chain_geom_path}",
            "--name=chain.schi",
            f"--descriptors={chain_desc}",
            "--message=ledare.tests.schi_geometry_test.ChainParameters",
            f"--parameters={chain_params}",
            f"--child=stage={stage_circuit}",
            f"--child-symbol=stage={stage_symbol}",
        ]
    )
    assert places_chain.returncode == 0, (
        f"schi_places chain failed: {places_chain.stderr}"
    )
    assert "X1 (instance stage) at (10, 10)" in places_chain.stdout
    assert "X2 (instance stage) at (22, 10)" in places_chain.stdout
    assert "wire mid: (13, 10) -> (19, 10)" in places_chain.stdout

    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
