# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block's procedural layout drawn in the test's process as a tool draws
it (script_drawer.py, `ScriptLayout`): the host's program run on the
variant's files, and the drawing step's script mode, on one transistor
below the tap of its source and body, which copies no block, and the
scripts of procedural/drawing/:

- what the host writes is read alone, without the drawing (`written`),
  each row's offset placed at its row's word;
- the drawer's cache, of a stand-in for the drawing program;
- a reference reads as the build writes it, and fails naming what it
  lacks; and the host's errors name the script by its path in the source
  tree;

what a drawer does around the drawing program, the host's refusals at their
places and what it reads back of the program's drawing among it, being
draw/'s drawers_test's, which may take the program (7c-2b of
proposals/done/layout_in_rust.md).

    script_drawer_test --host=<rlocation> --descriptors=<rlocation>
        --scripts="<rlocation> ..."
"""

from __future__ import annotations

import argparse
import copy
import dataclasses
import hashlib
import shlex
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any
from unittest import mock

from python.runfiles import runfiles

from ledare import block as block_lib
from ledare.layout import cell_pb2, physical_interface_pb2
from ledare.layout.cell import from_library
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.drawers import diagram_drawer, script_drawer
from ledare.layout.errors import LayoutError
from ledare.layout.layout_test_pb2 import Stated
from ledare.layout.model import _physical_interface
from ledare.layout.procedural import script_layout
from ledare.layout.procedural.script_fixtures import BLOCK, PIN_NM, stated
from ledare.layout.routing.lowering import messages
from ledare.layout.routing.lowering.results import Drawn
from ledare.layout.stick import diagram
from ledare.parameters_pb2 import SingleCuts
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.runfiles import own_path
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Generator

_BLOCK = BLOCK
_PIN_NM = PIN_NM


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


# The block's generator file alone, which carries no target of draw/
# (`drawn_generator_alone`), whose generator is the block's.
_GENERATOR = _runfile(
    own_path("ledare/tests/script_layout_test/drawn_generator_alone.binpb")
)
drawn = block_lib.load_generator(_GENERATOR)


class _Files:
    """The test's files, from its arguments."""

    host: Path
    descriptors: Path
    scripts: dict[str, Path]


def _layout(
    name: str, schematic: Generator[Any] = stated
) -> script_drawer.ScriptLayout:
    """The script drawing/`name`.stk.star as the block's procedural layout,
    laying out `schematic`, its parameters read by layout_test.proto's
    descriptors."""
    return script_drawer.ScriptLayout(
        schematic,
        diagram.Diagram(
            _Files.scripts[name],
            _Files.descriptors,
            ("gf180mcuD",),
            _BLOCK,
            script=True,
        ),
        _Files.host,
    )


def _gf180() -> Pdk:
    return pdk_testing.load("gf180mcuD")


