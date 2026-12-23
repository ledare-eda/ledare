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
| Find out which wiring makes a figure worse after layout | [A look's wiring ablation](looks.md#which-wiring-changes-a-figure) | No |
| Find out what other sizes do | [A sweep](sweeps.md) | No |
| Run only a few of the spec's tests, or of their conditions, after a redraw say | [`run_only`](simulations.md#bazel-ownership-and-caching) on them, uncommitted | The check fails by design while it is there |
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

First see whether the spec has what you need. An axis, `sweep(...)` or
`points(...)`, runs one instance at each of several levels or delays, and
`derived` values, `each(...)` and the reductions with `over` and `per` combine
its figures ([bench_format.md](bench_format.md#axes-of-the-blocks-own)):

- A figure of two energies measures both in one test, as an expectation reads
  its own test's measures.
- The step between two neighbouring codes is two instances and an axis of the
  pairs of codes, which `points(...)` states
  ([bench_format.md](bench_format.md#points-of-several-values)). A condition
  can't read its neighbour on an axis that is swept singly.

A type is for what these can't say: a line fitted through a whole curve, a
search, a correction that is applied again to what the last one left. The spread
of a difference needs one too where the two readings are separate measures: a
statistic of Monte Carlo samples reads one measure, so its type reads both in
each sample.

One call of a type can plan several simulations. Each drives the fixture's
sources its own way, and `extract` reads all of them, as in this sketch:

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

It is cut from the current DAC's
[CodeTransfer](../blocks/current_dac/measurements/code_transfer.py), which has
the whole.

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
  `extract` alone simulates nothing again. Moving existing instances into a type
  needn't cost a new suite either: a transient or DC sweep that drives the
  sources with the same values, takes the same steps and saves the same nets is
  already in the cache. Operating points and AC analyses run several to a
  session, so planning them in other groups simulates them again
  ([looks.md](looks.md#what-a-look-builds)).
- **Test `extract` on made-up results**, without a simulator
  ([measurement_types.md](measurement_types.md#testing-a-type)).

A call has one fixture and one condition. `extract` isn't told the condition:
what depends on it is a parameter, which the bench can compute from
`condition()`. It doesn't see other conditions either: reduce over them in the
spec, with `over` and `per` ([bench_format.md](bench_format.md#a-spec)). A
figure of another block reaches a type as a parameter.

## A number from another block

A value that is read off one block's simulation and typed into another block's
requirements goes stale without a sign. State what the one guarantees to the
other, once, and have both hold to it:

1. **Agree a range, not a value**, with the load and the conditions that it is
   for. Put its ends in a `.bzl` file that both blocks' BUILD files load, and
   give them to each block's requirements with `ledare_values`
   ([writing_a_block.md](writing_a_block.md#requirements)).
2. **The block that has the property holds it to the range** in its spec, at
   those conditions:
   `between(measured, r().min_dac_gain, r().max_dac_gain, label = "dac_gain")`.
3. **The other block is verified across the range**, with an axis over its
   values. Its two ends are enough only where the figure that is held is worst
   at one of them. What a correction in whole steps leaves isn't: the steps can
   happen to cancel an offset exactly at each end, and leave half a step for a
   value in between. There, run the values where it is worst too, or hold a
   bound that covers them.

A change inside the range then concerns nobody else, and one that leaves it
fails the check of the block that changed. A single value with a tolerance
doesn't do this: the first block passes anywhere in the tolerance, and the
second was only ever verified at the middle.

Share only what the other block doesn't change. If a comparator's loop gain
includes the pump's rate, the pump can't use that gain as a given: share the
comparator's part of it.

**Where the property varies much with the corner**, one range for all of them is
wider than anything that occurs, as two blocks on one chip are at the same
corner. Share a range for each condition instead. An expression can't read the
corner, but an axis can stand for it:

```python
least_gain = {0: r().gain_slow_cold, 1: r().gain_fast_hot}[condition()["case"]]

cases = (
    corners("ss") * temperatures(-40) * sweep("case", q("0 1"))
    + corners("ff") * temperatures(125) * sweep("case", q("1 1"))
)
```

Both blocks' specs use the same cases, the one to hold its measured gain, entry
by entry, and the other to choose its bench's. The table is still written by
hand, as no spec reads another block's results: what keeps it true is that the
first block's check holds it.

The parent with both blocks in it has the last word, and the only one where they
act on each other.

## A check outside the spec

A `py_test` can read a look's tables and fail on them
([looks.md](looks.md#the-library)). It can combine tests, conditions and blocks,
since it may read several looks. Its result isn't in the spec's report, the
sign-off table or a sweep's table, so prefer a measurement type where one can
give the figure.

- **Leave out `tags = ["manual"]` where `bazel test //...` already runs the
  check whose pool the look reads** (`reads = ["spec"]`), as it does a block's
  own spec check. The test then runs with it and adds no simulation. Keep the
  tag where the look simulates (`plans = True`), and where it reads a target
  whose own checks are `manual`, as a sweep's variant's are: the test would pull
  that pool into every `bazel test //...`.

- **Read the extracted netlist's results too**, with a second look of the same
  file and `postlayout = True` ([looks.md](looks.md#the-target)). A design that
  works as a schematic can fail as drawn.

- **Fail on a call that didn't measure, and on one that isn't there.**
  `calls.arrow` has a row and a status for each call that the query exports. It
  can't show a condition that nobody ran, as where `where` leaves it out or the
  spec runs fewer after layout. So state the conditions that you expect. Their
  number alone isn't enough, as two queries can export the same call:

  ```python
  import sys
  from collections import Counter
  from itertools import product

  from ledare.spec.look.tables import open_runfile

  calls = open_runfile(sys.argv[1]).calls.to_pylist()
  failed = [call["call"] for call in calls if call["status"] != "measured"]
  ran = Counter(
      (call["corner"], call["temperature"], call["common_mode"])
      for call in calls
      if call["query"] == "decisions"
  )
  expected = Counter(product(("tt", "ss", "ff", "sf", "fs"), (-40, 125), (0.5, 0.8)))
  if failed or ran != expected:
      raise SystemExit(
          f"not measured: {failed}; missing: {expected - ran}; unexpected: {ran - expected}"
      )
  ```

  Add `measure` to the columns where the test has several, and `seed` or
  `gradient` where it measures a population.

  Where a test joins two looks, match their rows by the condition's columns and
  refuse a row without a partner. `index` counts one test's conditions and means
  nothing in another's. Don't interpolate a condition that is missing.

- **Declare every input.** A table that the test reads is a file in its `data`,
  with a comment that says how it was made. A report's path in `bazel-bin`,
  given on a command line, can be an older build's.

Make a script a target before other work depends on its answer. A rule such as
"run the model before you report a size" holds only while everyone remembers it.

## Trying things while a suite runs

A Bazel server runs one command at a time, so a build waits while a long
`bazel test` runs in the same checkout. There are three ways around it.

**A second server in the same checkout.** Give it an output base of its own,
here one directory named after the checkout's path, and name the targets:

```sh
TRIES="$HOME/.cache/bazel-tries/$(pwd | tr / _)"
bazel --output_base="$TRIES" build --experimental_convenience_symlinks=ignore \
    --jobs=4 //scratch/looks/strongarm:slow
# When you are done:
bazel --output_base="$TRIES" clean --expunge --symlink_prefix=tries-
```

- Name each target. A look's tables are `manual`, so `//scratch/...` builds none
  of them and says that it succeeded.
- Where both servers use one disk cache (`--disk_cache` in a `.bazelrc`), the
  second takes what the first has built from there. Without one it builds
  everything again.
- `--experimental_convenience_symlinks=ignore` leaves `bazel-bin` to the first
  server. `bazel --output_base="$TRIES" info bazel-bin` prints where the
  second's outputs are.
- No checkout's output base may lie inside another's, as the clean-up removes
  the whole directory: a worktree inside a checkout would lose its own if the
  paths were nested as the checkouts are.
- `--symlink_prefix` keeps the clean-up from removing the first server's
  `bazel-bin`, which it otherwise does.
- Each server plans for the whole machine, and nothing limits their total. Where
  several agents share a machine, count both servers against each one's share of
  the jobs.
- Edit only files that the running suite doesn't read. To try another instance
  of a measurement, write `altered(bench().<instance>, ...)` in a scratch look
  ([looks.md](looks.md#an-instance-of-the-looks-own)) and leave the bench alone.
- It takes memory, and disk for its output base, which can reach tens of
  gigabytes.

**Another worktree**, where you also want to edit what the suite reads. It has a
server and an output base of its own, and shares the disk cache.

**A suite that gives way.** Start the suite with `bazel --preemptible test ...`,
and the next command in the checkout stops it. The suite's finished actions are
kept, and the ones that were running start over. The suite doesn't resume by
itself: run its command again. It takes no further memory or disk. It suits a
suite whose longest action is short, and other commands that are few: a suite
that is stopped every minute never finishes.
