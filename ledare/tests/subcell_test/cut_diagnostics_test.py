"""What a block with subcells says where a step of its own layout fails after
its front end (stick_format.md, "Subcells"): its own layout's derived source,
which those steps read, holds none of its diagram's lines where they stand in
the diagram, so the build names it `layout`, as a subcell's derived source is
named by its def, and its steps name it and a line of it, quoting the line,
never the diagram at a line that holds another statement
(ledare/layout/stick/diagram.py, `declarations`).

On `cut`'s own files on gf180mcuD, as its actions give them: the build's
derived source of its own layout is `layout`; cut.stk with a wire of its own
layout on m1, which lands on a subcell's pin on m3, which the expansion
refuses, run through stick_layout's declarations and expansion steps as the
actions run them, on the rows that the build placed of the same
declarations, and through Stick's programs alone, `stick_declarations`
writing the derived source under its name and `stick_expand` naming it by
its file; and cut.stk with the tracks over a subcell in reverse, which its
drawing step's lowering refuses, its rows placed by `place_rows`.

    cut_diagnostics_test --diagram=<rlocation> ... --stick <rlocation>...
"""

from __future__ import annotations

import argparse
import contextlib
import io
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout.stick import diagram, stick_layout

ARGUMENTS = argparse.Namespace()

# The wire of cut's own layout that the test moves to m1, below the m3 of the
# subcell `ringed`'s pin of g, where it lands.
_WIRE = 't_ag := track(wire("g", contacts(a, "g"), g_col, layer = "m4")),'


