#!/bin/sh
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

# End-to-end cache-reuse check for //ledare/sim/sessions/sharing_test.
# Configures an isolated temporary Bazel disk cache and asserts that stage 0's
# and stage 1's sessions of "x" share not only their mapped key but also their
# nonce (actual reuse), plus the negative cases:
#   1. Without path mapping, keys and nonces differ even with a disk cache.
#   2. With path mapping and no shared cache, `--assert-reuse` fails.
#   3. With path mapping and a fresh shared disk cache, `--assert-reuse` passes.
#
# Run from anywhere in the checkout; extra arguments are passed to Bazel,
# e.g. `ledare/sim/sessions/sharing_test/check.sh --local_resources=cpu=8`.
set -eu

tmp=$(mktemp -d "${TMPDIR:-/tmp}/ledare-sharing-test.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
trap 'exit 130' INT TERM

target="//ledare/sim/sessions/sharing_test:sharing_test"

# 1. Negative case: without path mapping, each round keeps its own key and nonce.
bazel test "$@" \
  --experimental_output_paths=off \
  --remote_cache= \
  --disk_cache="$tmp/unmapped" \
  --nocache_test_results \
  "$target"

# 2. Negative case: with no shared cache, `--assert-reuse` must fail because
#    stage 0 and stage 1 execute separately and get distinct nonces. Require
#    both Bazel's test-failure exit status (3) and the reuse assertion text so
#    analysis/build/CLI errors cannot pass this leg. Running this with no cache
#    also guarantees step 3 executes fresh spawns against its empty disk cache
#    instead of hitting a pre-existing local action cache.
no_cache_log="$tmp/no_cache.log"
status=0
bazel test "$@" \
  --experimental_output_paths=strip \
  --remote_cache= \
  --disk_cache= \
  --nocache_test_results \
  --test_output=errors \
  --test_arg=--assert-reuse \
  "$target" >"$no_cache_log" 2>&1 || status=$?
if [ "$status" -ne 3 ]; then
  cat "$no_cache_log" >&2
  echo "FAIL: expected bazel test exit status 3 without a shared cache, got $status" >&2
  exit 1
fi
if ! grep -qF "sessions of x were not reused" "$no_cache_log"; then
  cat "$no_cache_log" >&2
  echo "FAIL: no-cache run did not emit 'sessions of x were not reused'" >&2
  exit 1
fi
echo "ok   --assert-reuse failed with exit 3 without a shared cache"

# 3. Positive case: with path mapping and a fresh shared disk cache, stage 1
#    reuses stage 0's cached output for "x" and observes the identical nonce.
bazel test "$@" \
  --experimental_output_paths=strip \
  --remote_cache= \
  --disk_cache="$tmp/shared" \
  --nocache_test_results \
  --test_arg=--assert-reuse \
  "$target"
echo "ok   --assert-reuse passed with a fresh shared disk cache"
