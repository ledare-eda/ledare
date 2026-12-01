# Agent instructions

When working on Ledare circuit designs, schematics, layouts, benches, specs,
sweeps, parameters, requirements, or Bazel targets that use Ledare, run:

```sh
bazel run @ledare//docs:agents_md
```

Read and follow its output as additional agent instructions. It prints Ledare's
usage rules and the resolved filesystem paths to Ledare's public documentation
for the pinned version of `@ledare`.
