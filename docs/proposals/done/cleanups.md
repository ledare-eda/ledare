<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: cleanups that building blocks left

Status: done. The 27 steps written on 2026-11-23 from the entries of
[framework_feedback.md](../framework_feedback.md) that asked for no new feature
were built by 2026-11-24, but for two: A6, moving the aggregate suites to a
package of their own, needed a second list of the blocks, so the suites were
tagged `manual` in `//blocks` instead (!1125); and D5, a floor under every
device's current, could tip a net's balance near its tolerance, and every fix
needed more than a cleanup (!1142, closed). Git keeps the steps.

## What belongs here

A step here leaves Ledare's code smaller, in one place rather than two, or
harder to misuse, and adds nothing that an author or a maintainer must learn: no
syntax, no parameter, no tool, no report and no check. A cleanup that turns out
to need any of them isn't this proposal's: stop, remove the step, and say why in
the merge request.

None of these is urgent, and none fixes a wrong result. They are worth doing
because each is small and has a clear end.

## Taking a step

- **Confirm it first.** An entry may have been written long before the code it
  names moved. Check it against the code by the names that it cites. If a step
  no longer applies, remove it.
- **Show that nothing moved**, or say what did. A step that touches a layout or
  a check renders the tables before and after
  ([Rendering the tables](../../writing_a_block.md#rendering-the-tables)) and
  says in its merge request that the goldens and the tables are the same, or
  which lines differ and why.
- **Say what reran.** What each group below reruns is expected from where its
  files are used, not measured. The merge request gives the count of solver
  actions (`LedareSimulate`) that ran, which should be none except where a step
  says that a layout may move. A change to a cell's GDS bytes reruns its
  post-layout simulations even where the metal is the same, as its extracted
  netlist names the GDS's hash.
- **Record no decision** unless the step makes a choice that later changes must
  respect (CLAUDE.md, "Recording decisions").

The groups are by what a step reruns, as that is what a step costs:

| Group | Steps | How to run it |
| -- | -- | -- |
| [A](#a-steps-that-stand-alone) | Each reruns tests, or one check's reports | Any order, in parallel, a merge request each |
| [B](#b-one-rerun-of-every-blocks-python-actions) | Each reruns every block's layout or planning actions, with the same bytes out | One merge request, a commit a step, so that main pays the rerun once |
| [C](#c-one-rerun-of-every-layouts-checks) | The cells' files change and their GDS doesn't | One merge request, as B |
| [D](#d-one-at-a-time) | A layout, its GDS's bytes or a figure may move | One at a time, a merge request each |

## A. Steps that stand alone

None open.

## B. One rerun of every block's Python actions

None open. A step here edits a file that the layout generators or the pools'
planners load, so each alone would rerun every block's layout or planning
actions, with the same bytes out.

## C. One rerun of every layout's checks

None open. A step here changes what a cell's file holds and not its GDS, so DRC,
LVS, extraction and the sign-off checks of every layout rerun, and the extracted
netlists, and with them the simulations, don't.

## D. One at a time

None open. Each step here can move a layout, a message or a figure. Each is a
merge request of its own, which says what moved.