class DrawTest(unittest.TestCase):
    """What the host writes, read alone (`written`), and the drawer's
    cache, of a stand-in for the drawing program."""

    def test_what_the_host_writes_is_read_alone(self) -> None:
        """The host's outputs, read as their messages, without the drawing:
        the rows that the script declares, placed, the parameters' single
        cuts among the statements that the rows draw by, and the graph."""
        given = Stated(single_cuts=[SingleCuts(nets=["d"], why="narrow")])
        written = _layout("transistor").written(given, _gf180())
        self.assertTrue(written.declarations.frames)
        self.assertTrue(written.rows.rows)
        self.assertTrue(
            any(s.HasField("single_cuts") for s in written.statements.statements)
        )
        self.assertTrue(written.expanded.graph.nodes)

    def test_each_rows_offset_is_placed_at_its_rows_word(self) -> None:
        """The provenance traces every object of the placed rows with its
        row, as Stick's expansion traces a diagram's, so that a conflict
        places each row's offset, `$row.<row>`, at the call of its row's
        word (`diagram.variables`), and each of the rows' objects that the
        lowering names, a tap's rail and a contact's support among them."""
        written = _layout("transistor").written(Stated(), _gf180())
        text = _Files.scripts["transistor"].read_bytes()
        found = diagram.variables(written.expanded)
        for row, call in (
            ("ground", b'rail("ground", "s")'),
            ("m1", b'row("m1", "M1", sd = "up")'),
        ):
            with self.subTest(row=row):
                place = found["$row." + row]
                self.assertEqual(text[place.start : place.end], call)
        traced = {o.name: o.row for o in written.expanded.provenance if o.row}
        self.assertEqual(traced["native.ground.rail"], "ground")
        self.assertEqual(traced["row.m1"], "m1")
        self.assertTrue(any(n.startswith("native.m1.d.sd.") for n in traced))

    def test_the_cell_is_drawn_once(self) -> None:
        # The drawing program a stand-in that writes a cell of its own, one
        # empty cell of the block's name (`_stand_in`): the cache is the
        # drawer's, whatever the program draws.
        layout = _layout("transistor")
        pdk = _gf180()
        name = layout.schematic(Stated(), pdk).name
        library = cell_pb2.Library(top=name, pdk=pdk.name)
        library.cells.add(name=name).geometry.SetInParent()
        layout = dataclasses.replace(
            layout,
            draw_program=_stand_in(
                library, Path(self.enterContext(tempfile.TemporaryDirectory()))
            ),
        )
        self.assertIs(layout(Stated(), pdk), layout(Stated(), pdk))

    def test_warm_script_cache_rejects_binding_and_contract_mutations(self) -> None:
        """Warming ScriptLayout's cache on a hierarchical parent must still
        reject renamed child fields, missing expected_identity, and stale
        pdk_rules_digest before returning a cached cell."""
        pdk = _gf180()
        parent_gen = schematic_script(
            "parent",
            """
            ports([inout("d"), inp("g"), ground("s")])
            instance("X1", child("first"), d = "mid", g = "g", s = "s")
            instance("X2", child("second"), d = "d", g = "mid", s = "s")
            """,
            parameters=Stated,
            children={"first": stated, "second": stated},
            module=__name__,
        )
        parent_params = Stated()
        parent_block = parent_gen(parent_params, pdk)
        leaf_name = parent_block.instance("X1").name

        leaf_lib = cell_pb2.Library(top=leaf_name, pdk=pdk.name)
        leaf_cell_msg = leaf_lib.cells.add(name=leaf_name)
        leaf_cell_msg.geometry.shapes.add(
            layer="m1",
            net="y",
            rect=cell_pb2.Rect(x0=0, y0=0, x1=200, y1=200),
        )
        leaf_fp = from_library(leaf_lib).fingerprint()

        parent_lib = cell_pb2.Library(top=parent_block.name, pdk=pdk.name)
        parent_lib.cells.add(name=parent_block.name).geometry.SetInParent()

        current_pdk_digest = hashlib.sha256(
            pdk.descriptor.SerializeToString(deterministic=True)
        ).hexdigest()

        def make_checked(
            target: str,
            form: physical_interface_pb2.ConnectForm,
            rules_digest: str,
        ) -> tuple[
            physical_interface_pb2.PhysicalInterface,
            physical_interface_pb2.ExpectedInterfaceIdentity,
        ]:
            iface = physical_interface_pb2.PhysicalInterface(
                format_version=1,
                semantics_version=1,
                identity=physical_interface_pb2.InterfaceIdentity(
                    target_label=target,
                    pdk=pdk.name,
                    pdk_rules_digest=rules_digest,
                    top_cell=leaf_name,
                    cell_fingerprint=leaf_fp,
                    declarations_digest=f"decls_{form}",
                    unchecked=False,
                ),
                outline=cell_pb2.Rect(x0=0, y0=0, x1=200, y1=200),
                ports=[
                    physical_interface_pb2.InterfacePort(
                        name="y",
                        single_unnamed_site=True,
                        sites=[
                            physical_interface_pb2.Site(
                                key="",
                                layer="m1",
                                region=physical_interface_pb2.CanonicalRegion(
                                    slabs=[
                                        physical_interface_pb2.RegionSlab(
                                            x0=0,
                                            x1=200,
                                            y_intervals=[
                                                physical_interface_pb2.YInterval(
                                                    y0=0, y1=200
                                                )
                                            ],
                                        )
                                    ]
                                ),
                            )
                        ],
                    )
                ],
            )
            digest = _physical_interface.interface_digest(
                iface.SerializeToString(deterministic=True)
            )
            expected = physical_interface_pb2.ExpectedInterfaceIdentity(
                target_label=target,
                pdk=pdk.name,
                interface_digest=digest,
                top_cell=leaf_name,
                cell_fingerprint=leaf_fp,
            )
            return iface, expected

        iface_a, exp_a = make_checked(
            "@@//pkg:leaf_a",
            physical_interface_pb2.CONNECT_FORM_ALL_OF,
            current_pdk_digest,
        )
        iface_b, exp_b = make_checked(
            "@@//pkg:leaf_b",
            physical_interface_pb2.CONNECT_FORM_ANY_OF,
            current_pdk_digest,
        )
        first_valid = ChildCell.of_library(
            leaf_lib,
            "@@//pkg:leaf_a's layout",
            field="first",
            target_label="@@//pkg:leaf_a",
            physical_interface=iface_a,
            expected_identity=exp_a,
        )
        second_valid = ChildCell.of_library(
            leaf_lib,
            "@@//pkg:leaf_b's layout",
            field="second",
            target_label="@@//pkg:leaf_b",
            physical_interface=iface_b,
            expected_identity=exp_b,
        )
        valid_children = ChildCells([first_valid, second_valid])

        layout = dataclasses.replace(_layout("transistor"), schematic=parent_gen)
        with mock.patch.object(layout, "library", return_value=parent_lib) as draw_mock:
            cached = layout(parent_params, pdk, valid_children)
            self.assertIs(layout(parent_params, pdk, valid_children), cached)
            self.assertEqual(draw_mock.call_count, 1)

            # 1. Renaming bound child field (`second` -> `typo`) changes digest and fails.
            renamed = ChildCells(
                [first_valid, dataclasses.replace(second_valid, field="typo")]
            )
            self.assertNotEqual(
                diagram_drawer.children_digest(valid_children),
                diagram_drawer.children_digest(renamed),
            )
            with self.assertRaisesRegex(LayoutError, "second"):
                layout(parent_params, pdk, renamed)

            # 2. Attaching a PhysicalInterface without expected_identity fails.
            no_expected = ChildCells(
                [first_valid, dataclasses.replace(second_valid, expected_identity=None)]
            )
            self.assertNotEqual(
                diagram_drawer.children_digest(valid_children),
                diagram_drawer.children_digest(no_expected),
            )
            with self.assertRaisesRegex(LayoutError, "expected_identity"):
                layout(parent_params, pdk, no_expected)

            # 3. Attaching a PhysicalInterface with stale pdk_rules_digest fails.
            modified_desc = copy.deepcopy(pdk.descriptor)
            modified_desc.grid_nm += 5
            stale_digest = hashlib.sha256(
                modified_desc.SerializeToString(deterministic=True)
            ).hexdigest()
            stale_iface, stale_exp = make_checked(
                "@@//pkg:leaf_b",
                physical_interface_pb2.CONNECT_FORM_ANY_OF,
                stale_digest,
            )
            stale_children = ChildCells(
                [
                    first_valid,
                    dataclasses.replace(
                        second_valid,
                        physical_interface=stale_iface,
                        expected_identity=stale_exp,
                    ),
                ]
            )
            self.assertNotEqual(
                diagram_drawer.children_digest(valid_children),
                diagram_drawer.children_digest(stale_children),
            )
            with self.assertRaisesRegex(LayoutError, "pdk_rules_digest"):
                layout(parent_params, pdk, stale_children)
            self.assertEqual(draw_mock.call_count, 1)


