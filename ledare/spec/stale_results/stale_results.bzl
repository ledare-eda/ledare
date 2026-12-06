# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A workaround: removes stale results from the pools' results' directories.

The bug is Bazel's. The solver target fills each stage's `results` and
`mismatch_results` in its own directories, in the configuration that names
the stage's round, with `ctx.actions.map_directory`
(ledare/spec/simulation.bzl, `sessions_solve`), one solver action a request,
each of which owns its session's directory, of its result and its plots,
named by its request's digest; readers read each stage's results from the
solver target's own directories through `<pool>_results_<n>`.
Bazel deletes only an action's
own outputs before it runs it, so when the requests change, the results of
the old ones stay on disk until `bazel clean`. Sandboxed readers never see
them, as Bazel's record of the directory is right; `du`, the disk and any
reader outside a sandbox do. One downstream output base reached 186 GB in a
day. It reproduces without Ledare on Bazel 9.3.3, 10.0.0rc4 and Bazel's main
branch of 2026-12-02, and with the built-in rules (a `cc_library` over a
directory of sources keeps stale `.o` files). Reported as
https://github.com/bazelbuild/bazel/issues/33084.

The workaround: an action per results' directory, `LedareRemoveStaleResults`,
runs `remove_stale` (lib.rs), which removes each entry of the directory that
is no current request's session's directory, but a kernel's own (below).
It reads the solver target's links to each set's requests
(`solve/<set>_requests`, as `solve/ordinary_requests`), the same artifacts
that the solver's template reads, rather than the pool's own
`<set>_requests_<n>` directories directly, so that
the two read one declared artifact (a transient remote cache error with Build
without the Bytes was put down to their two names, unconfirmed:
docs/internal/decisions/netlists_and_simulation.md says more), and not the
results, so it waits for no solver action and runs where
one fails, and it adds no input to any solver action, so no solver action's
key changes and no simulation of an unchanged request runs again. It is an
action of the pool's stage's results, `<pool>_results_<n>`, which exposes the
solver target's directories to the pool's later rounds and readers. Its stamp
is an input of every action of the pool that reads the stage's results or
plans after them (each later planning round and the runner's advances), which
don't read it, so that none of them, run outside a sandbox, finds a result
that the action is removing; every reader outside the pool reads the last
round's plan.

What it doesn't do:

- It runs where Bazel's action cache doesn't hold its stamp: where the
  stage's requests change, or its stamp is gone. So stale results that a
  build which never reached it left (one interrupted, or failed before it
  ran, without `--keep_going`) stay until the stage's requests next change.
- A reader outside a sandbox that took a result from an earlier stage's
  directory, where a stale copy of it stood, reads the current one after
  the removal, which a different kernel may have written other bytes of,
  and the runner's advance, so reading, can plan other requests, which a
  later stage then simulates; sandboxed readers read only the current ones,
  before and after.
- It leaves the directories of stages that a pool no longer has: the
  solver target's in the configuration of a round that no pool has.
- It never removes the directory that a kernel writes a session in beside
  the session's before it renames it in (ledare/toolbox/ngspice/solver,
  `Session`), an entry named `.<pid>-<n>.writing` (lib.rs, `is_staging`,
  which `kernel_staging_test` holds to the kernel's binary), and says that
  it left it. In this repository a solver action's paths are mapped
  (`--experimental_output_paths` in .bazelrc), which Bazel runs only in a
  sandbox or remotely, so that directory is written in the sandbox and
  never reaches these directories. Where path mapping is off and a local
  strategy runs solver actions, as the project template allows, a running
  kernel writes it in the very directory that this reads, and the two may
  run at once, which is why this spares it; and one that a kernel which was
  killed left stays in the results' directory until the output tree is
  cleaned (`bazel clean`). No reader takes it for a session: the readers
  open a session's directory by its request's digest, which such a name
  never is, and list no results' directory (each through ledare/spec/runner's
  `Results` and `SessionFiles`), and the pool gate reads the stage's results from Bazel's
  record of their declared outputs, which holds no such entry, and refuses
  any entry there that is no session of a current request.
- It runs on this machine, outside the sandbox, in an execution group of
  this machine's platform, so a build whose strategies allow neither
  (`--spawn_strategy=sandboxed`, or remote alone) fails to run it;
  `--strategy=LedareRemoveStaleResults=local` lets it run.
