<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Calculations, experiments and checks of your own

A spec's expressions cover arithmetic, reductions over conditions and statistics
of samples. Work on a block soon needs more: a loop, a model of the system
around the block, a question about one waveform. This page says where such code
goes, so that it runs in the build and its result can be relied on.

| You want to | Use | Affects the block's spec check |
| -- | -- | -- |
| Hold a figure that takes several simulations, a loop or a model | [A measurement type of the block's own](#a-figure-from-several-simulations) | Yes |
| Use a number that another block measures | [A shared value that the other block's spec holds](#a-number-from-another-block) | Yes |
| Check something that a spec can't hold | [A test on a look's tables](#a-check-outside-the-spec) | No, it is a test beside it |
| Find out why a figure is what it is | [A look](looks.md), read by a script | No |
| Find out what other sizes do | [A sweep](sweeps.md) | No |
| Run only a few of the spec's tests, after a redraw say | [`run_only = True`](simulations.md#bazel-ownership-and-caching) on them, uncommitted | The check fails by design while it is there |
| Find out what a changed netlist or solver setting does | [A session's deck, run by hand](simulations.md#running-a-sessions-deck-by-hand) | No, and it is no evidence |

## A figure from several simulations

Write a measurement type ([measurement_types.md](measurement_types.md)) when you
notice one of these:

- The figure that decides whether the design works is computed by a script that
  reads the spec's report.
- The question needs a loop, a fit or a model.
- You are about to add another instance that differs from its neighbours only in
  how its sources are driven, such as a delay or a level. This one creeps up: a
  bench of six such instances can become one of eighty, a few lines at a time.
- An expectation repeats a long expression, or several expectations repeat it
  with one index changed.

One call of a type can plan several simulations. Each drives the fixture's
sources its own way, and `extract` reads all of them:

```python
def plan(self, parameters, fixture):
    return tuple(
        Simulation(
            analyses=(Op(),),
            drives=driven(parameters.controls, code, level),
            name=f"code {code}",
        )
        for code in range(count)
    )

def extract(self, parameters, fixture, results):
    points = [session[0] for session in results.sessions]
    ...  # the linearity across every code
```

This is the current DAC's
[CodeTransfer](../blocks/current_dac/measurements/code_transfer.py), shortened.

As an example, a charge pump corrects an offset in five steps. Its tests measure
its rate, how the rate falls at small delays and the size of each step. None of
them says whether five steps are enough. A type can run the pump at each delay,
apply the five corrections in a loop and return the offset that is left, which
the spec holds to a limit.

- **Return the figures along the way too**, as fields of the result, so that the
  spec can hold each to its own limit.
- **Return a distance, not a count.** The worst offset left over its allowance
  has a margin to size against. "15 of 16 pass" has none.
- **Simulations are shared.** Calls that plan the same simulation run it once
  ([simulations.md](simulations.md#a-specs-simulations)), and a change to
  `extract` alone simulates nothing again. A type that drives the sources as the
  fixtures did, and saves the same nets, plans the same simulations, so moving
  existing instances into a type needn't cost a new suite.
- **Test `extract` on made-up results**, without a simulator
  ([measurement_types.md](measurement_types.md#testing-a-type)).

A call has one fixture and one condition. `extract` isn't told the condition:
what depends on it is a parameter, which the bench can compute from
`condition()`. It doesn't see other conditions either: reduce over them in the
spec, with `over` and `per` ([bench_format.md](bench_format.md#a-spec)). A
figure of another block reaches a type as a parameter.

## A number from another block

A value that is read off one block's simulation and typed into another block's
requirements goes stale without a sign. State it once and have the block that
measures it hold it:

1. Put the value in a `.bzl` file that both blocks' BUILD files load, and give
   it to each block's requirements with `ledare_values`
   ([writing_a_block.md](writing_a_block.md#requirements)).
2. In the spec of the block that has the property, hold the measured figure to
   the value, as `within(measured, r().dac_gain, relative = q("0.1 %"), ...)`.
3. In the other block's bench or requirements, use the value.

When the first block changes, its own spec check fails, and the value is
reconsidered by whoever changed it. The other block's simulations don't run
again until the value changes.

Share only what the other block doesn't change. If a comparator's loop gain
includes the pump's rate, the pump can't use that gain as a given: share the
comparator's part of it.

This works for one value or a range. It doesn't for a figure that varies
strongly with the corner. Two blocks on one chip are at the same corner, so a
range allows pairs that can't occur, and a bench can't look a value up by
corner. Simulate the parent with the child in it for the verdict.

## A check outside the spec

A `py_test` can read a look's tables and fail on them
([looks.md](looks.md#the-library)). It can combine tests, conditions and blocks,
since it may read several looks. Its result isn't in the spec's report, the
sign-off table or a sweep's table, so prefer a measurement type where one can
give the figure.

- **Leave out `tags = ["manual"]` where the look only reads the spec's pool**
  (`reads = ["spec"]`), so that `bazel test //...` runs the test. The block's
  own spec check simulates the same pool, so the test adds no simulation. Keep
  the tag where the look simulates (`plans = True`).

- **Read the extracted netlist's results too**, with a second look of the same
  file and `postlayout = True` ([looks.md](looks.md#the-target)). A design that
  works as a schematic can fail as drawn.

- **Fail on a call that didn't measure.** `calls.arrow` has a row for every call
  and its status. Don't skip a missing condition, and don't interpolate one:

  ```python
  tables = open_runfile(sys.argv[1])
  failed = [
      call["call"]
      for call in tables.calls.to_pylist()
      if call["status"] != "measured"
  ]
  if failed:
      raise SystemExit(f"not measured: {failed}")
  ```

- **Declare every input.** A table that the test reads is a file in its `data`,
  with a comment that says how it was made. A report's path in `bazel-bin`,
  given on a command line, can be an older build's.

Make a script a target before other work depends on its answer. A rule such as
"run the model before you report a size" holds only while everyone remembers it.

## Trying things while a suite runs

A Bazel server runs one command at a time, so a build waits while a long
`bazel test` runs in the same checkout. There are three ways around it.

**A second server in the same checkout.** Give it an output base of its own,
here named after the checkout, so that two checkouts don't share one:

```sh
bazel --output_base="$HOME/.cache/ledare-tries/$(basename "$PWD")" build \
    --experimental_convenience_symlinks=ignore --jobs=4 //scratch/...
```

- With a disk cache (`--disk_cache`), it takes what the first server has built
  from there.
- `--experimental_convenience_symlinks=ignore` leaves `bazel-bin` to the first
  server. `bazel --output_base=... info bazel-bin` prints where the second's
  outputs are.
- Each server plans for the whole machine, and nothing limits their total. Where
  several agents share a machine, count both servers against each one's share of
  the jobs.
- Edit only files that the running suite doesn't read. To try another instance
  of a measurement, write `altered(bench().<instance>, ...)` in a scratch look
  ([looks.md](looks.md#an-instance-of-the-looks-own)) and leave the bench alone.
- It takes memory, and disk for its output base, which can reach tens of
  gigabytes. When you are done, remove it with
  `bazel --output_base=... clean --expunge`.

**Another worktree**, where you also want to edit what the suite reads. It has a
server and an output base of its own, and shares the disk cache.

**A suite that gives way.** Start the suite with `bazel --preemptible test ...`,
and the next command in the checkout stops it. The suite's finished actions are
kept, and the ones that were running start over. The suite doesn't resume by
itself: run its command again. It takes no further memory or disk. It suits a
suite whose longest action is short, and other commands that are few: a suite
that is stopped every minute never finishes.
