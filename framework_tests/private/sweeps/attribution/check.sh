#!/bin/sh
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

# Builds the sweeps of fixture/fixture.bazel together, with --keep_going, as
# their reports fail by design; runs each one's reader on the build's event
# file; and holds their tables, records and build events to how each failure
# is attributed (check.py). No test can run a nested Bazel build, so it is
# run by hand or by the merge train, from anywhere in the checkout:
#
#   BAZEL_STARTUP_OPTIONS=--host_jvm_args=-Xmx4g \
#     framework_tests/private/sweeps/attribution/check.sh --local_resources=cpu=8
#
# Its arguments go to each Bazel command, and $BAZEL_STARTUP_OPTIONS to each
# as startup options. The fixture is made its package's BUILD.bazel in a
# temporary copy of the checkout's sources, built in an output base of its
# own, which the script expunges, shuts down and deletes, so that no wildcard
# of the checkout builds its variants and two runs never meet; the disk cache
# keeps what the checkout's builds share with it.
set -u
workspace=$(git rev-parse --show-toplevel) || exit 1
here=framework_tests/private/sweeps/attribution
package=//$here/fixture
# Without a temporary directory of its own, every path below would be one of
# the root's.
copy=$(mktemp -d) || exit 1
[ -n "$copy" ] && [ -d "$copy" ] || exit 1
out="$copy/out"

# Bazel in the temporary workspace, with the caller's startup options and then
# the temporary output base last so that no `--output_base` in
# $BAZEL_STARTUP_OPTIONS can stand in for it: cleanup expunges and shuts down
# this output base, and no other.
bazel_() {
  # shellcheck disable=SC2086
  bazel ${BAZEL_STARTUP_OPTIONS:-} "--output_base=$copy/output" "$@"
}

cleanup() {
  if [ -d "$copy/workspace" ]; then
    (cd "$copy/workspace" && bazel_ clean --expunge) > /dev/null 2>&1
    (cd "$copy/workspace" && bazel_ shutdown) > /dev/null 2>&1 ||
      echo "check.sh: the Bazel server of $copy/output didn't shut down" >&2
  fi
  chmod -R u+w "$copy" 2> /dev/null
  rm -rf "$copy"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

# The checkout's sources, tracked and not ignored, as they are now.
mkdir "$copy/workspace" "$out"
git -C "$workspace" ls-files -z --cached --others --exclude-standard |
  (cd "$workspace" && tar --null --ignore-failed-read -T - -cf -) |
  (cd "$copy/workspace" && tar -xf -)
cd "$copy/workspace" || exit 1
cp "$here/fixture/fixture.bazel" "$here/fixture/BUILD.bazel"

sweeps="attr single single_other run_fails misconfigured pdk_fails status_sweep"

# Exits 1: the stand-ins, failing runs and broken PDK fail by design.
targets=""
for sweep in $sweeps; do
  targets="$targets $package:$sweep"
done
# shellcheck disable=SC2086
bazel_ build --keep_going --build_event_json_file="$out/events.json" "$@" $targets
for sweep in $sweeps; do
  bazel_ run "$@" "$package:${sweep}_table" -- --events="$out/events.json" \
    --table="$out/$sweep.txt" --record="$out/$sweep.txtpb" || exit 1
done
bazel_ run "$@" "//$here:check" -- --directory="$out" --events="$out/events.json"