def _stand_in(library: cell_pb2.Library, directory: Path) -> Path:
    """A stand-in for the drawing program, in `directory`, that writes
    `library` as the cells of every drawing that it is given (`--cells`),
    and what a drawer reads back beside them, an empty Drawing
    (`--drawing`), a lowering that drew nothing (`--drawn`) and the rows
    that it was given as those that it drew on (`--lowered-rows`), for a
    test of what a drawer does around the program, as its cache."""
    cells = directory / "stand_in_cells.binpb"
    cells.write_bytes(library.SerializeToString(deterministic=True))
    lowered = directory / "stand_in_drawn.binpb"
    lowered.write_bytes(messages.message_of(Drawn((), (), 0)).SerializeToString())
    program = directory / "draw"
    program.write_text(
        "#!/bin/sh\n"
        'for word in "$@"; do\n'
        '  case "$word" in --rows=*) rows="${word#--rows=}";; esac\n'
        "done\n"
        'for word in "$@"; do\n'
        '  case "$word" in\n'
        f'    --cells=*) cp {shlex.quote(str(cells))} "${{word#--cells=}}";;\n'
        '    --drawing=*) : > "${word#--drawing=}";;\n'
        f'    --drawn=*) cp {shlex.quote(str(lowered))} "${{word#--drawn=}}";;\n'
        '    --lowered-rows=*) cp "$rows" "${word#--lowered-rows=}";;\n'
        "  esac\n"
        "done\n"
    )
    program.chmod(0o755)
    return program


