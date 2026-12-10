# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The source paths and HawkEye styles for first-party SPDX notices."""

SPDX_COPYRIGHT_HOLDER = "Lumiary AB"

SPDX_DIRECTORIES = {
    "blocks": "Apache-2.0",
    "docs": "Apache-2.0",
    "framework_tests": "GPL-3.0-only",
    "ledare": "GPL-3.0-only",
    "pdks": "Apache-2.0",
    "tools": "Apache-2.0",
}

SPDX_STYLES = {
    "doubleslash": ["c", "cc", "cjs", "cpp", "h", "hh", "hpp", "js", "mjs", "proto", "rs", "ts"],
    "script": ["bazel", "bench", "bzl", "commented.txt", "look", "py", "pyi", "schi", "sh", "sh.tpl", "spec", "star", "stk", "stkexp", "txtpb"],
    "slashstar": ["css", "h.in"],
    "spice": ["spice"],
    "xml": ["html", "lyp", "md"],
}

def _spdx_configs_impl(ctx):
    configs = []
    for directory, license in SPDX_DIRECTORIES.items():
        config = ctx.actions.declare_file(directory + ".licenserc.toml")
        includes = ["*." + extension for extensions in SPDX_STYLES.values() for extension in extensions]
        ctx.actions.write(config, """[header]
text = '''
SPDX-FileCopyrightText: %s
SPDX-License-Identifier: %s
'''
keywords = ["spdx-filecopyrighttext", "spdx-license-identifier"]

[files]
root = "{{ cwd }}/%s"
includes = %s

[styles.spice]
kind = "line"
prefix = "* "
""" % (SPDX_COPYRIGHT_HOLDER, license, directory, repr(sorted(includes))) +
                                  "".join([
                                      '\n[[rules]]\nextensions = %s\nstyle_out = "%s"\n' % (repr(extensions), style)
                                      for style, extensions in SPDX_STYLES.items()
                                  ]))
        configs.append(config)
    return [DefaultInfo(files = depset(configs))]

spdx_configs = rule(implementation = _spdx_configs_impl)
