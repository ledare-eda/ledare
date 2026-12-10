#!/bin/sh
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

# Gate M of proposals/done/bazel_sweeps.md and step 2 of
# proposals/done/pdk_packages.md: a module that uses Ledare declares a `ledare_pdk`
# of its own (`//pdk:gf180mcuD`, over Ledare's gf180mcuD files, tools,
# simulator and estimates, with a list that leaves out `poly_currents`), builds
# a block of its own against it and sweeps it from a package of no special
# name. The module is made as project_template/README.md's quick start makes
# one, from this checkout's project_template/ as it is now, with Ledare by a
# `local_path_override` to this checkout in place of the template's
# `git_override`, and this directory's packages (`pdk`, `gates`, `explore`) and
# `pdks.bzl` copied in; it is built in a temporary directory with an output
# base of its own, which the script shuts down and deletes, so that it runs
# beside any other Bazel command of the checkout. No test of this workspace can
# build another module, so it is run by hand, from anywhere in the checkout;
# its arguments go to each Bazel command, as `--local_resources=cpu=12`, and
# $BAZEL_STARTUP_OPTIONS to each as startup options, as
# `--host_jvm_args=-Xmx4g`. Its first run builds Ledare's tools under
# external/ledare+/, which the checkout's own builds don't share.
#
# It checks:
# - that the block's own tests pass on its custom PDK, its spec and sign-off
#   among them;
# - that the left-out check (`poly_currents`) is absent from the block's
#   sign-off: neither run (absent from `signoff_reports` and
#   `electromigration_readings` actions) nor reported as missing (absent from
#   the sign-off test's JUnit XML, skipped as unlisted by `--test_filter`,
#   absent from the sign-off table, and recorded as unlisted in the sweep);
# - that `//explore:widths`, a sweep of it, builds with `--keep_going`, and
#   that its table, read from the build's event file by `widths_table`, has
#   each of its variants with a size and the spec's columns;
# - that the module's `//...` builds;
# - that a variant of the block in the block's own package may set a field
#   that the block doesn't expose, and that the same variant in another
#   package of the module, or in a package of the same path in another
#   module, is refused it (`same_package_variant.bazel`,
#   `other_package_variant.bazel`, `other_repository_variant.bazel`, which no
#   package holds, so that `//...` builds, each made part of its package's
#   BUILD file for its own build);
# - each way in which a sweep of the module, at the package path and name of
#   a sweep of Ledare's repository, could place that sweep's child variant,
#   refused: each case's `<case>.bazel` here, which no package of the
#   module holds, so that `//...` builds, made the module's
#   ledare/tests/estimates_test/BUILD.bazel for its own build.
set -u
# The checkout's path whole: a command substitution drops every trailing
# newline, so the path's own too, were it not for the `x` after git's.
workspace=$(git rev-parse --show-toplevel && printf x) || exit 1
workspace=${workspace%x}
workspace=${workspace%?}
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
  # The link to the checkout first, so that nothing below reaches it, nor
  # stays behind when a second interrupt cuts the cleanup short.
  rm -f "$copy/ledare"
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

