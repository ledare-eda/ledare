# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The names of a block's targets that a rule of another package derives from
the block's and the PDK's names, as a look's macro names a block's pools
(proposals/done/looks.md, step 3; ledare/look.bzl), and that ledare.bzl declares by
the same functions, so that both name each alike. A block's provider carries
none of its pools, so they are named, not found, and stay private; a symbolic
macro defined in //ledare reaches them (decisions/blocks.md, "`ledare_block`
and `ledare_variant` are Bazel symbolic macros, ...")."""

load(":internal.bzl", "INTERNAL")

visibility(INTERNAL)

def checks_name(block, pdk):
    """The name that the checks of `block` on `pdk` are prefixed by.

    Args:
      block: The name of a block's, a variant's or a sweep's variant's
        target, `strongarm`.
      pdk: One of its PDKs, `gf180mcuD`.

    Returns:
      `<block>_<pdk>`, as `strongarm_gf180mcuD`.
    """
    return "%s_%s" % (block, pdk)

def spec_pool_name(checks):
    """The pool of a spec check whose name is `checks`.

    Args:
      checks: A spec check's name: of a check before layout, the checks'
        prefix (`checks_name`); after layout, `<prefix>_postlayout`.

    Returns:
      `<checks>_simulations`.
    """
    return checks + "_simulations"

def postlayout_pool_name(checks):
    """The pool of the spec check after layout of the checks `checks`.

    Args:
      checks: The checks' prefix, `checks_name`'s.

    Returns:
      `<checks>_postlayout_simulations`, of a block with a layout alone.
    """
    return spec_pool_name(checks + "_postlayout")

def electromigration_pool_name(checks):
    """The electromigration check's pool of the checks `checks`.

    Args:
      checks: The checks' prefix, `checks_name`'s.

    Returns:
      `<checks>_electromigration_simulations`, empty where the PDK doesn't
      list the check.
    """
    return checks + "_electromigration_simulations"

def schematic_circuit_name(checks):
    """The circuit from the schematic of the checks `checks`.

    Args:
      checks: The checks' prefix, `checks_name`'s.

    Returns:
      `<checks>_schematic_circuit`, which a spec pool builds its block under
      test of.
    """
    return checks + "_schematic_circuit"

def layout_name(checks):
    """The layout of the checks `checks`.

    Args:
      checks: The checks' prefix, `checks_name`'s.

    Returns:
      `<checks>_layout`, of a block with a layout alone.
    """
    return checks + "_layout"

def extraction_name(checks):
    """The extraction of the layout of the checks `checks`.

    Args:
      checks: The checks' prefix, `checks_name`'s.

    Returns:
      `<checks>_extraction`, of a block with a layout alone.
    """
    return checks + "_extraction"

def lvs_report_name(checks):
    """The LVS report of the layout of the checks `checks`.

    Args:
      checks: The checks' prefix, `checks_name`'s.

    Returns:
      `<checks>_lvs_report.binpb`, a file of the layout's LVS, of a block
      with a layout alone.
    """
    return checks + "_lvs_report.binpb"

def block_under_test_files_name(block):
    """A block's or a variant's `BlockUnderTest` files, and its children's.

    Args:
      block: The name of a block's, a variant's or a sweep's variant's
        target.

    Returns:
      `<block>_block_under_test_files`, which every block and variant
      declares, through which a variant's child forms reach a pool.
    """
    return block + "_block_under_test_files"
