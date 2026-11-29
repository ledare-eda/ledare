# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The error of a layout that its schematic or PDK doesn't allow, which
`Layout` raises (layout.py re-exports it), and the routing IR and the
lowering, which read it here, apart from layout.py; and the lowering's
program's own fault, which lowered.py raises of the program that it runs
and a drawer raises again of the drawing program's record of it
(drawers/diagram_drawer.py, `_raised`), here so that a drawer needs no
lowered.py at run time (proposals/layout_in_rust.md, step 8)."""


class LayoutError(ValueError):
    """A layout generator did something its schematic or PDK doesn't allow,
    or its layout doesn't connect as the schematic says."""


class ProgramError(RuntimeError):
    """The lowering's program ended without a result, which a bug's panic
    (exit 3, with its message), a wrong command line (2), an exit status
    that it doesn't give or a signal, as an abort of the solver's, makes;
    or it wrote what is no result: bytes that don't decode, a result that
    its messages refuse or of no kind, or one of another kind than its
    request asks."""
