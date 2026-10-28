"""Register a serial Python action with a CPU budget."""

def _resources(_os, _inputs):
    return {"cpu": 1, "memory": 512}

_ENV = {
    "LEDARE_WORKERS": "1",
    "MKL_NUM_THREADS": "1",
    "OMP_NUM_THREADS": "1",
    "OPENBLAS_NUM_THREADS": "1",
}

def single_cpu_action(ctx, runner, args, inputs, outputs, mnemonic, progress_message = "Measuring %{label}", env = {}):
    """Run a FilesToRunProvider on one CPU, with no deadline of its own.

    Args:
      ctx: The rule context.
      runner: The Python executable's FilesToRunProvider.
      args: The runner's command-line arguments.
      inputs: Declared input Files in the target configuration.
      outputs: Declared output Files.
      mnemonic: The action's mnemonic.
      progress_message: What Bazel's progress lines say of the action.
      env: Further environment variables, beside those that hold it to one
        CPU, which it can't set.
    """
    for name in env:
        if name in _ENV:
            fail("single_cpu_action owns %s" % name)
    ctx.actions.run(
        executable = runner,
        arguments = args,
        inputs = inputs,
        outputs = outputs,
        env = dict(_ENV, **env),
        resource_set = _resources,
        mnemonic = mnemonic,
        progress_message = progress_message,
    )
