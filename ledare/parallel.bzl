# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests whose Ledare worker budget is also reserved with Bazel."""

load("@rules_python//python:py_test.bzl", "py_test")
load("//ledare:language_versions.bzl", "PYTHON_VERSION")
load("//ledare:single_cpu.bzl", "SINGLE_CPU_ENV")
load(":internal.bzl", "INTERNAL")

visibility(INTERNAL)

def parallel_py_test(name, workers = 1, env = {}, tags = [], **kwargs):
    """Declare a test's worker limit and CPU reservation together.

    The test must use `map_conditions` for its parallel
    work. Nested evaluations share this budget. Each Bazel shard reserves
    `workers` CPUs; use more single-worker shards for independent cases.

    Args:
      name: Test target name.
      workers: Positive worker count, also the CPU reservation per shard.
      env: Other test environment variables. LEDARE_WORKERS is owned here.
      tags: Other test tags. CPU resource tags are owned here.
      **kwargs: Other py_test attributes, including shard_count.
    """
    if type(workers) != "int" or workers < 1:
        fail("workers must be a positive integer")
    env = env or {}
    env_inherit = kwargs.get("env_inherit") or []
    if "LEDARE_WORKERS" in env or "LEDARE_WORKERS" in env_inherit:
        fail("parallel_py_test owns LEDARE_WORKERS; set workers instead")
    for key in SINGLE_CPU_ENV:
        if key in env or key in env_inherit:
            fail("parallel_py_test owns %s" % key)
    if any([tag.startswith("cpu:") or tag.startswith("resources:cpu:") for tag in tags]):
        fail("parallel_py_test owns the CPU tag; set workers instead")
    if any([key in ("cpu", "resources:cpu") for key in kwargs.get("exec_properties", {})]):
        fail("parallel_py_test owns the CPU reservation; set workers instead")
    py_test(
        python_version = PYTHON_VERSION,
        name = name,
        env = SINGLE_CPU_ENV | env | {"LEDARE_WORKERS": str(workers)},
        tags = tags + ["cpu:" + str(workers)],
        **kwargs
    )
