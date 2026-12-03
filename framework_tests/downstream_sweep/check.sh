#!/bin/sh
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

# Gate M of proposals/done/bazel_sweeps.md: a module that uses Ledare declares a
# block of its own and sweeps it from a package of no special name. The
# module is made as project_template/README.md's quick start makes one, from
# this checkout's project_template/ as it is now, with Ledare by a
# `local_path_override` to this checkout in place of the template's
# `git_override`, and this directory's packages (`gates`, `explore`) copied
# in; it is built in a temporary directory with an output base of its own,
# which the script shuts down and deletes, so that it runs beside any other
# Bazel command of the checkout. No test of this workspace can build another
# module, so it is run by hand, from anywhere in the checkout; its arguments
# go to each Bazel command, as `--local_resources=cpu=12`, and
# $BAZEL_STARTUP_OPTIONS to each as startup options, as
# `--host_jvm_args=-Xmx4g`. Its first run builds Ledare's tools under
# external/ledare+/, which the checkout's own builds don't share.
#
# It checks:
# - that the block's own tests pass, its spec and sign-off among them;
# - that `//explore:widths`, a sweep of it, builds with `--keep_going`, and
#   that its table, read from the build's event file by `widths_table`, has
#   each of its variants with a size and the spec's columns;
# - that the module's `//...` builds;
# - each way in which a sweep of the module, at the package path and name of
#   a sweep of Ledare's repository, could place that sweep's child variant,
#   refused: each case's `<case>.bazel` here, which no package of the
#   module holds, so that `//...` builds, made the module's
#   ledare/tests/estimates_test/BUILD.bazel for its own build.
set -u
workspace=$(git rev-parse --show-toplevel) || exit 1
here=$workspace/framework_tests/downstream_sweep
# Without a temporary directory of its own, every path below would be one of
# the root's.
copy=$(mktemp -d) || exit 1
[ -n "$copy" ] && [ -d "$copy" ] || exit 1
module=$copy/project
status=0

# Bazel in the module, with the caller's startup options and then the
# module's own output base, which comes last so that no `--output_base` of
# $BAZEL_STARTUP_OPTIONS can stand in for it: the cleanup expunges and shuts
# down this output base, and no other.
bazel_in_module() {
  # shellcheck disable=SC2086
  (cd "$module" && bazel ${BAZEL_STARTUP_OPTIONS:-} "--output_base=$copy/output" "$@")
}

cleanup() {
  if [ -d "$module" ]; then
    bazel_in_module clean --expunge > /dev/null 2>&1
    bazel_in_module shutdown > /dev/null 2>&1
  fi
  chmod -R u+w "$copy" 2> /dev/null
  rm -rf "$copy"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

fail() {
  echo "FAIL $1"
  status=1
}

# The quick start's "Set up the project directory": the template, its files
# as the checkout has them, tracked and not ignored, in an empty directory,
# and `git init`.
mkdir "$module"
(cd "$workspace/project_template" &&
  git ls-files -z --cached --others --exclude-standard . |
  tar --null -T - -cf -) | (cd "$module" && tar -xf -)
git -C "$module" init -q

# In place of the quick start's pin of a commit: Ledare at this checkout.
awk -v path="$workspace" '
  /^git_override\(/ {
    skip = 1
    printf "local_path_override(\n    module_name = \"ledare\",\n    path = \"%s\",\n)\n", path
    next
  }
  skip && /^\)/ { skip = 0; next }
  !skip { print }
' "$module/MODULE.bazel" > "$module/MODULE.bazel.new"
mv "$module/MODULE.bazel.new" "$module/MODULE.bazel"
if ! grep -q 'local_path_override' "$module/MODULE.bazel" ||
  grep -q 'git_override' "$module/MODULE.bazel"; then
  echo "FAIL the template's git_override wasn't replaced"
  exit 1
fi

# The module's own packages.
cp -R "$here/gates" "$here/explore" "$module/"

# The block's own tests: its spec, its sign-off, DRC and LVS among them.
if bazel_in_module test "$@" //gates:all; then
  echo "ok   //gates:all passed"
else
  fail "//gates:all"
fi

# The sweep, as docs/sweeps.md builds one, and its table, read from the
# build's event file.
events=$copy/widths.json
table=$copy/widths.txt
record=$copy/widths.txtpb
bazel_in_module build "$@" --keep_going --build_event_json_file="$events" \
  //explore:widths
built=$?
if bazel_in_module run "$@" //explore:widths_table -- --events="$events" \
  --table="$table" --record="$record"; then
  echo "ok   //explore:widths_table read the build's events (the build exited $built)"
  cat "$table"
else
  fail "//explore:widths_table"
fi
if [ "$built" -ne 0 ]; then
  fail "//explore:widths built with errors"
fi
if [ -f "$table" ]; then
  header=$(head -n 1 "$table")
  for column in variant "size µm" DRC LVS signoff volts area delay; do
    case $header in
      *"$column"*) ;;
      *) fail "the table has no \`$column\` column: $header" ;;
    esac
  done
  for variant in wn1p0um_wp2p5um wn1p0um_wp3p0um wn1p2um_wp2p5um \
    wn1p2um_wp3p0um; do
    row=$(grep "^$variant " "$table")
    if [ -z "$row" ]; then
      fail "the table has no row of $variant"
      continue
    fi
    # Its size, as the layout's cells give it, and a measurement before and
    # after layout.
    if ! printf '%s\n' "$row" | grep -qE '^[^ ]+ +[0-9.]+x[0-9.]+ ' ||
      ! printf '%s\n' "$row" | grep -qE '[0-9.]+ps / [0-9.]+ps'; then
      fail "$variant's row has no size or no delay before and after layout: $row"
    fi
    case $row in
      *error*) fail "$variant's row has an error: $row" ;;
    esac
  done
  [ "$status" -eq 0 ] && echo "ok   the table has each variant with its size and the spec's columns"
else
  fail "//explore:widths_table wrote no table at $table"
fi

# Everything that the module declares: the block, the sweep's reports.
if bazel_in_module build "$@" //...; then
  echo "ok   //... built"
else
  fail "//..."
fi

# expect <case> <words that its failure must hold>
expect() {
  case=$1
  words=$2
  shift 2
  package=$module/ledare/tests/estimates_test
  mkdir -p "$package"
  cp "$here/$case.bazel" "$package/BUILD.bazel"
  # --keep_going, so that every target's refusal is said, not the first that
  # analysis reaches, which varies from build to build.
  said=$(bazel_in_module build --nobuild --keep_going "$@" //ledare/tests/estimates_test:all 2>&1)
  built=$?
  rm -rf "$module/ledare"
  if [ "$built" -ne 0 ] && printf '%s\n' "$said" | grep -qF -- "$words"; then
    echo "ok   $case refused: $words"
  else
    fail "$case:"
    printf '%s\n' "$said" | grep -E 'ERROR|Error' | head -5
  fi
}

expect placements "@@//ledare/tests/estimates_test:parent_swept: \`placements\` declares a sweep's own variants' rules directly, for Ledare's tests of which children a sweep's variant may place, in the packages of Ledare's own tests alone (//ledare/tests/ in Ledare's repository)" "$@"
expect children "target '@@ledare+//ledare/tests/estimates_test:parent_swept_own_child_resistor-' is not visible from" "$@"
exit $status
