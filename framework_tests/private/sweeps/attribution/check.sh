#!/bin/sh
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

# Builds the sweeps of fixture/fixture.bazel together, with --keep_going, as
# their reports fail by design; runs each one's reader on the build's event
# file; and holds their tables and records to how each failure is
# attributed (check.py). No test can run a build, so it is run by hand, from
# anywhere in the checkout; its arguments go to each Bazel command, as
# `--local_resources=cpu=12`. The fixture is made its package's BUILD.bazel
# in a temporary copy of the checkout's sources, built in an output base of
# its own, which the script deletes, so that no wildcard of the checkout
# builds its variants and two runs never meet; the disk cache keeps what
# the checkout's builds share with it.
set -u
workspace=$(git rev-parse --show-toplevel)
here=framework_tests/private/sweeps/attribution
package=//$here/fixture
copy=$(mktemp -d)
out="$copy/out"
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
mkdir "$copy/workspace" "$out"
git -C "$workspace" ls-files -z --cached --others --exclude-standard |
  (cd "$workspace" && tar --null --ignore-failed-read -T - -cf -) |
  (cd "$copy/workspace" && tar -xf -)
cd "$copy/workspace" || exit 1
cp "$here/fixture/fixture.bazel" "$here/fixture/BUILD.bazel"

bazel_() {
  bazel --output_base="$copy/output" "$@"
}

# Exits 1: the stand-ins fail.
bazel_ build --keep_going --build_event_json_file="$out/events.json" "$@" \
  "$package:attr" "$package:single" "$package:single_other"
for sweep in attr single single_other; do
  bazel_ run "$@" "$package:${sweep}_table" -- --events="$out/events.json" \
    --table="$out/$sweep.txt" --record="$out/$sweep.txtpb" || exit 1
done
bazel_ run "$@" "//$here:check" -- --directory="$out"
