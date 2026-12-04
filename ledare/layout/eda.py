# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""eda.py's ToolError alone, the class that the programs which run the
tools write their failures in, and signoff/programs.py raises again of them:
LVS's (toolbox/lvs/lvs_main.rs), the extraction's
(toolbox/extraction/extract_main.rs) and the fill's (toolbox/fill). Its runners went with the
Python extraction at step 11d-2b (proposals/done/layout_in_rust.md); the tests
that run Magic themselves have them in magic_testing.py. The class stays
here, by the name that the programs write, until the next merge request that
changes the three programs anyway moves it (the proposal's Follow-ups, "eda.py's
ToolError")."""

from __future__ import annotations


class ToolError(RuntimeError):
    """Magic, netgen or KLayout failed, or didn't print what was expected:
    the programs write their failure in this class's name
    (`ledare.layout.eda.ToolError`), for signoff/programs.py to raise it
    again."""