def _located(rlocation: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(rlocation) if files is not None else None
    assert found is not None, rlocation
    return Path(found)


def _built(suffix: str) -> Path:
    """The file or directory of cut's `name_gf180mcuD_stick` that ends with
    `suffix`."""
    found = [p for p in ARGUMENTS.stick if p.endswith(suffix)]
    assert len(found) == 1, (suffix, ARGUMENTS.stick)
    return _located(found[0])


def _common(path: Path) -> list[str]:
    """The flags that each of stick_layout's steps takes of the diagram at
    `path` and the variant, as cut's actions give them."""
    return [
        "--block=//ledare/tests/subcell_test:cut",
        "--variant=cut",
        "--pdk=gf180mcuD",
        f"--diagram={path}",
        f"--descriptors={_located(ARGUMENTS.descriptors)}",
        "--pdks=gf180mcuD,sky130A",
        f"--pdk-descriptors={_located(ARGUMENTS.pdk_descriptors)}",
        f"--parameters-text={_located(ARGUMENTS.parameters_text)}",
        f"--parameters={_located(ARGUMENTS.parameters)}",
        f"--circuit-in={_located(ARGUMENTS.circuit)}",
        f"--images={_located(ARGUMENTS.images)}",
        f"--pdk-descriptor={_located(ARGUMENTS.pdk_descriptor)}",
    ]


class DiagnosticsTest(unittest.TestCase):
    def test_the_blocks_own_derived_source_is_named_layout(self) -> None:
        """The build names cut's own layout's derived source `layout`, as
        it isn't the diagram, whose subcells and note it leaves out."""
        source = _built("_stick_source")
        self.assertEqual([p.name for p in source.iterdir()], [diagram.ROOT])
        self.assertNotEqual(
            (source / diagram.ROOT).read_bytes(),
            _located(ARGUMENTS.diagram).read_bytes(),
        )

    def test_a_refusal_of_its_own_layout_names_its_derived_source(self) -> None:
        """The expansion's refusal of a wire of cut's own layout names
        `layout` and the line of its derived source that holds the wire,
        and quotes it, where cut.stk holds a line of a subcell's; and the
        step says that it is the diagram's own layout that fails."""
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            text = _located(ARGUMENTS.diagram).read_text()
            self.assertEqual(text.count(_WIRE), 1)
            edited = work / "cut.stk"
            edited.write_text(text.replace(_WIRE, _WIRE.replace('"m4"', '"m1"')))
            declarations = work / "declarations.binpb"
            source = work / "source"
            code = stick_layout.main(
                [
                    "declarations",
                    *_common(edited),
                    f"--stick-declarations={_located(ARGUMENTS.stick_declarations)}",
                    f"--output={declarations}",
                    f"--statements={work / 'statements.binpb'}",
                    "--subcell-depth=1",
                    f"--subcells={work / 'subcells'}",
                    f"--parts={work / 'parts'}",
                    f"--source={source}",
                ]
            )
            self.assertEqual(code, 0)
            self.assertEqual([p.name for p in source.iterdir()], [diagram.ROOT])
            # A wire's layer is no row's: the rows that the build placed are
            # those of these declarations.
            self.assertEqual(
                declarations.read_bytes(),
                _built("_stick_declarations.binpb").read_bytes(),
            )
            said = io.StringIO()
            with contextlib.redirect_stderr(said):
                code = stick_layout.main(
                    [
                        "expand",
                        *_common(source),
                        f"--stick-expand={_located(ARGUMENTS.stick_expand)}",
                        f"--rows={_built('_stick_rows.binpb')}",
                        f"--output={work / 'expanded.binpb'}",
                        f"--text={work / 'expanded.txt'}",
                        f"--subcells={_built('_stick_parts')}",
                    ]
                )
            self.assertEqual(code, 1)
            derived = (source / diagram.ROOT).read_text().splitlines()
            wire = _WIRE.replace('"m4"', '"m1"')
            line = next(i for i, t in enumerate(derived, 1) if t.strip() == wire)
            message = said.getvalue()
            self.assertIn(
                "can't be drawn from its stick diagram's own layout, apart from its "
                "subcells (step expand)",
                message,
            )
            self.assertIn(
                f'layout:{line}:49: `a`\'s pins of "g" are on m3, above the layer of '
                'the wire of "g" on `t_ag`, m1',
                message,
            )
            self.assertIn(f"\n{derived[line - 1]}\n", message)
            self.assertNotIn("cut.stk:", message)
            # The diagram's own line of that number is another statement's,
            # which naming the diagram there would have cited.
            self.assertNotEqual(text.splitlines()[line - 1].strip(), wire)

    def test_stick_s_programs_alone_name_its_derived_source(self) -> None:
        """Stick's programs, run as a tool runs them without the build's
        steps: `stick_declarations` writes cut's own layout's derived source
        under the name that its sources give it, `layout`, into the
        directory `--source`, and `stick_expand`, which names a derived
        source by its file, refuses the wire on m1 at a line of `layout`,
        never of cut.stk."""
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            text = _located(ARGUMENTS.diagram).read_text()
            edited = work / "cut.stk"
            edited.write_text(text.replace(_WIRE, _WIRE.replace('"m4"', '"m1"')))
            source = work / "source"
            ran = _program(
                "stick_declarations",
                edited,
                f"--output={work / 'declarations.binpb'}",
                f"--statements={work / 'statements.binpb'}",
                f"--subcells={work / 'subcells'}",
                f"--source={source}",
            )
            self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
            self.assertEqual([p.name for p in source.iterdir()], [diagram.ROOT])
            derived = source / diagram.ROOT
            ran = _program(
                "stick_expand",
                derived,
                f"--rows={_built('_stick_rows.binpb')}",
                f"--output={work / 'expanded.binpb'}",
                f"--subcells={_built('_stick_parts')}",
            )
            self.assertEqual(ran.returncode, 1, ran.stdout + ran.stderr)
            wire = _WIRE.replace('"m4"', '"m1"')
            line = next(
                i
                for i, t in enumerate(derived.read_text().splitlines(), 1)
                if t.strip() == wire
            )
            self.assertIn(f'layout:{line}:49: `a`\'s pins of "g"', ran.stdout)
            self.assertNotIn("cut.stk:", ran.stdout)

    def test_a_conflict_of_its_own_layouts_lowering_names_its_derived_source(
        self,
    ) -> None:
        """cut's tracks over `a` in reverse, which land on its pins of d at
        its bottom and of g at its top: its front end and its rows' and
        expansion's steps accept them, and its drawing step's lowering
        refuses them, naming each thing of its own layout's at a line of
        `layout`, which it quotes, never of cut.stk, and saying that it is
        the diagram's own layout that fails."""
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            text = _located(ARGUMENTS.diagram).read_text()
            # The tracks over `a` in reverse, g's lowest: its pins of d
            # stand at its bottom, and of g at its top.
            tracks = [
                'track(wire("g", contacts(a, "g"), g_col, layer = "m4"))',
                'track(wire("d", d_col, contacts(a, "d"), layer = "m4"))',
            ]
            for track in tracks:
                self.assertEqual(text.count(track), 1)
            edited = work / "cut.stk"
            edited.write_text(
                text.replace(tracks[0], "SWAP")
                .replace(tracks[1], tracks[0])
                .replace("SWAP", tracks[1])
            )
            source, parts = work / "source", work / "parts"
            declarations, statements = (
                work / "declarations.binpb",
                work / "statements.binpb",
            )
            code = stick_layout.main(
                [
                    "declarations",
                    *_common(edited),
                    f"--stick-declarations={_located(ARGUMENTS.stick_declarations)}",
                    f"--output={declarations}",
                    f"--statements={statements}",
                    "--subcell-depth=1",
                    f"--subcells={work / 'subcells'}",
                    f"--parts={parts}",
                    f"--source={source}",
                ]
            )
            self.assertEqual(code, 0)
            cells = _built("_stick_level_1_cells")
            rows = work / "rows.binpb"
            placed = subprocess.run(
                [
                    str(_located(ARGUMENTS.place_rows)),
                    "--block=//ledare/tests/subcell_test:cut",
                    "--pdk=gf180mcuD",
                    f"--diagram={edited}",
                    f"--descriptors={_located(ARGUMENTS.descriptors)}",
                    f"--parameters-text={_located(ARGUMENTS.parameters_text)}",
                    f"--parameters={_located(ARGUMENTS.parameters)}",
                    f"--circuit={_located(ARGUMENTS.circuit)}",
                    f"--pdk-descriptor={_located(ARGUMENTS.pdk_descriptor)}",
                    f"--declarations={declarations}",
                    f"--statements={statements}",
                    f"--subcells={parts}",
                    f"--subcell-cells={cells}",
                    f"--output={rows}",
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(placed.returncode, 0, placed.stdout + placed.stderr)
            expanded = work / "expanded.binpb"
            code = stick_layout.main(
                [
                    "expand",
                    *_common(source),
                    f"--stick-expand={_located(ARGUMENTS.stick_expand)}",
                    f"--rows={rows}",
                    f"--output={expanded}",
                    f"--text={work / 'expanded.txt'}",
                    f"--subcells={parts}",
                ]
            )
            self.assertEqual(code, 0)
            said = io.StringIO()
            with contextlib.redirect_stderr(said):
                code = stick_layout.main(
                    [
                        "draw",
                        *_common(source),
                        f"--declarations={declarations}",
                        f"--statements={statements}",
                        f"--rows={rows}",
                        f"--expanded={expanded}",
                        f"--subcells={parts}",
                        f"--subcell-cells={cells}",
                        *(
                            f"--{output}={work / output}"
                            for output in (
                                "gds",
                                "cells",
                                "drawing",
                                "spice",
                                "circuit",
                            )
                        ),
                    ]
                )
            self.assertEqual(code, 1)
            message = said.getvalue()
            self.assertIn(
                "can't be drawn from its stick diagram's own layout, apart from its "
                "subcells (step draw)",
                message,
            )
            self.assertIn("Where the diagram writes them:\nlayout:", message)
            self.assertNotIn("cut.stk:", message)


def _variant() -> str:
    """The variant's `--variant`, as Stick's programs take it."""
    files = (
        ARGUMENTS.parameters,
        ARGUMENTS.circuit,
        ARGUMENTS.images,
        ARGUMENTS.pdk_descriptor,
    )
    return "--variant=cut:gf180mcuD:" + ":".join(str(_located(f)) for f in files)


def _program(flag: str, diagram: Path, *flags: str) -> subprocess.CompletedProcess[str]:
    """Stick's program `flag` names on `diagram` in the variant, with
    `flags` after its own, as the build's steps run it."""
    return subprocess.run(
        [
            str(_located(getattr(ARGUMENTS, flag))),
            f"--diagram={diagram}",
            f"--descriptors={_located(ARGUMENTS.descriptors)}",
            "--message=ledare.tests.subcell_test.CutParameters",
            "--pdks=gf180mcuD,sky130A",
            f"--pdk-descriptors={_located(ARGUMENTS.pdk_descriptors)}",
            _variant(),
            *flags,
        ],
        capture_output=True,
        text=True,
        check=False,
    )


def _main() -> None:
    parser = argparse.ArgumentParser()
    for flag in (
        "--diagram",
        "--descriptors",
        "--parameters-text",
        "--parameters",
        "--circuit",
        "--images",
        "--pdk-descriptor",
        "--pdk-descriptors",
        "--stick-declarations",
        "--stick-expand",
        "--place-rows",
    ):
        parser.add_argument(flag, required=True)
    # What cut's `name_gf180mcuD_stick` holds, its steps' outputs.
    parser.add_argument("--stick", nargs="+", required=True)
    global ARGUMENTS
    ARGUMENTS, rest = parser.parse_known_args()
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    _main()
