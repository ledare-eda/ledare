<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# KLayout under Bazel

Bazel builds [KLayout](https://www.klayout.de/) from its pinned source release,
for the DRC decks that PDKs ship for it (GF180MCU's signoff DRC, and SKY130's
manufacturing rules, which Ledare runs besides Magic's deck). There is no GUI:
the build is KLayout without Qt, with Ruby, and its entry point is `strmrun`,
which runs a Ruby script or a DRC or LVS deck.

```bash
bazel run //third_party/klayout:strmrun -- path/to/deck.drc -v input=top.gds -v report=top.lyrdb
```

`-v name=value` sets the global `$name` in the script, as
`klayout -b -r deck.drc -rd name=value` does. `//third_party/klayout:strmrun` is
a launcher around the build; relative paths on its command line are taken from
the directory `bazel run` was invoked in.

`//tools/eda/tests:klayout_gf180_drc_test` runs GF180MCU's deck on a clean and a
dirty layout. Ledare's layout tests run the decks that PDKs' descriptors name on
every block (`ledare/layout/eda.py`).

## The build

[`klayout.BUILD.bazel`](klayout.BUILD.bazel) builds the release tarball with
Bazel's own C++ rules. Nothing runs KLayout's `build.sh`, and no qmake or Qt is
needed. It follows what `build.sh -without-qt -nopython` builds, limited to what
`strmrun` links:

| Part | State | Note |
| -- | -- | -- |
| Core libraries (`tl`, `gsi`, `db`, `pex`, `rdb`, `lib`) | in |  |
| Ruby, with the DRC and LVS engines | in | Ruby from `@portable_ruby`, see below |
| Stream formats: GDS2, OASIS, CIF, DXF, LEF/DEF, Magic, MALY, PCB | in |  |
| LStream format | out | needs its bundled Cap'n Proto |
| Python | out | the stub stands in; the pip `klayout` is separate |
| Qt: GUI, Qt bindings, `RBA::Application` | out |  |
| curl, libpng, libgit2 | out | HTTP streams, images, macro packages from git |
| expat, zlib | in | from their Bazel modules |

Upstream builds each module as a shared library and loads the stream formats as
plugins with `dlopen()`. Here everything is linked statically into one
executable. Modules register their formats and scripting classes from static
initializers, so every library is `alwayslink`. Three modules define their
"force link" variable in a header without `static`, unlike the others, which
only works with one shared library per module;
[`force_link.patch`](force_link.patch) adds it.

[`type_traits.patch`](type_traits.patch) adds the missing `<type_traits>`
include to `gsiClass.h`, which uses `std::is_polymorphic`. LLVM 23's libc++ no
longer includes it transitively through `<memory>`.

KLayout embeds the Ruby scripts of its DRC and LVS engines through Qt's resource
system. Without Qt, `scripts/pyqrc.py` turns the `.qrc` files into C++, as
klayout.pri does; here it runs as a `py_binary` on Bazel's Python.

The compiler is the Clang pinned in `MODULE.bazel`, as for the rest of the
repository. The launcher applies a Bazel transition to build `strmrun` and its
dependencies in `opt` mode, even when the caller uses `fastbuild` or `dbg`.
Optimization comes from the toolchain, including for expat and zlib, rather than
from a hardcoded `-O2` on KLayout's own sources.

## Ruby

Ruby comes from
[bazel-contrib/portable-ruby](https://github.com/bazel-contrib/portable-ruby),
the relocatable builds rules_ruby uses ([`ruby.BUILD.bazel`](ruby.BUILD.bazel)).
`//third_party/klayout:ruby` and `:ruby_stdlib` select matching archives for the
target platform: Linux x86-64, macOS ARM64 or macOS x86-64. The Mac releases use
[`ruby_macos.BUILD.bazel`](ruby_macos.BUILD.bazel): their versioned static
library, their own architecture headers and CoreFoundation, without Linux's
libcrypt or librt. All three archives pin the same Ruby version. The release has
no shared libruby, so `libruby-static.a` is linked in whole, and `strmrun`
exports its symbols: Ruby's C extensions (`etc.so`, which GF180MCU's deck loads)
resolve Ruby's API against the executable that loads them.

The embedded Ruby looks for its standard library under an install prefix, and a
Bazel build has none. The launcher points `RUBYLIB` at the copy in its runfiles
and turns RubyGems off, so nothing installed on the host is loaded. The
architecture directory is found through the selected release's `rbconfig.rb`,
including its Darwin version on macOS. `:ruby_runtime_test` checks this launcher
with both a pure Ruby library and the native `etc` extension, with invalid
inherited Ruby paths.

## Differences from `klayout -b`

Decks written for the GUI application can use `RBA::Application`, which only
exists with Qt. GF180MCU's deck asks it for KLayout's version, to warn about
parallel workers before 0.30.9;
[`//third_party/pdk:gf180mcu_klayout_drc.patch`](../pdk/gf180mcu_klayout_drc.patch)
skips that check when there is no application. A stand-in `RBA::Application`
would not work: the DRC engine takes one to mean it runs in the GUI.

The deck's `workers` option forks Ruby processes, which works the same here.

## Bumping the version

1. Update the `klayout` archive in `MODULE.bazel` (URL, `strip_prefix` and
   `sha256`) and `VERSION` in [`module.bzl`](module.bzl).
2. Compare the `.pro` files of the modules built here with the previous release:
   a new conditional source file belongs in an `exclude` list, a new module in
   `klayout.BUILD.bazel`.
3. Check that `force_link.patch` and `type_traits.patch` still apply, or that
   upstream fixed them.
4. For a new Ruby, update all three portable Ruby archives and
   `RUBY_VERSION_CODE` in `module.bzl` (`MAJOR * 10000 + MINOR * 100 + TEENY`
   from `RbConfig`), and the `lib/ruby/<version>` paths in both Ruby BUILD files
   and `defs.bzl`. Check each release's `RbConfig::CONFIG["LIBRUBYARG_STATIC"]`
   for its link libraries.
