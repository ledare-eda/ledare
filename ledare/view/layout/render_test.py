# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

from __future__ import annotations

import io
import os
import shutil
import struct
import subprocess
import tempfile
import unittest
import xml.etree.ElementTree as ET
from contextlib import redirect_stderr
from pathlib import Path

import gdstk
import klayout.lay as klay
from python.runfiles import runfiles

from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.view.layout import render

_PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"


def _png_size(path: Path) -> tuple[int, int]:
    data = path.read_bytes()
    if not data.startswith(_PNG_SIGNATURE):
        raise AssertionError(f"{path} is not a PNG")
    # The IHDR chunk comes first: length, type, then width and height.
    width, height = struct.unpack(">II", data[16:24])
    return width, height


class RenderTest(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.dir = Path(directory.name)
        # A 4 x 2 um metal 1 rectangle (SKY130's 68/20) in "top", and a
        # 1 x 1 um one in "other".
        library = gdstk.Library(unit=1e-6, precision=1e-9)
        top = library.new_cell("top")
        top.add(gdstk.rectangle((0, 0), (4, 2), layer=68, datatype=20))
        other = library.new_cell("other")
        other.add(gdstk.rectangle((0, 0), (1, 1), layer=68, datatype=20))
        self.gds = self.dir / "layout.gds"
        library.write_gds(self.gds)

    def _render(self, *args: str) -> Path:
        out = self.dir / "images" / "layout.png"
        argv = [
            f"--gds={self.gds}",
            f"--pdk-manifest={pdk_testing.manifest_path('sky130A')}",
            f"--out={out}",
            *args,
        ]
        self.assertEqual(render.main(argv), 0)
        return out

    def test_image_has_the_layout_s_aspect_ratio(self) -> None:
        self.assertEqual(
            _png_size(self._render("--size=400", "--cell=top")), (400, 200)
        )

    def test_window_is_shown_exactly(self) -> None:
        out = self._render("--size=300", "--cell=top", "--window=0,0,1,3")
        self.assertEqual(_png_size(out), (100, 300))

    def test_cell(self) -> None:
        self.assertEqual(_png_size(self._render("--size=50", "--cell=other")), (50, 50))

    def test_missing_cell(self) -> None:
        with self.assertRaisesRegex(ValueError, "no cell 'missing'.*other, top"):
            self._render("--cell=missing")

    def test_several_top_cells(self) -> None:
        with self.assertRaisesRegex(ValueError, r"2 top cells \(other, top\)"):
            self._render()

    def test_bad_size(self) -> None:
        with self.assertRaises(SystemExit):
            self._render("--cell=top", "--size=0")

    def test_stale_pdk_flag_is_not_abbreviated(self) -> None:
        stderr = io.StringIO()
        with redirect_stderr(stderr), self.assertRaises(SystemExit) as exited:
            render.main(
                [
                    f"--gds={self.gds}",
                    "--pdk=sky130A",
                    f"--out={self.dir / 'out.png'}",
                ]
            )
        self.assertEqual(exited.exception.code, 2)
        self.assertIn("--pdk-manifest", stderr.getvalue())
        stderr = io.StringIO()
        with redirect_stderr(stderr), self.assertRaises(SystemExit) as exited:
            render.main(
                [
                    f"--gds={self.gds}",
                    f"--pdk-manifest={pdk_testing.manifest_path('sky130A')}",
                    "--pdk=sky130A",
                    f"--out={self.dir / 'out.png'}",
                ]
            )
        self.assertEqual(exited.exception.code, 2)
        self.assertIn("unrecognized arguments: --pdk=sky130A", stderr.getvalue())

    def test_pin_visibility_preserves_all_other_layer_properties(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
        view = klay.LayoutView()
        view.load_layout(str(self.gds), True)
        view.load_layer_props(str(pdk_lib.layer_properties_path(pdk)))
        before = self.dir / "before.lyp"
        after = self.dir / "after.lyp"
        view.save_layer_props(str(before))
        render._show_pin_layers(view, pdk)
        view.save_layer_props(str(after))
        expected = ET.parse(before).getroot()
        pins = {
            f"{layer.pin.layer}/{layer.pin.datatype}"
            for layer in pdk.descriptor.layout.layers
            if layer.HasField("pin")
        }
        enabled = set()
        for properties in expected.iter("properties"):
            source = (
                properties.findtext("source", "").rsplit(" ", 1)[-1].split("@", 1)[0]
            )
            if source in pins:
                visible = properties.find("visible")
                assert visible is not None
                self.assertEqual(visible.text, "false")
                visible.text = "true"
                enabled.add(source)
        self.assertEqual(enabled, pins)
        # Compare the entire properties file, including every colour, pattern
        # and non-pin visibility flag, rather than a few selected attributes.
        self.assertEqual(ET.tostring(expected), ET.tostring(ET.parse(after).getroot()))

    def test_gf180_pin_shapes_are_visible_in_the_cli_render(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
        pin = next(
            layer.pin for layer in pdk.descriptor.layout.layers if layer.HasField("pin")
        )
        library = gdstk.Library(unit=1e-6, precision=1e-9)
        top = library.new_cell("pins")
        top.add(gdstk.rectangle((0, 0), (4, 2), layer=pin.layer, datatype=pin.datatype))
        gds = self.dir / "pins.gds"
        library.write_gds(gds)
        properties = pdk_lib.layer_properties_path(pdk)
        hidden = self.dir / "hidden.png"
        visible = self.dir / "visible.png"
        cli = self.dir / "cli.png"
        # Existing callers can still supply just the layer properties file.
        render.render(gds, properties, hidden, 100)
        render.render(gds, properties, visible, 100, pdk=pdk)
        self.assertNotEqual(hidden.read_bytes(), visible.read_bytes())
        self.assertEqual(
            render.main(
                [
                    f"--gds={gds}",
                    f"--pdk-manifest={pdk_testing.manifest_path('gf180mcuD')}",
                    f"--out={cli}",
                    "--size=100",
                ]
            ),
            0,
        )
        self.assertEqual(cli.read_bytes(), visible.read_bytes())

    def test_pdk_bound_render_wrappers_work_with_relative_paths(self) -> None:
        rf = runfiles.Create()
        assert rf is not None
        for env_var in ("SKY130A_RENDER", "GF180MCUD_RENDER"):
            with self.subTest(wrapper=env_var):
                binary = rf.Rlocation(os.environ[env_var])
                assert binary is not None
                out_rel = Path("bound") / f"{env_var.lower()}.png"
                env = dict(os.environ)
                env["BUILD_WORKING_DIRECTORY"] = str(self.dir)
                result = subprocess.run(
                    [
                        binary,
                        "--gds=layout.gds",
                        f"--out={out_rel}",
                        "--cell=top",
                        "--size=200",
                    ],
                    env=env,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(
                    result.returncode,
                    0,
                    f"stdout={result.stdout!r}\nstderr={result.stderr!r}",
                )
                self.assertEqual(_png_size(self.dir / out_rel), (200, 100))

    def test_split_pdk_layer_properties_in_other_directory(self) -> None:
        rf = runfiles.Create()
        assert rf is not None
        binary = rf.Rlocation(os.environ["SPLIT_PDK_RENDER"])
        square_lyp = rf.Rlocation(os.environ["SQUARE_LYP"])
        assert binary is not None and square_lyp is not None

        library = gdstk.Library(unit=1e-6, precision=1e-9)
        top = library.new_cell("square")
        top.add(gdstk.rectangle((0, 0), (4, 2), layer=1, datatype=0))
        gds = self.dir / "square.gds"
        library.write_gds(gds)

        expected = self.dir / "expected_square.png"
        render.render(
            gds,
            Path(square_lyp),
            expected,
            200,
            pdk=pdk_testing.load("sky130A"),
        )

        out = self.dir / "split_out.png"
        env = dict(os.environ)
        env["BUILD_WORKING_DIRECTORY"] = str(self.dir)
        result = subprocess.run(
            [
                binary,
                "--gds=square.gds",
                "--out=split_out.png",
                "--size=200",
            ],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(
            result.returncode,
            0,
            f"stdout={result.stdout!r}\nstderr={result.stderr!r}",
        )
        self.assertEqual(out.read_bytes(), expected.read_bytes())

    def test_repeated_pdk_manifest_is_rejected(self) -> None:
        sky_manifest = str(pdk_testing.manifest_path("sky130A"))
        gf_manifest = str(pdk_testing.manifest_path("gf180mcuD"))
        stderr = io.StringIO()
        with redirect_stderr(stderr), self.assertRaises(SystemExit) as exited:
            render.main(
                [
                    f"--gds={self.gds}",
                    f"--pdk-manifest={sky_manifest}",
                    f"--pdk-manifest={gf_manifest}",
                    f"--out={self.dir / 'out.png'}",
                ]
            )
        self.assertEqual(exited.exception.code, 2)
        self.assertIn("--pdk-manifest", stderr.getvalue())
        self.assertIn("more than once", stderr.getvalue())

        rf = runfiles.Create()
        assert rf is not None
        binary = rf.Rlocation(os.environ["SKY130A_RENDER"])
        assert binary is not None
        env = dict(os.environ)
        env["BUILD_WORKING_DIRECTORY"] = str(self.dir)
        for extra in (
            [f"--pdk-manifest={gf_manifest}"],
            ["--pdk-manifest", gf_manifest],
        ):
            with self.subTest(extra=extra):
                result = subprocess.run(
                    [
                        binary,
                        "--gds=layout.gds",
                        "--out=override.png",
                        "--cell=top",
                        "--size=100",
                        *extra,
                    ],
                    env=env,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(result.returncode, 2)
                self.assertIn("--pdk-manifest", result.stderr)
                self.assertIn("more than once", result.stderr)
                self.assertFalse((self.dir / "override.png").exists())

    def test_bound_render_fails_clearly_without_runfiles_directory(self) -> None:
        rf = runfiles.Create()
        assert rf is not None
        binary = rf.Rlocation(os.environ["SKY130A_RENDER"])
        assert binary is not None

        isolated = self.dir / "manifest_only"
        isolated.mkdir()
        wrapper = isolated / "render.sh"
        shutil.copy2(binary, wrapper)
        # A runfiles manifest that names the PDK-bound wrapper, which the
        # wrapper must not take for a runfiles directory.
        manifest_entry = f"{os.environ['SKY130A_RENDER']} {binary}\n"
        env = {
            k: v
            for k, v in os.environ.items()
            if k not in ("RUNFILES_DIR", "RUNFILES_MANIFEST_FILE", "TEST_SRCDIR")
        }

        # Case 1: only `<binary>.runfiles_manifest`, no `.runfiles` directory.
        manifest_file = isolated / "render.sh.runfiles_manifest"
        manifest_file.write_text(manifest_entry, encoding="utf-8")
        result = subprocess.run(
            [str(wrapper), "--gds=layout.gds", "--out=out.png"],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("runfiles directory not found", result.stderr)

        # Case 2: `--enable_runfiles=no` layout (`<binary>.runfiles/MANIFEST`
        # exists, but the symlink tree is unpopulated).
        manifest_file.unlink()
        stub_dir = isolated / "render.sh.runfiles"
        stub_dir.mkdir()
        (stub_dir / "MANIFEST").write_text(manifest_entry, encoding="utf-8")
        stub_env = dict(env)
        stub_env["RUNFILES_DIR"] = str(stub_dir)
        stub_env["RUNFILES_MANIFEST_FILE"] = str(stub_dir / "MANIFEST")
        result = subprocess.run(
            [str(wrapper), "--gds=layout.gds", "--out=out.png"],
            env=stub_env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("runfiles directory not found", result.stderr)

    def test_bound_render_falls_back_to_own_runfiles_when_env_is_stale(self) -> None:
        rf = runfiles.Create()
        assert rf is not None
        binary = rf.Rlocation(os.environ["SKY130A_RENDER"])
        assert binary is not None

        # Locate the populated runfiles tree of this test to expose beside a
        # copied wrapper as `<wrapper>.runfiles`, while pointing RUNFILES_DIR
        # at an unrelated directory.
        runfiles_root = os.environ.get("RUNFILES_DIR") or os.environ.get("TEST_SRCDIR")
        assert runfiles_root is not None and Path(runfiles_root).is_dir()

        isolated = self.dir / "stale_env"
        isolated.mkdir()
        wrapper = isolated / "render.sh"
        shutil.copy2(binary, wrapper)
        (isolated / "render.sh.runfiles").symlink_to(Path(runfiles_root).resolve())
        unrelated = isolated / "unrelated_runfiles"
        unrelated.mkdir()

        env = {
            k: v
            for k, v in os.environ.items()
            if k not in ("RUNFILES_MANIFEST_FILE", "TEST_SRCDIR")
        }
        env["RUNFILES_DIR"] = str(unrelated)
        env["BUILD_WORKING_DIRECTORY"] = str(self.dir)

        help_result = subprocess.run(
            [str(wrapper), "--help"],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(help_result.returncode, 0, help_result.stderr)

        out = self.dir / "stale_env.png"
        render_result = subprocess.run(
            [
                str(wrapper),
                "--gds=layout.gds",
                "--out=stale_env.png",
                "--cell=top",
                "--size=100",
            ],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(render_result.returncode, 0, render_result.stderr)
        self.assertTrue(out.is_file())


if __name__ == "__main__":
    unittest.main()
