# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The serial environment and action registration for a one-CPU budget."""

load(":internal.bzl", "INTERNAL")

visibility(INTERNAL)

def _resources(_os, _inputs):
    return {"cpu": 1, "memory": 512}

def _resources_1g(_os, _inputs):
    return {"cpu": 1, "memory": 1024}

# The memory that an action reserves, in MB, by what it states. Bazel takes
# a resource set as a function of its own, defined at the top level.
_MEMORY = {512: _resources, 1024: _resources_1g}

# Shared by serial actions, macro-generated Python tests, profiling binaries
# and their analysis tests. Ledare's own .bazelrc test environment and
# threads.py's runtime CAPS are separate entry points that cannot load Starlark;
# keep their caps in sync with this.
SINGLE_CPU_ENV = {
    "LEDARE_WORKERS": "1",
    "MKL_NUM_THREADS": "1",
    "OMP_NUM_THREADS": "1",
    "OPENBLAS_NUM_THREADS": "1",
    "VECLIB_MAXIMUM_THREADS": "1",
}

def single_cpu_action(ctx, runner, args, inputs, outputs, mnemonic, progress_message = "Measuring %{label}", env = {}, tools = [], use_default_shell_env = False, memory = 512):
    """Run a FilesToRunProvider on one CPU, with no deadline of its own.

    Args:
      ctx: The rule context.
      runner: The executable's FilesToRunProvider.
      args: The runner's command-line arguments.
      inputs: Declared input Files in the target configuration.
      outputs: Declared output Files.
      mnemonic: The action's mnemonic.
      progress_message: What Bazel's progress lines say of the action.
      env: Further environment variables, beside those that hold it to one
        CPU, which it can't set.
      tools: The FilesToRunProviders of the tools that the runner runs, as
        DRC's runs Magic and KLayout.
      use_default_shell_env: Whether to give it the default shell
        environment too, as genrules have, with the PATH in which the tools'
        wrappers find bash; `env` is merged over it.
      memory: The memory that it reserves, in MB, 512 or 1024, which
        Bazel's scheduler counts against the machine's. 1024 isn't the most
        that such actions take: the electromigration check's report of the
        buck stage on sky130A peaks at about 2.3 GiB of resident memory
        (2,349 MB in Bazel's execution log, 2026-12-03), its meshing's, as
        much before its periods named their plots' rows as after; raising
        its reservation is a change of its own (decisions/signoff.md, "A
        report action has no deadline of its own, ...").
    """
    for name in env:
        if name in SINGLE_CPU_ENV:
            fail("single_cpu_action owns %s" % name)
    if memory not in _MEMORY:
        fail("single_cpu_action reserves 512 or 1024 MB, not %r" % memory)
    ctx.actions.run(
        executable = runner,
        arguments = args,
        inputs = inputs,
        outputs = outputs,
        tools = tools,
        env = dict(SINGLE_CPU_ENV, **env),
        use_default_shell_env = use_default_shell_env,
        resource_set = _MEMORY[memory],
        mnemonic = mnemonic,
        progress_message = progress_message,
    )
