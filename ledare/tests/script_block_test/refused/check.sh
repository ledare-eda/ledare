#!/bin/sh
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

# Sweeps that misstate their blocks' schedules, refused at analysis, each
# naming the sweep and the argument to state: `refused.bazel` made this
# package's BUILD.bazel for the run alone, as its targets would fail
# `bazel build //...`, and removed after. Run by hand from anywhere in the
# checkout; its arguments go to Bazel, as `--local_resources=cpu=12`.
set -u
here=$(git rev-parse --show-toplevel)/ledare/tests/script_block_test/refused
cp "$here/refused.bazel" "$here/BUILD.bazel"
trap 'rm -f "$here/BUILD.bazel"' EXIT
trap 'exit 130' INT TERM
said=$(cd "$here" && bazel build --nobuild --keep_going "$@" //ledare/tests/script_block_test/refused:all 2>&1)
status=0

# expect <words that a failure must hold>
expect() {
  if printf '%s\n' "$said" | grep -qF -- "$1"; then
    echo "ok   refused: $1"
  else
    echo "FAIL not refused: $1"
    status=1
  fi
}

expect "//ledare/tests/script_block_test/refused:deep_none_a states no schedule, so its pools have Ledare's default, 1 stage, but its block, //ledare/tests/script_block_test:staged_placing, has 5 stages: state \`simulation_stages = 5\`, on the sweep @@//ledare/tests/script_block_test/refused:deep_none"
expect "//ledare/tests/script_block_test/refused:deep_child_none_b_child_scripted- states no schedule, so its pools have Ledare's default, 1 stage, but its block, //ledare/tests/script_block_test:staged_scripted, has 3 stages: state \`child_simulation_stages = {\"scripted\": \"3\"}\`, on the sweep @@//ledare/tests/script_block_test/refused:deep_child_none"
exit $status
