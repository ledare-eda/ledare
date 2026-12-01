# Ledare project template

Use these files to get started with
[Ledare](https://github.com/ledare-eda/ledare).

## Quick-start guide

### Install an agentic coding tool

This step is not required by Ledare itself, but is used in the walkthrough
below. [T3 Code](https://t3.codes) can display HTML documents inline in its chat
view, which pairs nicely with Ledare's interactive HTML viewers for schematics,
layouts, simulation results, and sign-off reports. Command-line agents such as
Claude Code (`claude`) also work well.

### Install Bazelisk

Install [Bazelisk](https://github.com/bazelbuild/bazelisk), which automatically
downloads and runs the Bazel version pinned in `.bazelversion`. Bazel downloads
the pinned LLVM compiler and builds the EDA toolchain and PDKs automatically
(Linux x86-64 and Apple Silicon macOS), so no host-installed compiler or EDA
tools are required. On macOS, install Apple
[Command Line Tools](https://developer.apple.com/xcode/resources/)
(`xcode-select --install`) for the system SDK. You also need `git` on your
`PATH`.

- **macOS:** `brew install bazelisk`
- **Linux:** Download the Linux binary (for example `bazelisk-linux-amd64`) from
  the [Bazelisk releases](https://github.com/bazelbuild/bazelisk/releases) page,
  make it executable, and place it on your `PATH` as `bazel`.

### Configure Bazel caching (optional)

When using Git worktrees, Bazel treats each worktree as an independent
workspace. To share build outputs across worktrees and limit idle server
lifetime, add the following to `~/.bazelrc` (adjust the settings to suit your
machine):

```
build --disk_cache=~/.cache/bazel-disk
build --experimental_disk_cache_gc_max_size=50G
build --experimental_disk_cache_gc_max_age=7d
startup --max_idle_secs=1800
```

Bazel does not automatically clean up per-worktree caches or shut down
per-worktree servers. When a worktree is no longer used, run
`bazel clean --expunge` inside it before deleting the directory (which removes
its cache and stops its Bazel server).

### Set up the project directory

Create a new directory, download the project template (this directory), and
initialize a Git repository:

```sh
mkdir my-ledare-project && cd my-ledare-project
curl -fsSL https://github.com/ledare-eda/ledare/archive/refs/heads/main.tar.gz | \
    tar -xzf - --strip-components=2 ledare-main/project_template
git init
```

Pin `MODULE.bazel` to the commit that Ledare's `main` branch currently points to
instead of continuously tracking the moving branch:

```sh
LEDARE_COMMIT="$(git ls-remote https://github.com/ledare-eda/ledare.git refs/heads/main | awk '{print $1}')" && \
    [ -n "$LEDARE_COMMIT" ] && \
    sed "s/^    branch = \"main\",/    commit = \"$LEDARE_COMMIT\",/" MODULE.bazel > MODULE.bazel.tmp && \
    mv MODULE.bazel.tmp MODULE.bazel
```

You can also update `module(name = "my_project")` in `MODULE.bazel` to your own
project name.

### Build an example block

Ask your coding agent to build an analog block for you. For example, using
Claude Code with Claude Opus (or paste the same prompt into a T3 Code thread in
your project directory):

```sh
claude --model opus "$(cat <<'EOC'
Please build a Ledare block for a source-degenerated, diode-loaded
common-source amplifier for the GF180MCU PDK, including a schematic, spec, test
bench, and layout. Target 10 dB of small-signal voltage gain, good linearity,
and other reasonable specs for the block. Assume a DC-biased input signal.

Save the files under degenerated_amp/. Once the block is complete and passes
all spec and sign-off rules, show me the result in an HTML view.
EOC
)"
```

The first Bazel build downloads and builds the EDA toolchain and PDKs, which can
take several minutes; subsequent builds reuse the Bazel cache.

### Keep exploring

The agent will create a set of files, several in Ledare-specific formats (such
as `.schi`, `.stk`, `.bench`, and `.spec`). You can ask the agent about the
purpose, format, and contents of each file, as well as questions about Ledare's
design, layout checks, parameter sweeps, and capabilities.

## Formatting and linting

From your project's Git working tree:

```sh
bazel build --config=lint //...  # Python/Starlark lint, formatting, Markdown links
bazel run //:format.check        # check formatting without editing files
bazel run //:format              # format in place
```

Append `-- path/to/file ...` to either formatting command to select files or
directories. The commands honor Git's ignored files and formatting exclusions in
`.gitattributes`.
