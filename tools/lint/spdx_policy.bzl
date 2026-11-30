"""The source paths and HawkEye styles for first-party SPDX notices."""

SPDX_DIRECTORIES = {
    "blocks": "Apache-2.0",
    "docs": "Apache-2.0",
    "framework_tests": "GPL-3.0-only",
    "ledare": "GPL-3.0-only",
    "public_api_tests": "GPL-3.0-only",
}

SPDX_STYLES = {
    "doubleslash": ["c", "cc", "cjs", "cpp", "h", "hh", "hpp", "js", "mjs", "proto", "rs", "ts"],
    "script": ["bazel", "bench", "bzl", "py", "pyi", "schi", "sh", "spec", "star", "stk", "txtpb"],
    "slashstar": ["css"],
    "spice": ["spice"],
    "xml": ["html", "lyp", "md"],
}

_EXCLUDES = {
    "docs": [
        # The PDK rule indexes cite this inventory by exact source line.
        "/proposals/done/pdk_rules.md",
    ],
    "framework_tests": [
        # Generated golden snapshots.
        "/golden/**",
    ],
    "ledare": [
        # These rule indexes contain text quoted from the foundry manuals.
        "/pdk/gf180mcuD_rules.txtpb",
        "/pdk/sky130A_rules.txtpb",
        # Extracted netlists, a serialized KLayout layer palette, and a
        # generated table of Python's Unicode character properties.
        "/circuit/testdata/pair_*.spice",
        "/sim/testdata/inverter_sky130.spice",
        "/view/layout/gds/testdata/square.lyp",
        "/python_printable.rs",
        # These inputs pin the parser's diagnostics, including source lines.
        "/layout/procedural/fixtures/*.stk.star",
        "/layout/stick/frontend/fixtures/*.stk",
        "/schematic/format/declare_fixtures/*.schi",
        "/schematic/format/fixtures/*.schi",
        "/schematic/procedural/fixtures/*.schi.star",
        # Generated textproto snapshots.
        "/layout/draw/draw_test_expected.txtpb",
        "/layout/extraction/testdata/python_cases.txtpb",
        "/layout/routing/lowering/metric_expectations.txtpb",
        "/layout/routing/lowering/testdata/failed_*.txtpb",
        "/layout/routing/lowering/testdata/refused_request.txtpb",
        "/layout/testdata/cornered.txtpb",
        "/signoff/electromigration/lu_references.rs",
        # Empty files left by the removal of the Python tests they once held.
        "/spec/coupling_test.py",
        "/spec/gradient_test.py",
        "/spec/gradients_python_test.py",
        "/spec/spec_test.py",
    ],
}

def _spdx_configs_impl(ctx):
    configs = []
    for directory, license in SPDX_DIRECTORIES.items():
        config = ctx.actions.declare_file(directory + ".licenserc.toml")
        includes = ["*." + extension for extensions in SPDX_STYLES.values() for extension in extensions]
        ctx.actions.write(config, """[header]
text = '''
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: %s
'''
keywords = ["spdx-filecopyrighttext", "spdx-license-identifier"]

[files]
root = "{{ cwd }}/%s"
includes = %s
excludes = %s

[styles.spice]
kind = "line"
prefix = "* "
""" % (license, directory, repr(sorted(includes)), repr(["*_golden.txtpb"] + _EXCLUDES.get(directory, []))) +
                                  "".join([
                                      '\n[[rules]]\nextensions = %s\nstyle_out = "%s"\n' % (repr(extensions), style)
                                      for style, extensions in SPDX_STYLES.items()
                                  ]))
        configs.append(config)
    return [DefaultInfo(files = depset(configs))]

spdx_configs = rule(implementation = _spdx_configs_impl)
