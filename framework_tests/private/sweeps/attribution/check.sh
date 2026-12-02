#!/bin/sh
# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

# Builds this package's sweeps together, with --keep_going, as their reports
# fail by design; runs each one's reader on the build's event file; and holds
# their tables and records to how each failure is attributed (check.py). No
# test can run a build, so it is run by hand, from the workspace's top; its
# arguments go to each Bazel command, as `--local_resources=cpu=12`.
set -u
package=//framework_tests/private/sweeps/attribution
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT

# Exits 1: the stand-ins fail.
bazel build --keep_going --build_event_json_file="$out/events.json" "$@" \
  "$package:attr" "$package:single" "$package:single_other"
for sweep in attr single single_other; do
  bazel run "$@" "$package:${sweep}_table" -- --events="$out/events.json" \
    --table="$out/$sweep.txt" --record="$out/$sweep.txtpb" || exit 1
done
bazel run "$@" "$package:check" -- --directory="$out"
