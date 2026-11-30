"""The source paths and HawkEye styles for first-party SPDX notices."""

SPDX_COPYRIGHT_HOLDER = "Lumiary AB"

SPDX_DIRECTORIES = {
    "blocks": "Apache-2.0",
    "docs": "Apache-2.0",
    "framework_tests": "GPL-3.0-only",
    "ledare": "GPL-3.0-only",
}

SPDX_STYLES = {
    "doubleslash": ["c", "cc", "cjs", "cpp", "h", "hh", "hpp", "js", "mjs", "proto", "rs", "ts"],
    "script": ["bazel", "bench", "bzl", "py", "pyi", "schi", "sh", "spec", "star", "stk", "stkexp", "txtpb"],
    "slashstar": ["css"],
    "spice": ["spice"],
    "xml": ["html", "lyp", "md"],
}

_EXCLUDES = {
    "ledare": [
        # These rule indexes contain text quoted from the foundry manuals.
        "/pdk/gf180mcuD_rules.txtpb",
        "/pdk/sky130A_rules.txtpb",
    ],
}

def _spdx_configs_impl(ctx):
    configs = []
    for directory, license in SPDX_DIRECTORIES.items():
        config = ctx.actions.declare_file(directory + ".licenserc.toml")
        includes = ["*." + extension for extensions in SPDX_STYLES.values() for extension in extensions]
        excludes = _EXCLUDES.get(directory, [])
        ctx.actions.write(config, """[header]
text = '''
SPDX-FileCopyrightText: %s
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
""" % (SPDX_COPYRIGHT_HOLDER, license, directory, repr(sorted(includes)), repr(excludes)) +
                                  "".join([
                                      '\n[[rules]]\nextensions = %s\nstyle_out = "%s"\n' % (repr(extensions), style)
                                      for style, extensions in SPDX_STYLES.items()
                                  ]))
        configs.append(config)
    return [DefaultInfo(files = depset(configs))]

spdx_configs = rule(implementation = _spdx_configs_impl)
