"""Bounded profiles of a tiny framework fixture: cache bypass, real call
statistics, failure output, and built typed parameters passed by runfiles.
No PDK files, verification tools or simulations are needed.
"""

from __future__ import annotations

import contextlib
import io
import pstats
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from ledare.layout import cell_pb2, profile
from ledare.layout.cell import Cell
from ledare.layout.child_cells import ChildCells
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Generator, Netlist, generator, out
from ledare.units_pb2 import Length


@generator(parameters=Length, ports=[out("a", no_connect=True)])
def wire(p: Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    pass


def build(builds: list[int], p: Length, pdk: pdk_lib.Pdk) -> Layout:
    """`wire`'s layout, finished: its one wire `p` long on m1, written into
    the cell with its pin, the drawing counted in `builds`; a ValueError
    where it has no length."""
    builds.append(p.nm)
    if not p.nm:
        raise ValueError("no width")
    drawing = Layout(wire(p, pdk), pdk)
    rect = Rect(0, 0, p.nm, 1000)
    drawing.cell.add("m1", rect, "a", cell_pb2.Shape.BLOCK)
    drawing.cell.pin("a", "m1", rect)
    drawing.finish()
    return drawing


class _Drawer:
    """A drawer of `wire`'s layout (`child_cells.Drawer`), as a block's
    diagram or script is, which the profile takes whatever draws: each
    drawing `build`'s, a cell cached by the parameters and the Pdk's
    identity, as a diagram's is."""

    def __init__(self, builds: list[int]) -> None:
        self.builds = builds
        self._cache: dict[tuple[int, int], Cell] = {}

    @property
    def name(self) -> str:
        return "build"

    @property
    def schematic(self) -> Generator[Length]:
        return wire

    def __call__(
        self, parameters: Length, pdk: pdk_lib.Pdk, children: ChildCells | None = None
    ) -> Cell:
        key = (parameters.nm, id(pdk))
        if key not in self._cache:
            self._cache[key] = self.draw(parameters, pdk, children).cell
        return self._cache[key]

    def draw(
        self, parameters: Length, pdk: pdk_lib.Pdk, children: ChildCells | None = None
    ) -> Layout:
        return build(self.builds, parameters, pdk)


def _generator(builds: list[int]) -> _Drawer:
    return _Drawer(builds)


class ProfileTest(unittest.TestCase):
    def test_draws_afresh_even_with_a_cached_finished_cell(self) -> None:
        builds: list[int] = []
        generator = _generator(builds)
        params, pdk = Length(nm=2000), pdk_lib.load("gf180mcuD")
        cached = generator(params, pdk)
        stream = io.StringIO()
        for _ in range(2):
            drawn = profile.profile_draw(generator, params, pdk, stream=stream)
            self.assertIsNot(drawn.cell, cached)
            self.assertEqual(drawn.cell.proto(), cached.proto())
        self.assertEqual(builds, [2000, 2000, 2000])
        self.assertIs(generator(params, pdk), cached)
        self.assertIn("function calls", stream.getvalue())
        self.assertIn("cumulative time", stream.getvalue())

    def test_writes_full_statistics_and_honors_sort_and_limit(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory, "nested", "drawing.prof")
            builds: list[int] = []
            stream = io.StringIO()
            profile.profile_draw(
                _generator(builds),
                Length(nm=2000),
                pdk_lib.load("gf180mcuD"),
                stream=stream,
                limit=1,
                sort="calls",
                output=output,
            )
            stats = pstats.Stats(str(output))
            functions = stats.get_stats_profile().func_profiles
            self.assertIn("build", functions)
            self.assertIn("draw", functions)
            self.assertIn("finish", functions)
            self.assertIn("call count", stream.getvalue())
            self.assertIn("to 1", stream.getvalue())
            self.assertIn(f"Wrote cProfile statistics to {output}", stream.getvalue())

    def test_a_failed_draw_still_reports_and_saves_its_profile(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory, "failed.prof")
            stream = io.StringIO()
            with self.assertRaisesRegex(ValueError, "no width"):
                profile.profile_draw(
                    _generator([]),
                    Length(nm=0),
                    pdk_lib.load("gf180mcuD"),
                    stream=stream,
                    output=output,
                )
            self.assertIn("function calls", stream.getvalue())
            functions = pstats.Stats(str(output)).get_stats_profile().func_profiles
            self.assertIn("build", functions)

    def test_invalid_options_do_not_draw(self) -> None:
        builds: list[int] = []
        generator = _generator(builds)
        for limit, sort in ((0, "time"), (-1, "time"), (30, "unknown")):
            with self.subTest(limit=limit, sort=sort), self.assertRaises(ValueError):
                profile.profile_draw(
                    generator,
                    Length(nm=2000),
                    pdk_lib.load("gf180mcuD"),
                    stream=io.StringIO(),
                    limit=limit,
                    sort=sort,
                )
        self.assertEqual(builds, [])

    def test_main_loads_built_typed_parameters_and_resolves_output_path(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            built = Path(directory, "built.txtpb")
            built.write_text("nm: 3450")
            builds: list[int] = []
            # The layout that the reference names, which `references`
            # resolves, a diagram's or a script's, is the test's drawer.
            drawer = _generator(builds)
            files = mock.Mock()
            files.Rlocation.return_value = str(built)
            stream = io.StringIO()
            with (
                mock.patch.object(profile.runfiles, "Create", return_value=files),
                mock.patch.object(
                    profile.references, "resolve", return_value=drawer
                ) as resolved,
                mock.patch.dict("os.environ", BUILD_WORKING_DIRECTORY=directory),
                contextlib.redirect_stdout(stream),
            ):
                status = profile.main(
                    [
                        "--layout=fixture:generated",
                        "--parameters-file=_main/merged_parameters.txtpb",
                        "--pdk=gf180mcuD",
                        "--block=//fixture:variant",
                        "--output=results/profile.prof",
                        "--sort=time",
                        "--limit=2",
                    ]
                )
            self.assertEqual(status, 0)
            self.assertEqual(resolved.call_args.args[0], "fixture:generated")
            self.assertEqual(builds, [3450])
            files.Rlocation.assert_called_once_with("_main/merged_parameters.txtpb")
            self.assertTrue(Path(directory, "results/profile.prof").is_file())
            self.assertIn("//fixture:variant on gf180mcuD", stream.getvalue())
            self.assertIn("internal time", stream.getvalue())

    def test_cli_rejects_nonpositive_limits_before_loading_anything(self) -> None:
        for limit in ("0", "-1"):
            with (
                self.subTest(limit=limit),
                contextlib.redirect_stderr(io.StringIO()),
                self.assertRaises(SystemExit) as raised,
            ):
                profile.main(
                    [
                        "--layout=fixture:generated",
                        "--parameters-file=unused",
                        "--pdk=gf180mcuD",
                        "--block=//fixture:fixture",
                        f"--limit={limit}",
                    ]
                )
            self.assertEqual(raised.exception.code, 2)


if __name__ == "__main__":
    unittest.main()
