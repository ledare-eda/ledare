#!/bin/sh
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

# Acceptance case 8 of proposals/done/pdk_packages.md ("Step 6's gate") for
# //ledare/sim/sessions/stage_edit_test: an edit of a pool's early stage reruns
# its later stage's compile action, and its later stage's solves are cache
# hits, the two stages' invocations sharing no session.
#   1. Both stages built, so that the disk cache holds each stage's actions.
#   2. Stage 0's drive edited in place to a value of this run's own (restored
#      on exit), and both stages built again without the local action cache,
#      so that every action that the edit leaves as it was is a hit of the
#      disk cache and every other one runs, with an execution log.
#   3. The log read (stage_edit_check.py): stage 1's compile ran afresh, each
#      of its sessions was a cache hit, stage 0's compile and session ran
#      again, and no session is both stages'.
#
# It needs a disk cache: the one that Bazel is configured with, or
# `--disk_cache=<dir>` among the extra arguments, which are passed to Bazel,
# e.g. `ledare/sim/sessions/stage_edit_test/check.sh --local_resources=cpu=8`.
# Run from anywhere in the checkout.
set -eu

tmp=$(mktemp -d "${TMPDIR:-/tmp}/ledare-stage-edit-test.XXXXXX")
package=ledare/sim/sessions/stage_edit_test
early="$(git rev-parse --show-toplevel)/$package/simulations_0.txtpb"
cp "$early" "$tmp/simulations_0.txtpb"
trap 'cp "$tmp/simulations_0.txtpb" "$early"; rm -rf "$tmp"' EXIT
trap 'exit 130' INT TERM

targets="//$package:pool_results_0 //$package:pool_results_1"

# 1. Both stages, in the cache.
bazel build "$@" $targets
echo "ok   both stages built"

# 2. Stage 0's drive edited to a value that no earlier run gave it, both
#    stages built again with the disk cache alone.
volts="1.$(date +%s%N | tail -c 10)"
sed -i "s/value { dc: 1.0 }/value { dc: $volts }/" "$early"
if cmp -s "$early" "$tmp/simulations_0.txtpb"; then
  echo "FAIL: the edit of stage 0's drive changed nothing" >&2
  exit 1
fi
bazel build "$@" \
  --nouse_action_cache \
  --noexecution_log_sort \
  --execution_log_json_file="$tmp/edited.json" \
  $targets

# 3. What ran and what the cache gave, each solve's stage by the request
#    that it read, of its round's directories of requests.
execroot=$(bazel info "$@" execution_root)
requests=""
for stage in 0 1; do
  for found in $(bazel cquery "$@" --output=files "//$package:pool_plan_$stage" 2>/dev/null |
    grep "_requests_$stage\$"); do
    requests="$requests --requests=$stage=$execroot/$found"
  done
done
# shellcheck disable=SC2086 # Each a path of the execution root, of no space.
bazel run "$@" "//$package:stage_edit_check" -- \
  "$tmp/edited.json" "//$package:pool_plan_" $requests