- An execution group names its platform by constraints, of the host's
  operating system and CPU, so where a registered execution platform has
  those too and comes before the host, as remote workers of this machine's
  kind, the program is built for that platform, even where the workers'
  platform has constraints of its own besides. Such a configuration needs a
  toolchain for that platform whose programs run on this machine too; one
  whose programs don't (as one that links Rust's runtime dynamically)
  breaks the action. Registering the host's platform before the workers'
  gives the action the host, and can change the platform that Bazel
  selects for other execution groups, the pool's and the build's, and with
  it their toolchains and the execution properties that they inherit,
  though they may still run remotely where their strategies allow it.
- It removes nothing from a directory that resolves outside `bazel-out`,
  through a symlink of its own or of a directory between them; nothing in
  a build replaces a directory there while it runs, which it doesn't guard
  against.
- What it can't remove it leaves, and says so; it fails the build only
  where it can't write its stamp.

To remove it once Bazel deletes a `map_directory` output directory's
entries that no expanded action declares (the issue above), and the pinned
Bazel (.bazelversion) has the fix: delete this package, the lines of
ledare/spec/simulation.bzl that name `stale_results`, `STALE_RESULTS`, a
round's `stale` (and `+ round.stale` in the runner's advance) or
`_SolvedInfo`'s request links, and the decision entry that names this package
(docs/internal/decisions/netlists_and_simulation.md).
"""

load("@platforms//host:constraints.bzl", "HOST_CONSTRAINTS")

# Only the pools' rules use it, so that nothing else comes to depend on it.
visibility(["//ledare/spec"])

# The execution group of a pool's stage's results' rule that the action
# runs in, as `exec_groups = STALE_RESULTS_EXEC_GROUPS`: this machine's,
# where it runs, so that the program is built for it where the pool's other
# actions run elsewhere, as on remote workers of another platform.
STALE_RESULTS_EXEC_GROUPS = {
    "stale_results": exec_group(exec_compatible_with = HOST_CONSTRAINTS),
}

# The attribute of a pool's stage's results' rule that names the program,
# built for the execution group's platform, as
# `"_stale_results": STALE_RESULTS_ATTR`.
STALE_RESULTS_ATTR = attr.label(
    default = "//ledare/spec/stale_results:remove_stale",
    executable = True,
    cfg = config.exec("stale_results"),
)

def stale_results_removed(ctx, requests, results, stamps):
    """Removes from each results' directory what is no current session's.

    Each action runs outside the sandbox, as it writes a directory that it
    doesn't own, on this machine, and is never cached remotely or on disk,
    so that no cache's stamp stands in for it.

    Args:
      ctx: The rule's context, with `_stale_results`
        (`STALE_RESULTS_ATTR`): of a pool's stage's results.
      requests: The solver target's links to a stage's requests' directories,
        each the one whose names the results of the same place in `results`
        take, so that the removal and the solver's template read one artifact.
      results: The stage's results' directories, the solver target's.
      stamps: The stamps' paths, in the rule's package, each of the results
        of the same place in `results`.

    Returns:
      The actions' stamps, for the inputs of the actions of the pool that
      read the results or plan after them, which don't read them, so that
      where those run in a sandbox their outputs, and their readers' keys,
      stay as they were.
    """
    if len(requests) != len(results) or len(stamps) != len(results):
        fail("%s: %d directories of requests and %d stamps for %d of results" % (ctx.label, len(requests), len(stamps), len(results)))
    declared = []
    for named, result, path in zip(requests, results, stamps):
        stamp = ctx.actions.declare_file(path)
        names = ctx.actions.args()
        names.add_all([named])
        names.set_param_file_format("multiline")
        names.use_param_file("%s", use_always = True)
        ctx.actions.run(
            executable = ctx.attr._stale_results[DefaultInfo].files_to_run,
            arguments = [ctx.actions.args().add(result.path).add(stamp.path), names],
            inputs = [named],
            outputs = [stamp],
            execution_requirements = {"no-cache": "1", "no-remote": "1", "no-sandbox": "1"},
            exec_group = "stale_results",
            mnemonic = "LedareRemoveStaleResults",
            progress_message = "Removing stale results of %{label}: " + result.basename,
        )
        declared.append(stamp)
    return declared
