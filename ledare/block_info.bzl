"""LedareBlockInfo: what a block's checks are built from.

A block's `name` target, which `ledare_block` makes, returns it beside the
block's code (decisions/blocks.md, "A block's name is a rule that forwards
its code and returns LedareBlockInfo"). It is in a file of its own so that
the rules of Ledare's other packages, such as ledare/spec/simulation.bzl
and ledare/layout/layout.bzl, which ledare.bzl loads, can read it too.
"""

# Ledare's rules read it; blocks use the macros that make it.
visibility(["//ledare/..."])

# Its binaries are those that run the block's code to build files: the
# layout generator and the tools that build its parameters and
# requirements, which import `name_code`, as `name` depends on them, and
# those that write its parameters in binary and its circuit from its
# schematic, which import `name_schematic_code`, its code without its
# layout's. The binaries that plan the spec's and the symmetry test's
# simulations aren't among them: each depends on the block's `name_schematic`, its code
# without its layout's, a target rather than its sources, and is testonly,
# and the check's pool takes it as its runner
# (`spec_simulations` and `symmetry_simulations` in
# ledare/spec/simulation.bzl; decisions/blocks.md).
#
# The block's code isn't a field: a rule that reads this reads PyInfo and
# DefaultInfo from the same target, and a variant lists the block in its
# `deps` and forwards it, as `name` forwards `name_code`. A variant's
# `name` (ledare_variant) returns its block's entry points, binaries and
# children, with its own label, processes, files, listings and
# schedules.
LedareBlockInfo = provider(
    doc = """What a block's checks are built from: the entry points of its
code, its built parameters and requirements on each process, what its
checks are told of it, and the binaries that run its code in build actions.

A rule that reads it builds a check's actions at analysis time, as
`spec_simulations`, `block_layout` and `symmetry_simulations` do from the
block's `name`, and the rules of ledare.bzl that build the checks' reports
and write their tests' arguments, `_matching_report` also for the blocks
that a layout places, through the `_depended_on` aspect. None of its files
reach the runfiles of what depends on the block.
""",
    fields = {
        "block": """The block's label, as its checks name it in their
reports and arguments (`--block`), e.g. "//blocks/inverter:inverter":
the block's `name`, also where that target is the one that fails to build
for an unfinished block, or for a block without a spec, and this
comes from `name_library`. A
variant's is its own, e.g. "//blocks/buffer:inverter_x3".""",
        "children": """Dict from a field of the block's parameters to
the child that fills it in, for a parent (`ledare_block`'s `children`): a
struct of the child's `block`, its label, `generator`, `processes` and
`parameters_files`, from which the children test and a variant's
parameters are built; `cells`, a dict from each of the parent's processes
to the File of the cells that the child's layout action drew there, which
the parent's layout action places (from the child's `name_<pdk>_gds`), for
a parent with a layout, else empty; `circuits`, a dict from each of its
processes to the File of its circuit from its schematic there, which the
host's action of the parent's script reads (from the child's
`name_<pdk>_schematic_circuit`), for a parent whose schematic is a script,
else empty; `symbols`, a dict from each of its processes to the File of
its schematic symbol (`name_<pdk>_symbol.binpb`) where the child is a
`.schi` block, else empty (never its `scene`); its use, `spec`, `requirements_files`, `layout` and
`unchecked`, which the children test reads (`cooler`); and its
`known_violations`, which the parent's electromigration test reads (its
report action, the children alone, which say whose cells hold its wires);
as the child's own LedareBlockInfo has them. Empty for a block that names
no children; a variant's are its block's.""",
        "circuit_writer": """The FilesToRunProvider of the binary that
writes the block's circuit from its schematic alone, and the images of its
nets under its schematic's pairs, from a parameter file on a process
(`name_circuit_writer`; ledare/schematic_circuit.py), in
the exec configuration, which `name_<pdk>_schematic_circuit` runs. It
imports the block's code without its layout's. Every block has it but
one whose schematic is a script, whose circuit its host's and finish's
actions write (`script`), for which it is None.""",
        "declined_estimates": """Dict from an estimate of Ledare's of what
a PDK doesn't publish that the block declines (`ESTIMATES` in
ledare/listing.bzl) to why, as `ledare_block`'s and `ledare_variant`'s
`declined_estimates` states it, the same on every process that has the
estimate. A decline of a model's data reaches the spec checks' planning
and reports, its name alone (`estimate_arguments` in listing.bzl), whose
samples then leave the estimate's units at their nominal values; the
reasons reach the spec tests and the tables alone. Empty for none; a
variant's is its own.""",
        "diagram": """For a block whose layout is its stick diagram
(`ledare_block`'s `layout`, a `.stk` file), a struct of what draws it:
`file`, the diagram; `descriptors`, the descriptor set of the protos of the
block's code, which types its formulas (`name_parameters_descriptors`);
`pdks`, the block's processes, as a tuple; `block`, the block's label;
`subcell_depth`, the levels of its subcells (`ledare_block`'s
`subcell_depth`, 1 where a subcell calls none), whose chains its layout
targets declare (ledare/layout/layout.bzl, `_stick_actions`); and
`declarations`, `expand` and `pdk_descriptors`, the Files of Stick's
programs and pdk.proto's descriptor set, in the configuration of the tools
that draw it in their process (ledare/ledare.bzl, `_drawer_reference`).
`block_layout` draws it in its own actions. None for a block whose layout
is Python's, or that has none; a variant's is its block's.""",
        "estimate_overrides": """Dict from process to the block's own
figures there in place of Ledare's estimates, as `ledare_block`'s and
`ledare_variant`'s `estimate_overrides` has them: a dict from an
estimate's name to a dict of `value`, in the estimate's unit, and `why`.
The values reach the spec checks' planning and reports, which deal a
mismatch by them, and the reasons the spec tests and the tables alone. A
process without overrides has no key; a variant's are its own.""",
        "generator": """The schematic generator, "module:function", with
the module's dotted path from the workspace's root; for a block whose
schematic is a file, a script or a drawn schematic's, the generator of the
module that the build writes from it, "blocks.cdac.cdac:cdac" or
"blocks.inverter.inverter:inverter" (`script`).""",
        "guideline_declines": """Dict from process to guideline ID or own
check. A package-deck ID has `outputs`, a dict of output name to the
exact number of findings, and `why`. An own check has its items and
their `why` and optional `at_most`, as known_violations does; for
`redundant_cuts`, `at_most` is the exact number of stated single cuts.
Kept apart
from rules' known_violations; a variant states its own.""",
        "known_violations": """Dict from process to what the block's
checks find there that it accepts, as `ledare_block`'s `known_violations`
has them: a dict from a check's key to a dict from each item to its
entry, a dict of `why`, and `at_most` where the check holds a PDK's
figure. A process without shortfalls has no key; a variant's are its
own. Its checks' tests read their own (ledare/listing.bzl,
`known_arguments`): the symmetry test `symmetry` and `drops`, the
matching test `matching`, the electromigration test
`electromigration`, the DRC test `drc` and `antenna`, and the spec test
after layout `postlayout`.""",
        "layout": """The block's layout: its layout generator,
"module:function" as `generator`; for a block drawn from its stick
diagram, the diagram's short path, "blocks/mirror_bank/mirror_bank.stk",
with `diagram` set; for one drawn from its procedural layout, the
script's short path, with `layout_script` set; or None for a block
without a layout. A tool that draws it in its process gets the reference
that `_drawer_reference` (ledare/ledare.bzl) makes of any of them.""",
        "layout_generator": """The FilesToRunProvider of the binary that
draws the layout from a parameter file on a process
(`name_layout_generator`; ledare/layout/generate.py), in the exec
configuration, which `block_layout` runs (ledare/layout/layout.bzl), or
None for a block without a layout of Python's.""",
        "layout_script": """For a block whose layout is its procedural
layout (`ledare_block`'s `layout`, a `.stk.star` file), a struct of what draws
it: `file`, the script; `descriptors`, the descriptor set of the protos of
the block's code, by which its parameters are read
(`name_parameters_descriptors`); `pdks`, the block's processes, as a
tuple; `block`, the block's label; `subcell_depth`, the levels of its
subcells, as a diagram's, whose chains its layout targets declare
(ledare/layout/layout.bzl, `_script_actions`); and `host`, the File of the
host's program, `script_layout`, in the configuration of the tools that
draw it in their process (ledare/ledare.bzl, `_drawer_reference`).
`block_layout` draws it in its own actions. None for a block whose layout
is a stick diagram or Python's, or that has none; a variant's is its
block's.""",
        "owner": """The label of the block whose code and parameters
message these are, as `block` is written: a block's own `block`, and a
variant's block's `owner`, also for a variant of a variant. Whether a
variant is in its owner's package decides which fields it may set, and a
target of the same owner's code is no other block's to the children
test.""",
        "parameters_encoder": """The FilesToRunProvider of the binary that
writes a parameter file of the block's in binary (`name_parameters_encoder`;
ledare/binary_parameters.py), in the exec configuration, which
`name_<pdk>_parameters_binary` runs. It imports the block's code without
its layout's. Every block has it.""",
        "parameters_files": """Dict from process to the File of the
block's parameters there, as every target of the block uses them
(`name_<pdk>_parameters`): its parameter file, or the file built from it
and its `parameters`, with a parent's children's filled in. Keyed in the
order of `processes`.""",
        "parameters_merger": """The FilesToRunProvider of the binary that
builds a parameter file from a file and a dict of values, and a parent's
from its children's files too (`name_merged_parameters`;
ledare/merged_parameters.py), in the exec configuration. Every block has
it, also one that states no `parameters`.""",
        "process": """The module that states the gradients across the die
that every spec assumes, as blocks/process.py does, e.g.
"blocks.process", which a spec of data's checks are given (`--process` of
ledare/spec/dut, and of the sweep); or None. A variant's is its block's.""",
        "process_library": """Of a spec of data that names one, the
target of the module that states the gradients across the die that every
spec assumes (`spec_of_data`'s `process`), which a spec check's `dut`
program imports by `process`, through `_block_libraries` of ledare.bzl;
else None. A variant's is its block's.""",
        "processes": """The block's processes, the PDK names that its
parameters and requirements are keyed by, in the order of
`parameters_files`, then `parameters`.""",
        "requirements_checker": """The FilesToRunProvider of the binary
that builds and checks a requirement file against the spec's requirements
message (`name_requirements_check`; ledare/requirements.py), in the exec
configuration, or None for a block without a spec.""",
        "requirements_files": """Dict from process to the File of the
block's requirements there, checked against the spec's requirements
message (`name_<pdk>_requirements`). Keyed in the order of `processes`;
empty for a block without a spec, which has no requirements.""",
        "script": """For a block whose schematic is a file
(`ledare_block`'s `schematic`, a script, `.schi.star`, or a drawn schematic,
`.schi`), a struct of `file`, the file; `descriptors`, the descriptor set
of the protos of the block's `deps` and children, by which its parameters
are read (`name_parameters_descriptors`); and `parameters_type`, the full
name of its parameters message; from which `name_<pdk>_schematic_circuit`
makes the actions of its front end, its extension's, and of the finish
(ledare/schematic/procedural/script.bzl). None for a block whose schematic
is Python's; a variant's is its block's.""",
        "simulations": """The spec checks' schedule, a
`simulation_schedule(...)` struct of `stages`, by
which each spec check's pool (`spec_simulations`) plans and simulates.""",
        "spec": """The spec's class, "module:Class" as `generator`, a spec of
data's, "ledare.spec.data_spec:<path>", `<path>` its hooks' file's in the
runfiles (`spec_file`), which a program that has the file in its runfiles
imports as a spec's class (ledare/spec/data_spec.py), and an action's
program by the file's path in the execution root (`spec_arguments`); or
None for a block without a spec, which has no spec checks.""",
        "spec_data": """The block's spec as data, its bench, spec and the
files that read them, a LedareSpecDataInfo (ledare/spec/runner/runner.bzl),
whose checks the runner plans, simulates and reports
(ledare/spec/simulation.bzl and report.bzl), and whose `file`, the whole
spec's, the sweep imports, as it runs the spec's tests; or None for a
block without a spec. A variant's is its block's.""",
        "spec_file": """Of a spec of data, the File of its hooks,
`name_hooks_spec` (`hooks_spec` of ledare/spec/runner/runner.bzl), which
`spec` names, and which no runfiles of the block's code carry: a rule
whose program imports the spec gives it the file, as an input of its
action (`spec_arguments`) or in its runfiles. None for a block without a
spec. A variant's is its block's.""",
        "spec_libraries": """Of a spec of data, the target of the libraries
that import it as a spec's class, //ledare/spec:data_spec, and the
gradients' module (`name_spec_deps`), which the block's code doesn't carry,
so that an edit of what they link, the format's crate among it, reruns no
program that doesn't read the spec; the programs that read it depend on
them through `_block_libraries` of ledare.bzl. None for a block without a
spec. A variant's is its block's.""",
        "symmetry_simulations": """The symmetry test's schedule, a
`simulation_schedule(...)` struct as `simulations`.""",
        "transient_figures": """Dict from process to the block's own
figures there for its devices' transients, by device class, in place of
the voltage figures that hold them at DC, as `ledare_block`'s and
`ledare_variant`'s `transient_figures` has them: a dict from a class to a
dict of `peak`, `duty` and `why`, which reach the voltage test and the
sign-off table alone (`transient_figure_arguments` in listing.bzl). A
process without figures has no key; a variant's are its own.""",
        "unchecked": """Dict from a check's key to why it has nothing to
read in the block, a fact of the use that `ledare_block`'s and
`ledare_variant`'s `unchecked` states, the same on every process: the
electromigration test's where the block's spec declares no DC state and
no activity, or where the block has no spec, which the test requires
there and refuses where its spec declares either; the symmetry test's of
`drops` where a matched group asks for them and the spec declares no DC
state. Empty for none; a variant's is its own.""",
        "unsimulated": """Dict from a kind of simulation that the spec
checks leave out, `monte_carlo` or `gradients` (`UNSIMULATED` in
ledare/listing.bzl), to why, as `ledare_block`'s and `ledare_variant`'s
`unsimulated` states it, the same on every process: the checks' actions,
before layout and after it, run none of the spec's tests that declare a
measurement of that kind, nor plan their simulations, getting the kinds alone
(the runner's `--unsimulated`, ledare/spec/simulation.bzl and
report.bzl), and the sign-off and qualification tables say why. Empty for
none; a variant's is its own.""",
    },
)