# In place of the quick start's pin of a commit: Ledare at this checkout, by
# a link to it beside the module, whose fixed path needs no quoting in
# Starlark, whatever characters the checkout's own path has.
ln -s "$workspace" "$copy/ledare" || exit 1
awk '
  /^git_override\(/ {
    skip = 1
    printf "local_path_override(\n    module_name = \"ledare\",\n    path = \"../ledare\",\n)\n"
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

# The module's own packages and PDK table (mapping `gf180mcuD` to `//pdk:gf180mcuD`).
cp -R "$here/pdk" "$here/gates" "$here/explore" "$module/"
cp "$here/pdks.bzl" "$module/pdks.bzl"

# The block's own tests: its spec, its sign-off, DRC and LVS among them.
if bazel_in_module test "$@" //gates:all; then
  echo "ok   //gates:all passed"
else
  fail "//gates:all"
fi

# Verify that the left-out check (`poly_currents`) is neither run nor reported
# as missing.
reports_aquery=$copy/signoff_reports.aquery
if bazel_in_module aquery "$@" //gates:inverter_gf180mcuD_signoff_reports \
  > "$reports_aquery"; then
  reports_ok=1
  for mnemonic in LedareDrc LedareSignoff LedareVoltagesReport \
    LedareElectromigrationReport LedareNarrowPolyReport; do
    if ! grep -q "Mnemonic: $mnemonic\$" "$reports_aquery"; then
      fail "signoff_reports aquery is missing expected mnemonic $mnemonic"
      reports_ok=0
    fi
  done
  if grep -qE 'Mnemonic: LedarePolyCurrentsReport|poly_currents_report\.binpb' \
    "$reports_aquery"; then
    fail "left-out check poly_currents has an action in signoff_reports"
    reports_ok=0
  fi
  [ "$reports_ok" -eq 1 ] &&
    echo "ok   poly_currents is not run in //gates:inverter_gf180mcuD_signoff_reports"
else
  fail "aquery //gates:inverter_gf180mcuD_signoff_reports"
fi

readings_aquery=$copy/electromigration_readings.aquery
if bazel_in_module aquery "$@" //gates:inverter_gf180mcuD_electromigration_readings \
  > "$readings_aquery"; then
  readings_ok=1
  for expected in voltages_readings.binpb narrow_poly_readings.binpb; do
    if ! grep -qF "$expected" "$readings_aquery"; then
      fail "electromigration_readings aquery is missing expected output $expected"
      readings_ok=0
    fi
  done
  if grep -qF "poly_currents_readings.binpb" "$readings_aquery"; then
    fail "left-out check poly_currents has a readings output in electromigration_readings"
    readings_ok=0
  fi
  [ "$readings_ok" -eq 1 ] &&
    echo "ok   poly_currents has no readings output in //gates:inverter_gf180mcuD_electromigration_readings"
else
  fail "aquery //gates:inverter_gf180mcuD_electromigration_readings"
fi

testlogs=$(bazel_in_module info "$@" bazel-testlogs)
signoff_xml=$testlogs/gates/inverter_gf180mcuD_signoff/test.xml
if [ -f "$signoff_xml" ]; then
  xml_ok=1
  cases=$(grep -c '<testcase ' "$signoff_xml")
  if [ "$cases" -ne 31 ]; then
    fail "expected 31 JUnit testcases in $signoff_xml, got $cases"
    xml_ok=0
  fi
  if grep -qE '<(failure|error)[ >]' "$signoff_xml"; then
    fail "$signoff_xml recorded a failure or error"
    xml_ok=0
  fi
  for key in drc antenna tap_distance voltages narrow_poly electromigration; do
    if ! grep -q "name=\"$key\"" "$signoff_xml"; then
      fail "$signoff_xml is missing expected testcase $key"
      xml_ok=0
    fi
  done
  if grep -q 'name="poly_currents"' "$signoff_xml"; then
    fail "left-out check poly_currents appeared in $signoff_xml"
    xml_ok=0
  fi
  [ "$xml_ok" -eq 1 ] &&
    echo "ok   //gates:inverter_gf180mcuD_signoff test.xml has 31 entries without poly_currents"
else
  fail "missing sign-off test JUnit XML at $signoff_xml"
fi

filter_out=$copy/filter_poly_currents.out
if bazel_in_module test "$@" --test_output=all --test_filter=poly_currents \
  //gates:inverter_gf180mcuD_signoff > "$filter_out" 2>&1; then
  if grep -qF "judged none of the 31 entries of gf180mcuD" "$filter_out"; then
    echo "ok   --test_filter=poly_currents passed and judged none of the 31 entries"
  else
    fail "--test_filter=poly_currents did not log 'judged none of the 31 entries of gf180mcuD'"
    cat "$filter_out"
  fi
else
  fail "--test_filter=poly_currents //gates:inverter_gf180mcuD_signoff"
  cat "$filter_out"
fi

signoff_table=$copy/inverter_signoff.md
if bazel_in_module run "$@" //gates:inverter_signoff_table > "$signoff_table"; then
  table_ok=1
  for expected in "| DRC:" "| LVS:" "| Voltages:" "| Narrow poly:" "| Electromigration:"; do
    if ! grep -qF "$expected" "$signoff_table"; then
      fail "sign-off table is missing expected row $expected"
      table_ok=0
    fi
  done
  if grep -qiE 'poly currents|poly_currents' "$signoff_table"; then
    fail "left-out check poly_currents appeared in //gates:inverter_signoff_table"
    table_ok=0
  fi
  [ "$table_ok" -eq 1 ] &&
    echo "ok   //gates:inverter_signoff_table omits poly_currents"
else
  fail "//gates:inverter_signoff_table"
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
if [ -f "$record" ]; then
  unlisted=$(awk '
    /^[[:space:]]*poly_currents \{$/ { in_pc = 1; next }
    in_pc && /^[[:space:]]*\}$/ { in_pc = 0; next }
    in_pc && /unchecked: "gf180mcuD doesn\\'\''t list it"/ { count++ }
    END { print count + 0 }
  ' "$record")
  if [ "$unlisted" -ne 4 ]; then
    fail "expected 4 variants with unlisted poly_currents in $record, got $unlisted"
  else
    echo "ok   sweep record marks poly_currents as unlisted on all 4 variants"
  fi
else
  fail "//explore:widths_table wrote no record at $record"
fi

# Everything that the module declares: the block and the sweep's check, which
# plans its variants' first round; the sweep's reports are `manual`, which the
# build of `//explore:widths` above built by its name.
if bazel_in_module build "$@" //...; then
  echo "ok   //... built"
else
  fail "//..."
fi

# variant <case> <BUILD file> <target> <words that its failure must hold, or
# "" to build>: <case>.bazel's loads put before the BUILD file and its other
# lines after it, the variant's parameters, <target>, built, and the BUILD
# file put back.
variant() {
  case=$1
  build_file=$2
  target=$3
  words=$4
  shift 4
  cp "$build_file" "$copy/BUILD.bazel.kept"
  {
    grep '^load(' "$here/$case.bazel"
    cat "$copy/BUILD.bazel.kept"
    grep -v '^load(' "$here/$case.bazel"
  } > "$build_file"
  said=$(bazel_in_module build --keep_going "$@" "$target" 2>&1)
  built=$?
  mv "$copy/BUILD.bazel.kept" "$build_file"
  if [ -z "$words" ] && [ "$built" -eq 0 ]; then
    echo "ok   $case built"
  elif [ -n "$words" ] && [ "$built" -ne 0 ] && printf '%s\n' "$said" | grep -qF -- "$words"; then
    echo "ok   $case refused: $words"
  else
    fail "$case:"
    printf '%s\n' "$said" | grep -E 'ERROR|Error|expose' | head -5
  fi
}

unexposed="l: //gates:inverter doesn't expose it to variants in other packages"
variant same_package_variant "$module/gates/BUILD.bazel" \
  //gates:inverter_long_gf180mcuD_parameters "" "$@"
variant other_package_variant "$module/explore/BUILD.bazel" \
  //explore:inverter_long_gf180mcuD_parameters "$unexposed" "$@"

# A module of its own beside the project, `elsewhere`, which the project
# depends on from here on, whose package `gates` has the inverter's package
# path but is no package of the inverter's repository.
elsewhere=$copy/elsewhere
mkdir -p "$elsewhere/gates"
printf 'module(name = "elsewhere")\n\nbazel_dep(name = "ledare")\n' \
  > "$elsewhere/MODULE.bazel"
: > "$elsewhere/BUILD.bazel"
: > "$elsewhere/gates/BUILD.bazel"
# By its path beside the project's, which needs no quoting in Starlark.
printf '\nbazel_dep(name = "elsewhere")\nlocal_path_override(\n    module_name = "elsewhere",\n    path = "../elsewhere",\n)\n' \
  >> "$module/MODULE.bazel"
variant other_repository_variant "$elsewhere/gates/BUILD.bazel" \
  @elsewhere//gates:inverter_long_gf180mcuD_parameters "$unexposed" "$@"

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
