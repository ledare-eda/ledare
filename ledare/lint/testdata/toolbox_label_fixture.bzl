# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A framework rule that names the toolbox by its labels, which
toolbox_bzl_labels_test refuses: a load, a private attribute's literal default,
an edge of each target that a block's macro makes of the rule in the block's
package, where the `pdk_names` aspect exempts it, and a `Label`. This
docstring, a comment and a `doc` may name //ledare/toolbox/signoff. Nothing
loads it."""

load("//ledare/toolbox/signoff:tools.bzl", "electromigration_pool")

def _planned_impl(_ctx):
    return [DefaultInfo()]

# Of //ledare/toolbox/signoff:electromigration_planner, as a comment may say.
planned = rule(
    implementation = _planned_impl,
    doc = "Plans with //ledare/toolbox/signoff:electromigration_planner.",
    attrs = {
        "_planner": attr.label(
            default = "//ledare/toolbox/signoff:electromigration_planner",
            executable = True,
            cfg = "exec",
        ),
    },
)

PROGRAMS = [Label("@ledare//ledare/toolbox/signoff:pool_readings")]

MACROS = [electromigration_pool]
