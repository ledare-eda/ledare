#!/bin/sh
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

# Builds the sweeps of fixture/fixture.bazel together, with --keep_going, as
# their reports fail by design; runs each one's reader on the build's event
# file; and holds their tables and records to how each failure is
# attributed (check.py). No test can run a build, so it is run by hand, from
# the workspace's top; its arguments go to each Bazel command, as
# `--local_resources=cpu=12`. The fixture is its package's BUILD.bazel for
# this run alone, so that no wildcard builds its variants; a valid package
# meanwhile, which another command in the checkout may load.
set -u
here=framework_tests/private/sweeps/attribution
package=//$here/fixture
out=$(mktemp -d)
cp "$here/fixture/fixture.bazel" "$here/fixture/BUILD.bazel"
trap 'rm -f "$here/fixture/BUILD.bazel"; rm -rf "$out"' EXIT
trap 'exit 130' INT TERM

# Exits 1: the stand-ins fail.
bazel build --keep_going --build_event_json_file="$out/events.json" "$@" \
  "$package:attr" "$package:single" "$package:single_other"
for sweep in attr single single_other; do
  bazel run "$@" "$package:${sweep}_table" -- --events="$out/events.json" \
    --table="$out/$sweep.txt" --record="$out/$sweep.txtpb" || exit 1
done
bazel run "$@" "//$here:check" -- --directory="$out"
