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
from ledare.layout.procedural.script_fixtures import BLOCK, stated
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
            ("ground", b'rail("ground", net("s"))'),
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
            instance("X1", child("first"), d = net("mid"), g = net("g"), s = net("s"))
            instance("X2", child("second"), d = net("d"), g = net("mid"), s = net("s"))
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
                        single_unnamed_pin=True,
                        pins=[
                            physical_interface_pb2.InterfacePin(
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

            # 4. Warming with target_label="" and matching source, then changing ONLY
            #    source to disagree with iface.identity.target_label produces a different
            #    digest and rejects on both cached and fresh calls.
            second_empty_target = dataclasses.replace(
                second_valid,
                target_label="",
                source="@@//pkg:leaf_b's layout",
            )
            matching_empty = ChildCells([first_valid, second_empty_target])
            cached_empty = layout(parent_params, pdk, matching_empty)
            self.assertIs(layout(parent_params, pdk, matching_empty), cached_empty)

            mismatched_source = dataclasses.replace(
                second_empty_target, source="@@//pkg:wrong_leaf's layout"
            )
            self.assertNotEqual(
                diagram_drawer.children_digest([first_valid, second_empty_target]),
                diagram_drawer.children_digest([first_valid, mismatched_source]),
            )
            with self.assertRaisesRegex(LayoutError, "target_label"):
                layout(parent_params, pdk, ChildCells([first_valid, mismatched_source]))
            with self.assertRaisesRegex(LayoutError, "target_label"):
                layout.written(
                    parent_params, pdk, ChildCells([first_valid, mismatched_source])
                )

    def test_script_host_supports_unqualified_cells_and_empty_field_checked_bindings(
        self,
    ) -> None:
        """Running `script_layout` on a parent with two distinct unambiguous child
        modules succeeds with `--schematic-bindings` and unqualified `--cells`, and
        accepts empty-field 4-part `--child-binding=|target|iface|expected` (passing
        when valid and rejecting tampered or stale interfaces)."""
        pdk = _gf180()
        leaf_a_gen = schematic_script(
            "leaf_a",
            """
            ports([inout("d"), inp("g"), ground("s")])
            nmos("M1", "core", d = net("d"), g = net("g"), s = net("s"), b = net("s"), w = 1000, l = 280)
            """,
            parameters=Stated,
            module=__name__,
        )
        leaf_b_gen = schematic_script(
            "leaf_b",
            """
            ports([inout("d"), inp("g"), ground("s")])
            nmos("M1", "core", d = net("d"), g = net("g"), s = net("s"), b = net("s"), w = 2000, l = 280)
            """,
            parameters=Stated,
            module=__name__,
        )
        parent_gen = schematic_script(
            "two_stage_parent",
            """
            ports([inout("d"), inp("g"), ground("s")])
            instance("X1", child("first"), d = net("mid"), g = net("g"), s = net("s"))
            instance("X2", child("second"), d = net("d"), g = net("mid"), s = net("s"))
            """,
            parameters=Stated,
            children={"first": leaf_a_gen, "second": leaf_b_gen},
            module=__name__,
        )
        params = Stated()
        parent_block = parent_gen(params, pdk)
        mod_a = parent_block.instance("X1").name
        mod_b = parent_block.instance("X2").name
        self.assertNotEqual(mod_a, mod_b)

        def make_leaf_lib(mod_name: str) -> cell_pb2.Library:
            lib = cell_pb2.Library(top=mod_name, pdk=pdk.name)
            cell = lib.cells.add(name=mod_name)
            for idx, port_name in enumerate(("d", "g", "s")):
                x0 = idx * 400
                rect = cell_pb2.Rect(x0=x0, y0=0, x1=x0 + 200, y1=200)
                cell.geometry.shapes.add(layer="m1", net=port_name, rect=rect)
                cell.geometry.pins.add(layer="m1", net=port_name, rect=rect)
            return lib

        lib_a = make_leaf_lib(mod_a)
        lib_b = make_leaf_lib(mod_b)

        current_pdk_digest = hashlib.sha256(
            pdk.descriptor.SerializeToString(deterministic=True)
        ).hexdigest()

        def make_checked(
            lib: cell_pb2.Library, target: str, rules_digest: str
        ) -> tuple[
            physical_interface_pb2.PhysicalInterface,
            physical_interface_pb2.ExpectedInterfaceIdentity,
        ]:
            fp = from_library(lib).fingerprint()
            top = next(c for c in lib.cells if c.name == lib.top)
            ports: list[physical_interface_pb2.InterfacePort] = []
            for pin in top.geometry.pins:
                r = pin.rect
                ports.append(
                    physical_interface_pb2.InterfacePort(
                        name=pin.net,
                        single_unnamed_pin=True,
                        pins=[
                            physical_interface_pb2.InterfacePin(
                                key="",
                                layer=pin.layer,
                                region=physical_interface_pb2.CanonicalRegion(
                                    slabs=[
                                        physical_interface_pb2.RegionSlab(
                                            x0=r.x0,
                                            x1=r.x1,
                                            y_intervals=[
                                                physical_interface_pb2.YInterval(
                                                    y0=r.y0, y1=r.y1
                                                )
                                            ],
                                        )
                                    ]
                                ),
                            )
                        ],
                    )
                )
            iface = physical_interface_pb2.PhysicalInterface(
                format_version=1,
                semantics_version=1,
                identity=physical_interface_pb2.InterfaceIdentity(
                    target_label=target,
                    pdk=pdk.name,
                    pdk_rules_digest=rules_digest,
                    top_cell=lib.top,
                    cell_fingerprint=fp,
                    declarations_digest=f"decl-{target}",
                    unchecked=False,
                ),
                outline=cell_pb2.Rect(x0=0, y0=0, x1=1000, y1=200),
                ports=ports,
            )
            digest = _physical_interface.interface_digest(
                iface.SerializeToString(deterministic=True)
            )
            expected = physical_interface_pb2.ExpectedInterfaceIdentity(
                target_label=target,
                pdk=pdk.name,
                interface_digest=digest,
                top_cell=lib.top,
                cell_fingerprint=fp,
            )
            return iface, expected

        with tempfile.TemporaryDirectory() as tmp:
            script_path = Path(tmp) / "parent.stk.star"
            script_path.write_text(
                "def layout():\n"
                '    r1 = cell("r1", part("X1"))\n'
                '    r2 = cell("r2", part("X2"))\n'
                "    place_rows([r1, r2])\n"
                "    return interface(\n"
                "        exports = [\n"
                '            expose(port("g"), route_point("g_pin", source = "r1.X1.g")),\n'
                '            expose(port("s"), route_point("s_pin", source = "r1.X1.s")),\n'
                '            expose(port("d"), route_point("d_pin", source = "r2.X2.d")),\n'
                "        ],\n"
                "    )\n"
            )
            parent_layout = script_drawer.ScriptLayout(
                parent_gen,
                diagram.Diagram(
                    script_path,
                    _Files.descriptors,
                    ("gf180mcuD",),
                    _BLOCK,
                    script=True,
                ),
                _Files.host,
            )

            # 1. With SchematicBindings (emitted by diagram.variant_files) and
            #    unqualified ChildCells (no field map), script_layout succeeds.
            unqualified_children = ChildCells(
                [
                    ChildCell.of_library(lib_a, "@@//pkg:leaf_a's layout"),
                    ChildCell.of_library(lib_b, "@@//pkg:leaf_b's layout"),
                ]
            )
            written = parent_layout.written(params, pdk, unqualified_children)
            self.assertEqual(len(written.rows.rows), 2)

            # 2. Hand-built block without occurrence bindings + empty-field checked
            #    4-part `--child-binding=|target|iface|expected` succeeds when valid
            #    and fails when tampered in `script_layout`.
            iface_a, exp_a = make_checked(lib_a, "@@//pkg:leaf_a", current_pdk_digest)
            iface_b, exp_b = make_checked(lib_b, "@@//pkg:leaf_b", current_pdk_digest)
            unqual_checked = ChildCells(
                [
                    ChildCell.of_library(
                        lib_a,
                        "@@//pkg:leaf_a's layout",
                        field=None,
                        target_label="@@//pkg:leaf_a",
                        physical_interface=iface_a,
                        expected_identity=exp_a,
                    ),
                    ChildCell.of_library(
                        lib_b,
                        "@@//pkg:leaf_b's layout",
                        field=None,
                        target_label="@@//pkg:leaf_b",
                        physical_interface=iface_b,
                        expected_identity=exp_b,
                    ),
                ]
            )
            hand_built_block = dataclasses.replace(parent_block, _child_fields={})
            work = Path(tmp) / "host_run"
            work.mkdir()
            variant = diagram.variant_files(
                hand_built_block, pdk, params, work, parent_gen.name
            )
            # Clear bindings file to simulate a hand-built block lacking occurrence bindings.
            bare_variant = dataclasses.replace(variant, bindings=None)
            ok_out = script_layout.evaluated(
                _Files.host, parent_layout.script, bare_variant, work, unqual_checked
            ).read()
            self.assertEqual(len(ok_out.rows.rows), 2)

            # Tampered interface passed via empty-field 4-part --child-binding fails in script_layout.
            tampered_iface_a = copy.deepcopy(iface_a)
            tampered_iface_a.ports[0].can_leave_open = True
            tampered_dir = Path(tmp) / "tampered"
            tampered_dir.mkdir()
            a_cells = tampered_dir / "a.binpb"
            b_cells = tampered_dir / "b.binpb"
            a_cells.write_bytes(lib_a.SerializeToString(deterministic=True))
            b_cells.write_bytes(lib_b.SerializeToString(deterministic=True))
            t_iface = tampered_dir / "a_iface.binpb"
            t_exp = tampered_dir / "a_exp.binpb"
            b_iface = tampered_dir / "b_iface.binpb"
            b_exp = tampered_dir / "b_exp.binpb"
            t_iface.write_bytes(tampered_iface_a.SerializeToString(deterministic=True))
            t_exp.write_bytes(exp_a.SerializeToString(deterministic=True))
            b_iface.write_bytes(iface_b.SerializeToString(deterministic=True))
            b_exp.write_bytes(exp_b.SerializeToString(deterministic=True))
            params_text = tampered_dir / "params.txtpb"
            params_text.write_text(f"# proto-message: {bare_variant.message}\n")
            ran = diagram.bounded(
                [
                    str(_Files.host),
                    f"--script={script_path}",
                    f"--name={script_layout.name_of(parent_layout.script)}",
                    f"--descriptors={_Files.descriptors}",
                    f"--parameters-text={params_text}",
                    f"--parameters={bare_variant.parameters}",
                    f"--circuit={bare_variant.circuit}",
                    f"--pdk-descriptor={bare_variant.descriptor}",
                    f"--declarations={tampered_dir / 'd.binpb'}",
                    f"--rows-statements={tampered_dir / 's.binpb'}",
                    f"--rows={tampered_dir / 'r.binpb'}",
                    f"--expanded={tampered_dir / 'e.binpb'}",
                    f"--text={tampered_dir / 't.txt'}",
                    f"--cells={a_cells}",
                    f"--cells={b_cells}",
                    f"--child-binding=checked||{t_iface}|{t_exp}|@@//pkg:leaf_a",
                    f"--child-binding=checked||{b_iface}|{b_exp}|@@//pkg:leaf_b",
                ],
                None,
                "script_layout",
            )
            self.assertEqual(ran.returncode, 1, ran.stdout + ran.stderr)
            self.assertIn("interface_digest", ran.stdout)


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