def check_process(info, pdk):
    """Fails unless `pdk` is one of the processes of the block of `info`.

    A rule that builds a check of a block on a process, from the block's
    LedareBlockInfo `info`, calls it first, so that a check on a process
    that the block has no parameters on fails to build, naming the
    processes that it has.

    Args:
      info: The block's LedareBlockInfo.
      pdk: The process.
    """
    if pdk not in info.processes:
        fail("%s has no parameters on %s, only on %s" % (info.block, pdk, ", ".join(info.processes)))

def check_layout(info):
    """Fails unless the block of `info` has a layout.

    A rule that reads the block's layout from its LedareBlockInfo `info`,
    to draw or check it, calls it first. The macros make such rules only
    for a block with a layout: a block's BUILD file states whether it has
    one (`layout` or `layout_py`), and a variant's states it of its block
    (`has_layout`), which the variant's parameters and requirements check
    against the block's LedareBlockInfo. So this fails only for a rule made
    by hand, naming the block.

    Args:
      info: The block's LedareBlockInfo.
    """
    if not info.layout:
        fail("%s has no layout generator, so it has no layout to draw or check" % info.block)

def spec_arguments(info):
    """The spec's argument of a program that an action runs, and its files.

    The spec's class, a spec of data's, is its hooks' file (`spec_file`),
    which the action takes as an input of its own, named by its path in the
    execution root, so that an edit of the spec reruns only the actions
    whose programs read it (decisions/specs.md, "A spec of data reaches
    only the actions that read it, ..."). A block without a spec has
    neither.

    Args:
      info: The block's LedareBlockInfo.

    Returns:
      A struct of `args`, a list of no argument or one, and `files`, the
      action's further inputs.
    """
    if not info.spec:
        return struct(args = [], files = [])
    module, _, _ = info.spec.partition(":")
    return struct(args = ["--spec=%s:%s" % (module, info.spec_file.path)], files = [info.spec_file])
