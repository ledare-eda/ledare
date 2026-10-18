"""Register a serial Python action with a CPU budget and finite deadline."""

def _resources(_os, _inputs):
    return {"cpu": 1, "memory": 512}

def single_cpu_action(ctx, runner, args, inputs, outputs, timeout, mnemonic):
    """Run a FilesToRunProvider; the rule must declare a private _timeout tool.

    Args:
      ctx: The rule context, with a private _timeout executable attribute.
      runner: The Python executable's FilesToRunProvider.
      args: The runner's command-line arguments.
      inputs: Declared input Files in the target configuration.
      outputs: Declared output Files.
      timeout: Positive deadline in seconds, including runner startup.
      mnemonic: The action's mnemonic.
    """
    command = ctx.actions.args()
    command.add("--seconds=" + str(timeout))
    command.add("--")
    command.add(runner.executable)
    command.add_all(args)
    ctx.actions.run(
        executable = ctx.attr._timeout[DefaultInfo].files_to_run,
        tools = [runner],
        arguments = [command],
        inputs = inputs,
        outputs = outputs,
        env = {
            "LEDARE_WORKERS": "1",
            "MKL_NUM_THREADS": "1",
            "OMP_NUM_THREADS": "1",
            "OPENBLAS_NUM_THREADS": "1",
        },
        resource_set = _resources,
        mnemonic = mnemonic,
        progress_message = "Measuring %{label}",
    )
