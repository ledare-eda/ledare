# Proposal: cleanups that building blocks left

Status: a list of steps, being built. Written on 2026-11-23 from the entries of
[framework_feedback.md](framework_feedback.md) that asked for no new feature.
When a step is done, remove it here; git keeps the list's history.

## What belongs here

A step here leaves Ledare's code smaller, in one place rather than two, or
harder to misuse, and adds nothing that an author or a maintainer must learn: no
syntax, no parameter, no tool, no report and no check. A cleanup that turns out
to need any of them isn't this proposal's: stop, remove the step, and say why in
the merge request.

None of these is urgent, and none fixes a wrong result. They are worth doing
because each is small and has a clear end.

## Taking a step

- **Confirm it first.** The entries were written over two months, before the
  layout code moved to Rust and the benches and specs became data. Each step was
  checked against the code on 2026-11-23, by the names that it cites and no
  further; six other entries had already been done or no longer described the
  code. If a step no longer applies, remove it.
- **Show that nothing moved**, or say what did. A step that touches a layout or
  a check renders the tables before and after
  ([Rendering the tables](../writing_a_block.md#rendering-the-tables)) and says
  in its merge request that the goldens and the tables are the same, or which
  lines differ and why.
- **Say what reran.** What each group below reruns is expected from where its
  files are used, not measured. The merge request gives the count of solver
  actions (`LedareSimulate`) that ran, which should be none except where a step
  says that a layout may move.
- **Record no decision** unless the step makes a choice that later changes must
  respect (CLAUDE.md, "Recording decisions").

The groups are by what a step reruns, as that is what a step costs:

| Group | Steps | How to run it |
| -- | -- | -- |
| [A](#a-steps-that-stand-alone) | Each reruns tests, or one check's reports | Any order, in parallel, a merge request each |
| [C](#c-one-rerun-of-every-layouts-checks) | The cells' bytes change and the metal doesn't | One merge request, a commit a step, so that main pays the rerun once |
| [D](#d-one-at-a-time) | A layout or a figure may move | One at a time, a merge request each |

## A. Steps that stand alone

- **A7. The sweep's workers: `spawn`, and a default from the machine.**
  ledare/sweep/sweep.py forks its workers (`get_context("fork")`), and Python
  3.12 warns that a fork of a process that holds threads may deadlock the child.
  The run's lock on its output reaches the workers by the fork, and sweep_test
  counts their simulations by a patch that they inherit. `--workers` defaults to
  4 whatever the machine (line 1679): two one-variant sweeps ran 4 simulations
  at a time on a 32-way machine until restarted with `--workers=28` (!304).
  *Step:* every worker's state comes with its task, the context is "spawn", with
  its start's cost measured; and the workers default to the CPUs that the
  variants at once leave.

## C. One rerun of every layout's checks

These change what a cell's file holds, so DRC, LVS, extraction and the sign-off
checks of every layout rerun. The metal is the same, so the extracted netlists,
and with them the simulations, shouldn't.

- **C1. The fill between two pads on one run goes where the wire covers it.**
  `pad_joins` in layout/routing/lowering/realization.rs fills the gap between
  two via pads side by side on a run whatever covers it, as where the run's wire
  is as tall as the pads. The fill between any two shapes of one conductor,
  which follows it in `filled`, would fill each such gap that is open. The loop
  stayed so that no golden moved. *Step:* drop it, after confirming that every
  such pair shares its run's join. The goldens' shapes move; the union of each
  net's metal doesn't.

- **C2. A well carries its net.** `Shape.net` is "" for wells, so the
  high-voltage wells' check finds a well's net from the taps in it, by the layer
  names "tap" and "nwell" that both PDKs happen to use (`TAP` and `WELL` in
  signoff/high_voltage_wells/high_voltage_wells.py), as `_ties` in
  layout/connectivity.py does to find shorts through a well. *Step:* `finish`
  gives each well the net that `_ties` already computes, and the check reads it.
  A net on a well's shape must reach neither the GDS's labels nor the
  extraction.

## D. One at a time

Each of these can move a layout, a message or a figure. Each is a merge request
of its own, which says what moved.

- **D2. A strap stack's cuts are drawn from the straps' final shapes.**
  `strap_stack` in layout/devices/mos.rs puts the cuts between two strap layers
  in the pad over the contacts below, before the straps take their extents, and
  `strip_cuts` refills a tap's afterwards, which SKY130's x.18 needed. The rows'
  sources, drains and gate heads draw theirs the first way; nothing finds them
  short today. *Step:* the cuts between two straps are drawn in one place, from
  the final shapes, as many as fit.

- **D3. Stacking keeps a passive row's clearance on its own layer.**
  `passive_gap` in layout/rows/stacking.rs keeps a passive row's clearance from
  the bounding box of the other row's shapes on every layer, where the frames'
  packing and the lowering keep a capacitor's plate's space on the plate's layer
  only. So rows stand 1.2 to 1.4 µm from a capacitor where no rule asks it.
  *Step:* stacking keeps the clearance as the other two do. Every layout with a
  passive row beside another row gets smaller. The old entry's other half, one
  NDMY over capacitor rows nearer than their space, is a feature and not this
  step's.

- **D5. The electromigration check's two thresholds agree.** `FLOOR`, 1 pA
  (signoff/electromigration/entering.py), says when a device draws current, and
  `_ROUNDING`, 1e-9 of a figure (worst.py), when one condition puts more through
  a wire than another. Nothing ties them: a capacitor's DC rounding of 0.1 pA
  moved a figure by 2.7e-9 and changed the condition that a report named (!256).
  Passives' currents under the floor are left out since; a MOSFET's leakage
  under it is still placed. *Step:* every device's current under `FLOOR` counts
  as none, or the rounding is scaled to the net's current.