class ReferenceTest(unittest.TestCase):
    def test_a_reference_reads_as_the_build_writes_it(self) -> None:
        reference = (
            f"script:generator={_GENERATOR};"
            "block=//blocks/x:x;script=x.stk.star;descriptors=p.binpb;"
            "pdks=gf180mcuD,sky130A;host=script_layout;draw=drw;subcell_depth=2"
        )
        found = script_drawer.ScriptLayout.of(reference, lambda p: Path("/r") / p)
        self.assertIs(found.schematic, drawn)
        self.assertEqual(
            found.script,
            diagram.Diagram(
                Path("/r/x.stk.star"),
                Path("/r/p.binpb"),
                ("gf180mcuD", "sky130A"),
                "//blocks/x:x",
                script=True,
            ),
        )
        self.assertEqual(found.host, Path("/r/script_layout"))
        self.assertEqual(found.draw_program, Path("/r/drw"))
        self.assertEqual(found.name, "//blocks/x:x's x.stk.star")
        # The block's depth, which its subcells' drawing in a process is
        # drawn at, as the build's.
        self.assertEqual(found.subcell_depth, 2)

    def test_a_reference_that_lacks_a_field_fails(self) -> None:
        with self.assertRaisesRegex(ValueError, "lacks descriptors, pdks"):
            script_drawer.ScriptLayout.of(
                "script:generator=ledare.tests.script_layout_test.drawn:drawn;"
                "block=b;script=s;host=h;subcell_depth=1"
            )
        with self.assertRaisesRegex(ValueError, "lacks draw, subcell_depth"):
            script_drawer.ScriptLayout.of(
                "script:generator=ledare.tests.script_layout_test.drawn:drawn;"
                "block=b;script=s;descriptors=d;pdks=p;host=h"
            )
        with self.assertRaisesRegex(ValueError, "subcell_depth=two is no number"):
            script_drawer.ScriptLayout.of(
                "script:generator=ledare.tests.script_layout_test.drawn:drawn;"
                "block=b;script=s;descriptors=d;pdks=p;host=h;draw=w;subcell_depth=two"
            )
        with self.assertRaisesRegex(ValueError, "'colour=red' is no field of it"):
            script_drawer.ScriptLayout.of("script:colour=red")
        with self.assertRaisesRegex(ValueError, "is no procedural layout's"):
            script_drawer.ScriptLayout.of("stick:block=b")

    def test_the_hosts_errors_name_the_script_by_its_path(self) -> None:
        """The host names the script as the build's action names it, its
        block's package and its file's name, wherever a tool finds it."""
        for block, name in (
            ("//blocks/x:x", "blocks/x/x.stk.star"),
            ("@other//a/b:x", "a/b/x.stk.star"),
        ):
            script = diagram.Diagram(
                Path("/runfiles/_main/x.stk.star"), Path("d"), (), block, script=True
            )
            self.assertEqual(script_layout.name_of(script), name)


def main() -> None:
    parser = argparse.ArgumentParser()
    for flag in ("--host", "--descriptors"):
        parser.add_argument(flag, required=True)
    # The scripts, procedural/drawing/'s, by their rlocation paths, one
    # argument (`$(rlocationpaths)` of their filegroup).
    parser.add_argument("--scripts", required=True)
    args, rest = parser.parse_known_args()
    _Files.host = _runfile(args.host)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.scripts = {
        Path(f).name.removesuffix(".stk.star"): _runfile(f)
        for f in args.scripts.split()
    }
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
