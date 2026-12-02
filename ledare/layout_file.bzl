# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The check of a block's `layout`: its stick diagram, `<name>.stk`, or its
procedural layout, `<name>.stk.star`, a file of its package, told apart by
the extension (decisions/blocks.md, "A block's layout is its stick diagram
or its procedural layout, one of them: ..."). A script names its
dialect, so that a reader, an editor or an agent knows which host runs it
(decisions/routing.md, "A layout in code is a procedural layout:
..."): a bare `.star` says none, and a `.schi.star` is a schematic script,
which is a block's `schematic`. `ledare_block` fails with the problem when
its BUILD file loads (ledare/ledare.bzl), and layout_file_bzl_test.bzl
calls it, as a BUILD file that fails to load can't be a test's target.
"""

load(":block_attributes.bzl", "in_package", "written")

visibility(["//ledare/..."])

def layout_problem(name, layout, here):
    """What is wrong with a block's `layout`.

    Args:
      name: The block's name.
      layout: Its `layout`, a Label, or None.
      here: A Label of the calling package, as the block's own.

    Returns:
      The problem, a sentence that names the attribute, or None where the
      layout is a `.stk` or a `.stk.star` file of the package, not of a
      directory of it, or none.
    """
    if not layout:
        return None
    text = written(layout, here)
    own = in_package(layout, here) and "/" not in layout.name
    if own and text.endswith(".schi.star"):
        return "layout: %s's layout is %r, a schematic script by its name, `.schi.star`, which is a block's `schematic`; its procedural layout is `<name>.stk.star`, as `layout = \"%s.stk.star\"`" % (name, text, name)
    if own and text.endswith(".star") and not text.endswith(".stk.star"):
        return "layout: %s's layout is %r, but a script names its dialect, so that a reader knows which host runs it: a procedural layout is `<name>.stk.star`, as `layout = \"%s\"`" % (name, text, text.removesuffix(".star") + ".stk.star")
    if not own or not (text.endswith(".stk") or text.endswith(".stk.star")):
        return "layout: %s's layout is its stick diagram, a `.stk` file in its package, as `layout = \"%s.stk\"`, or its procedural layout, a `.stk.star` file in its package, as `layout = \"%s.stk.star\"`, not %r" % (name, name, name, text)
    return None
