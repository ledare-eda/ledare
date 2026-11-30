# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Settings and the module macro shared by klayout.BUILD.bazel."""

load("@rules_cc//cc:cc_library.bzl", "cc_library")

VERSION = "0.30.12"

# MAJOR * 10000 + MINOR * 100 + TEENY of the Ruby in @portable_ruby.
RUBY_VERSION_CODE = "30411"

# As klayout.pri sets them; KLAYOUT_VERSION_DATE and _REV are left to their
# placeholders in version.h.
DEFINES = [
    "HAVE_EXPAT",
    "HAVE_RUBY",
    "HAVE_RUBY_VERSION_CODE=" + RUBY_VERSION_CODE,
    "KLAYOUT_VERSION=" + VERSION,
    "KLAYOUT_MAJOR_VERSION=" + VERSION.split(".")[0],
    "KLAYOUT_MINOR_VERSION=" + VERSION.split(".")[1],
    "KLAYOUT_TINY_VERSION=" + VERSION.split(".")[2],
]

# klayout.pri builds with -std=c++11 when there is no Qt 6. The launcher builds
# KLayout and its dependencies in opt mode (defs.bzl). The warnings are
# upstream's to fix.
COPTS = [
    "-std=c++11",
    "-fvisibility=hidden",
    "-w",
]

def _resources(name, qrc):
    """Compiles `qrc` into a source file, as klayout.pri's new_qrc does."""
    directory = qrc.rpartition("/")[0]
    native.genrule(
        name = name,
        srcs = [qrc] + native.glob(
            [directory + "/**"],
            exclude = [qrc, directory + "/*.cc", directory + "/*.h"],
        ),
        outs = [name + ".cc"],
        cmd = "$(execpath :pyqrc) $(execpath {qrc}) -o $@".format(qrc = qrc),
        tools = [":pyqrc"],
    )
    return ":" + name

def klayout_module(name, directory, define = None, exclude = [], extra_srcs = [], resources = None, includes = [], deps = [], textual_hdrs = []):
    """A KLayout module: one directory of sources, built as one library.

    Args:
      name: The library's name.
      directory: The module's directory; its `.cc` files are the sources and
        its `.h` files the headers.
      define: The module's MAKE_*_LIBRARY macro, which its headers use to mark
        what the library exports.
      exclude: Files in `directory` that the module's `.pro` file leaves out.
      extra_srcs: Sources from elsewhere.
      resources: A `.qrc` file in `directory` whose files are compiled in.
      includes: More include directories.
      deps: The modules this one uses.
      textual_hdrs: Files the sources include as text.
    """
    srcs = native.glob([directory + "/*.cc"], exclude = [directory + "/" + f for f in exclude])
    srcs += extra_srcs
    if resources:
        srcs.append(_resources(name + "_resources", directory + "/" + resources))
    cc_library(
        name = name,
        srcs = srcs,
        hdrs = native.glob([directory + "/*.h"]),
        textual_hdrs = textual_hdrs,
        copts = COPTS,
        includes = [directory] + includes,
        local_defines = DEFINES + ([define] if define else []),
        alwayslink = True,
        deps = deps,
    )
