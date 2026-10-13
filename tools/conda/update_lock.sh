#!/bin/sh
# Wrapper that resolves runfiles paths before switching to the workspace
# directory, where the user-supplied paths are relative to.
set -eu
micromamba="$(realpath "$1")"
script="$(realpath "$2")"
shift 2
cd "${BUILD_WORKSPACE_DIRECTORY:?must be run with bazel run}"
exec python3 "$script" "$micromamba" "$@"
