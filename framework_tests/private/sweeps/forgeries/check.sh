#!/bin/sh
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

# Each way to claim a sweep's label that fails when a BUILD file loads,
# refused as it should be: each case's `forged.bazel`, which no package of
# the checkout holds, so that `//...` loads, is made its package's
# BUILD.bazel in a temporary copy of the checkout's sources, built in an
# output base of its own, which the script deletes, so that it runs beside
# any other Bazel command of the checkout. No test can load a BUILD file that
# fails to load, so it is run by hand, from anywhere in the checkout; its
# arguments go to each Bazel command, as `--local_resources=cpu=12`. Its
# first command fetches the external repositories that loading Ledare's
# .bzl files needs, from the repository cache.
set -u
workspace=$(git rev-parse --show-toplevel)
here=framework_tests/private/sweeps/forgeries
copy=$(mktemp -d)
status=0
cleanup() {
  if [ -d "$copy/workspace" ]; then
    (cd "$copy/workspace" && bazel --output_base="$copy/output" shutdown) > /dev/null 2>&1
  fi
  chmod -R u+w "$copy" 2> /dev/null
  rm -rf "$copy"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

# The checkout's sources, tracked and not ignored, as they are now.
mkdir "$copy/workspace"
git -C "$workspace" ls-files -z --cached --others --exclude-standard |
  (cd "$workspace" && tar --null --ignore-failed-read -T - -cf -) |
  (cd "$copy/workspace" && tar -xf -)
cd "$copy/workspace" || exit 1

# expect <case> <words that its failure must hold> [<Bazel's options>...]
expect() {
  forged=$1
  words=$2
  shift 2
  cp "$here/$forged/forged.bazel" "$here/$forged/BUILD.bazel"
  said=$(bazel --output_base="$copy/output" build --nobuild "$@" "//$here/$forged:all" 2>&1)
  built=$?
  rm -f "$here/$forged/BUILD.bazel"
  if [ "$built" -ne 0 ] && printf '%s\n' "$said" | grep -qF -- "$words"; then
    echo "ok   $forged refused: $words"
  else
    echo "FAIL $forged:"
    printf '%s\n' "$said" | grep -E 'ERROR|Error' | head -5
    status=1
  fi
}

expect argument "no such attribute 'sweep' in 'ledare_variant'" "$@"
expect private "symbol '_sweep_variant' is private and cannot be imported" "$@"
expect provider "Starlark file //ledare:block_info.bzl is not visible for loading" "$@"
expect rules_for_tests "no such attribute 'sweep' in '_block' rule" "$@"
expect parameters "no such attribute 'sweep' in '_block_parameters' rule" "$@"
expect values "no such attribute 'sweep' in 'ledare_values'" "$@"
expect values_rule "Starlark file //ledare:values_rule.bzl is not visible for loading" "$@"
expect placements "\`placements\` declares a sweep's own variants' rules directly" "$@"
expect duplicate "macro 'widths' conflicts with an existing target" "$@"
exit $status
