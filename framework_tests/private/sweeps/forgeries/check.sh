#!/bin/sh
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

# Each way to claim a sweep's label that fails when a BUILD file loads,
# refused as it should be: each case's `forged.bazel`, which no package
# holds, so that `//...` loads, is made its package's BUILD.bazel for its run
# alone. No test can load a BUILD file that fails to, so it is run by hand,
# from the workspace's top; its arguments go to each Bazel command.
set -u
here=framework_tests/private/sweeps/forgeries
status=0
cases="argument private provider rules_for_tests duplicate"
trap 'for case in $cases; do rm -f "$here/$case/BUILD.bazel"; done' EXIT

# expect <case> <words that its failure must hold>
expect() {
  forged=$1
  words=$2
  shift 2
  cp "$here/$forged/forged.bazel" "$here/$forged/BUILD.bazel"
  said=$(bazel build --nobuild "$@" "//$here/$forged:all" 2>&1)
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
expect duplicate "macro 'widths' conflicts with an existing target" "$@"
exit $status
