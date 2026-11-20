"""A port's comparison of a block's spec of data with its Python spec.

Until its switch, a block whose bench and spec are ported to data keeps its
Python spec, which its checks run; `spec_comparison` runs the spec of data
beside each of them, as the runner would check the block at the switch, and
holds its reports to the Python check's, record by record
(ledare/spec/comparison.py; decisions/specs.md, "A port holds each check of
its spec of data to its Python spec's, ..."). At the switch, the block names
the spec of data as its spec, and the comparison goes.
"""

load("@rules_python//python:py_test.bzl", "py_test")
load("//ledare:users.bzl", "USERS")
load("//ledare/spec:report.bzl", "spec_report")
load("//ledare/spec:simulation.bzl", "spec_simulations")
load("//ledare/spec/runner:runner.bzl", "spec_data")

visibility(USERS)

def _quoted(text):
    """`text` as one word of a test's `args`.

    Bazel splits a test's `args` as a shell does.

    Args:
      text: The word.

    Returns:
      It quoted.
    """
    return "'" + text.replace("'", "'\"'\"'") + "'"

def _block(target):
    """The target of `target`'s block that its checks read.

    An unfinished block's `name` fails to build, and its checks read its
    `name_library` (ledare.bzl, `_library`), which the BUILD file defines
    before the comparison; a finished block's are its `name`.

    Args:
      target: The block's `name` or a variant's.

    Returns:
      The label, in this package.
    """
    library = target + "_library"
    return ":" + (library if native.existing_rule(library) else target)

def spec_comparison(name, spec, targets, layout = True, moved = {}, visibility = None):
    """The block's spec of data checked beside each of its Python checks.

    For each target and process, and with `layout` after layout too, the
    check of the block that ledare_block or ledare_variant makes,
    `<target>_<pdk>` or `<target>_<pdk>_postlayout`, is run again with
    `spec` as its spec: its pool and its report, the runner's
    (`name_<check>_simulations`, `name_<check>_report`), on the block under
    test that the check's own program writes, in as many shards as the
    Python check's report, and a test of them, `name_<check>`, which holds
    each shard's report to the Python check's of its number, and then their
    merged reports: every test, condition, expectation and figure, and what
    else they record, the Python's, but each figure that `moved` lists for
    the check, within its tolerance. Its requests may differ from the Python
    check's, and its solver actions are its own, under its own pool's name.

    Args:
      name: The comparison, the prefix of its targets' names.
      spec: The block's spec of data, `spec_of_data(...)`, as its
        `ledare_block` will name it at the switch.
      targets: Dict from each target to compare, the block's `name` or a
        variant's, in this package, defined above the comparison, to its
        processes; an unfinished one too, whose checks read its
        `name_library`.
      layout: Whether the targets have layouts: their checks read their
        cells, and their checks after layout are compared too.
      moved: Dict from a check, `<target>_<pdk>` or
        `<target>_<pdk>_postlayout`, to the figures that the spec of data
        moves of it, each by its item as `known_violations` names one,
        "<test>: <label>", to `{"tolerance": <fraction>, "why": "..."}`: its
        figures within that fraction of the Python's.
      visibility: The tests' visibility.
    """
    known = []
    for target, pdks in targets.items():
        for pdk in pdks:
            known.append(target + "_" + pdk)
            if layout:
                known.append(target + "_" + pdk + "_postlayout")
    for check in moved:
        if check not in known:
            fail("moved: %s is no check of the comparison %s, whose checks are %s" % (check, name, ", ".join(known)))
        for item, entry in moved[check].items():
            if sorted(entry.keys()) != ["tolerance", "why"] or not entry["why"].strip():
                fail("moved: %s's %s states its tolerance and why, as {\"tolerance\": 1e-15, \"why\": \"...\"}" % (check, item))
    data = name + "_data_spec"
    spec_data(name = data, data = spec, visibility = ["//visibility:private"])
    process = None
    if spec.process:
        found = native.package_relative_label(spec.process)
        process = (found.package + "/" + found.name).replace("/", ".")
    for target, pdks in targets.items():
        for pdk in pdks:
            drawn = ":" + target + "_" + pdk + "_layout" if layout else None
            checks = [(target + "_" + pdk, None, None)]
            if layout:
                checks.append((
                    target + "_" + pdk + "_postlayout",
                    target + "_" + pdk + "_extracted.spice",
                    target + "_" + pdk + "_lvs_report.binpb",
                ))
            for check, extracted, lvs in checks:
                prefix = name + "_" + check
                spec_simulations(
                    name = prefix + "_simulations",
                    testonly = True,
                    block = _block(target),
                    pdk = pdk,
                    dut = ":" + check + "_block_under_test",
                    runner = ":" + check + "_simulations_plan",
                    layout = drawn,
                    extracted = extracted,
                    lvs = lvs,
                    models = "//ledare/pdk:" + pdk + "_models",
                    mismatch_models = "//ledare/pdk:" + pdk + "_mismatch_models",
                    spec_data = ":" + data,
                    process = process,
                    tags = ["manual"],
                )
                spec_report(
                    name = prefix + "_report",
                    testonly = True,
                    block = _block(target),
                    pdk = pdk,
                    runner = ":" + check + "_report_tool",
                    simulations = ":" + prefix + "_simulations",
                    layout = drawn,
                    extracted = extracted,
                    lvs = lvs,
                    # As many shards as the Python check's, each dealt its
                    # cases as the Python's of its number is.
                    shards_as = ":" + check + "_report",
                    spec_data = ":" + data,
                    tags = ["manual"],
                )
                listed = []
                for item, entry in sorted(moved.get(check, {}).items()):
                    listed += [
                        "--moved=" + _quoted(item),
                        "--tolerance=%r" % entry["tolerance"],
                        "--why=" + _quoted(entry["why"]),
                    ]
                py_test(
                    name = prefix,
                    size = "small",
                    main_module = "ledare.spec.comparison",
                    args = [
                        "--check=" + check,
                        "--python",
                        "$(rlocationpaths :" + check + "_report)",
                        "--data",
                        "$(rlocationpaths :" + prefix + "_report)",
                    ] + listed,
                    data = [":" + check + "_report", ":" + prefix + "_report"],
                    visibility = visibility,
                    deps = ["//ledare/spec:comparison"],
                )
