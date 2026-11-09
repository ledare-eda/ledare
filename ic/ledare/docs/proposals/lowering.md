# Proposal: the lowering as one pure solve, with open choices

Status: a proposal, not started. It begins once the steps of
[pdk_rules.md](done/pdk_rules.md) are built; until then the lowering keeps
its present form and file. Nothing here is decided until a step records
it in [decisions/authored_routing.md](../decisions/authored_routing.md).

The lowering (`ic/ledare/layout/routing/lowering.py`) binds a routing
graph, the IR that pictures and authored routing expand into, to placed
geometry. This proposal gives it a stated scope: what the IR means, what
the lowering may decide, and how it decides it, so that each later
change to it follows one rule rather than adding a mechanism of its own.
It doesn't seek the one right boundary between the IR and the lowering;
the design space is large and many choices in it are matters of taste.
It seeks a consistent one.

## Why

- **Size.** lowering.py had 835 lines in its first commit (eb214f6c9)
  and has 6,218 at 47a37d13d. `_lower` alone is 1,311 lines, and ten
  functions are over 100. The metric solve beside it (metric.py, 1,440
  lines, its longest function 123) is in better shape.
- **Time.** The folded cascode's README records about 10 s to draw it,
  19 lowerings, before the redundant cuts and the same-metal statements
  were built (2abe8b80d); on main, in measurements during G13's build,
  its layout action took 176 to 212 s on a quiet machine. A scratch
  probe in G13's measurement put the metric solve's stage at 3.3 s at
  most. Unprofiled, the likely cost is the loops that each run the
  whole lowering again:
  - for a picture, `draw`'s attempts (pictures/expansion.py), up to 40
    passes, which add orders that the separation proof lacks, turn
    added orders that take part in a conflict, and place the rows again
    wider and draw from scratch there; it calls `lower` with
    `widen=False`, so `lower`'s own widenings don't run under it;
  - for authored routing in Python, `lower`'s widenings instead, up to
    8 (`_WIDENINGS`), which place the rows again at the room that a
    conflict asks;
  - inside each lowering, under either, `_lower_doubled`'s passes,
    which solve with every via one cut, then two, then the vias turned,
    then the fallback, and `_lower_clustered`'s re-solves, for the gaps
    that cut arrays ask.
- **Path dependence.** Those loops decide by failing and solving again,
  so what they draw can depend on the path they took, not only on what
  they were given. Building G13's relaxed spaces met one case: a branch
  that only free gaps open (`_second_cut_room`) made the double tail on
  gf180mcuD draw differently at its derived gaps pinned than at the same
  gaps derived, which the derived-gaps test
  (`ic/framework_tests/derived_gaps_test.py`) holds equal.
- **Scope.** The decision "Routing is authored on placed terminals, and
  automatic routing is to be rebuilt on top of it" gives the lowering
  sizing and placing by the rules, never a detour, a layer or a
  topology. It now also completes orders, chooses each via's cuts and
  their axis, decides which cuts form arrays, translates the techniques
  (same metal, equal coverage, spacings, widths) inline, and finishes
  shapes for the rules (filling contacts with cuts, notch fills, pads
  for minimum area). Doing many things isn't wrong in itself: what the
  lowering doesn't decide, a block's author must, and choosing well
  across many variants would need a sweep tool. What is missing is a
  rule for how it decides.

## What the IR means

A `Graph` (routing/graph.py) states straight conductors, their layers
and connectivity, relative orders, correspondences and the techniques'
statements, and no coordinate ("The routing IR states no coordinate;
typed objects place what is given"). It denotes the set of layouts that
have all of these. With every open choice at full auto, the lowering
returns the best member of that set under the PDK's rules and the
block's statements, by its objective, or shows that the set is empty and
says what room between the rows would make it non-empty. A choice at
heuristic auto restricts the set (spacing cuts as if they formed an
array excludes some legal layouts), so then the lowering returns the
best member of the restricted set, and its failure shows only that set
empty, not the whole: the restriction is the layout's to lift, by
setting that choice to full auto.

## The line between the IR and the lowering

The IR fixes what is discrete; the lowering chooses what is continuous,
and the discrete choices that the IR marks open:

- **Discrete, the IR's:** topology, layers, connectivity, orders.
- **Continuous, the lowering's:** coordinates, widths, gaps.
- **Open discrete choices:** a discrete choice that the IR leaves open,
  explicitly, which the lowering decides. Under a statement of the same
  metal, the side of a matched device's gate that a shape stands on, and
  where a shape crosses a row of gates that it covers alike, are such
  choices today, decided in the solve, and the pattern for the others.

What the lowering realizes deterministically from solved coordinates,
and which can't break a constraint, stays the lowering's too: fills
inside a gap of one net, end pads in room that the solve reserved, cuts
that fill a pad of fixed size.

## One solve

Every open choice is decided inside one solve, the metric solve's,
which has integer and binary variables already (`CHOICE`, `BINARY`).
Nothing is decided by solving, failing and solving again around it. So
the lowering's result is a function of its inputs, never of its search
history.

## A pure function

The lowering takes data and returns data, without mutable object
parameters:

- **Inputs:** the IR, a snapshot of the placed geometry, the PDK's
  rules, the block's statements and the open choices' settings.
- **Result:** the shapes, the value chosen for each open choice, the
  rows' placement and what `Layout.finish` needs; or, where the set is
  empty, the conflict and the room.

The caller applies the result to the `Layout`. Today `lower(layout,
...)` draws into the `Layout`, places its rows again
(`Layout._widened`), records what it drew for `Layout.state` and
`Layout.finish` (`_drew`), restores the rows when it fails
(`Layout._restoring_rows`), and fills `made` as an output parameter.
A pure lowering needs no undo: a trial's result is discarded. Caches
that depend on the PDK alone (`Tech.spaces`) can stay.

## Open choices

Each kind of open choice is a setting that the layout file can state.
Of these modes, each kind offers those that make sense for it:

| Mode | Meaning |
|---|---|
| full auto | exact: integer variables in the solve |
| heuristic auto | a deterministic linear rule or stand-in, in the same solve |
| bounds | a range of a continuous value, as a gap's `at_least(n)` |
| exact value | the layout states the choice |

Bounds are for continuous values only. A discrete choice is at full
auto, at heuristic auto or stated; a bound on one (two cuts at least)
would leave a discrete decision to the solve that no lockfile entry
records, so where such a restriction is wanted it is a value or a kind
of its own.

Each kind has a default, by what the choice is normally worth in
computation. Row gaps are the pattern already: `auto`, `at_least(n)` or
a number. A small block leaves its choices at their defaults; a slow one
states some; searching again is setting them back to auto.

The kinds, and a default for each, to be decided by its step:

| Kind | Today | Default proposed |
|---|---|---|
| A gap between rows or frames | `lower`'s widening loop | full auto, as variables of the solve |
| A via's cut count and axis | `_lower_doubled`'s passes | to decide: heuristic or full auto |
| Whether cuts form an array | `_lower_clustered`'s re-solves | heuristic: spaced as if clustered |
| The order of two items | `draw`'s attempts | heuristic, from the picture's drawing |
| A matched gate's side, a crossing of matched gates | in the solve | full auto, as today |

The solve's objective (area and wire length) is a proxy for what a
block cares about, not its specs: a choice that barely moves the area
can matter electrically, an order beside a sensitive node or a via on a
matched path. So every kind can be stated exactly in the layout file,
and the defaults rest on judgement, not on the objective alone.

## The rules in one solve

A PDK rule enters the solve in one of three forms:

1. **A linear constraint:** most spaces, enclosures and widths, as
   today.
2. **A disjunction:** "these cuts form an array, or they keep the
   array's space". Exactly, as a choice's binaries; or conservatively,
   as a linear stand-in that holds either way (spacing vias as if
   clustered), at a small cost in area. Which, per rule, is that rule's
   kind's mode.
3. **A realization after the solve:** shapes that follow from the
   solved coordinates and can't break a constraint, as above. This is
   still one solve: nothing feeds back.

## Without a lockfile

The solve runs to completion, an optimum that its bound proves, with
its ties broken deterministically: the graph's order, as today ("The
metric solve breaks its ties in the graph's order"), extended to the
open choices' variables. Complete tie-breaking makes the answer unique
as mathematics; that every machine gets it is the invariant to hold,
not something a solver's settings guarantee alone. The lowering keeps
checking the solve's result in exact integer arithmetic, as today, and
running HiGHS on one thread at a pinned version, without a time limit,
removes the causes of difference that are known (a time limit's stop,
threads' timing); any that remain, such as floating point on another
architecture, are to be caught by the goldens. This replaces the
present budget of 60 CPU seconds a solve ("Budget metric CPU work
separately from scheduling delay") outside a lockfile's search; Bazel's
timeouts still stop a hang. A block whose solve is too slow states some
choices or keeps a lockfile.

## The lockfile

A block variant may keep a lockfile of its open choices' values, on
each PDK, which builds read and an explicit search writes.

- **Opt-in, per block variant.** A variant's lockfile isn't inherited
  by another variant or by the block. Most blocks need none. A variant
  opts in by an attribute of its target in the BUILD file that names
  the lockfile: Bazel must know an action's inputs before it runs it,
  and only the action reads the layout file.
- **Discrete choices only.** It holds the values of the discrete choices
  that the layout leaves open at full auto: orders, cuts and their axis,
  arrays, gates' sides. Never a dimension: no coordinate, width or gap,
  which the solve derives from them. So a lockfile survives changes that
  only move dimensions, a parameter or a PDK's rule, while it stays
  feasible. With every open discrete choice given, the solve's integer
  variables are the grid's coordinates alone. Where its constraints are
  differences between coordinates with whole bounds, the LP relaxation
  has integral optimal vertices, so it solves as an LP would. Some are
  not: a reflection's sums (`Constraints.reflected`, `reflected_about`)
  and equal coverage's can leave the relaxation fractional (`x = y` with
  `x + y = 1` has only a fractional solution), and then integer
  optimization remains. How fast a locked block lowers is to be
  measured.
- **Precedence.** A value that the layout file states wins over the
  lockfile's; the lockfile's wins over the default. An entry is in
  effect only for a choice that the layout leaves at full auto; an
  entry for a choice that the layout now states, or sets to heuristic
  auto, is ineligible, and a lockfile that holds one doesn't work.
- **The search.** A command searches the open choices at full auto and
  writes the lockfile; only it may have a timeout. A search that a time
  limit stops isn't reproducible across machines, which is why builds
  read its result rather than run it.
- **Still works.** A lockfile works where it is feasible, no entry names
  what the IR no longer has, every entry is eligible (its choice at full
  auto in the layout), and it has an entry for every discrete choice
  that the layout leaves at full auto. A heuristic choice is its rule's
  and a value is the layout's, so neither has an entry.
- **Update.** An update drops the entries that name nothing and those
  no longer eligible, keeps the rest where they are feasible together,
  and searches the newly open choices with the kept ones fixed. Where
  the kept ones conflict, it releases a least conflicting set of them,
  chosen deterministically, and searches those again. A design so keeps
  its choices across edits that don't concern them.
- **Stale.** A build fails on a lockfile that doesn't work, saying to
  update it; it never solves the rest at auto unasked.
- **The invariant.** A variant drawn with its lockfile draws the same
  cell as with the entries in effect stated in its layout file as
  values. Without a lockfile, drawing with every choice stated as the
  value that full auto chose draws the same cell. This is the
  derived-gaps test's property, pinned equals derived, for every open
  choice.

## The files

lowering.py becomes a `lowering/` package, its modules by
responsibility, as the steps below bring them out: the core (the
constraints, the one solve, the shapes); the open choices; the
techniques, each a generator of constraints and a check; the
realization after the solve; the proofs; the lockfile; the result's
types. Order completion moves from pictures/expansion.py into the open
choices. A split by lines alone, before the steps, would keep the
present coupling, so it comes out of the steps rather than ahead of
them.

## Steps

Each step keeps every golden file byte for byte, or says in its MR
which layouts it moves and why; a step that moves a loop into the solve
may draw better than the loop did, and its goldens move with it.

1. **Record the concepts.** What the IR means, the line, one solve and
   purity, as decisions in decisions/authored_routing.md, editing the
   entries that they change.
2. **Purity.** `lower` returns its result, and the caller applies it.
   No layout moves.
3. **Gaps in the solve.** The gaps between rows and frames become
   variables of the solve, in place of the widening loop, with the
   existing `auto`, `at_least` and pinned modes.
4. **Each open choice, a kind at a time:** via cuts and their axis,
   arrays, orders. Each moves its loop into the solve, with its modes,
   its default and the pinned-equals-derived test for it.
5. **Reporting and pinning.** The lowering reports the value of each
   open choice; a command states them in the layout file.
6. **The lockfile:** its format (textproto), the search, the update,
   the check that it still works.
7. **The files**, as the modules have come out.

## Open questions

- **A choice's identity across edits.** A lockfile survives an edit
  only if its entries' keys do. Pictures name points by their named
  columns and lines (`via.N.high`), which inserting columns keeps
  (pictures/naming.py and its edit-invariance tests); a name by offset
  from one, such as `via.N+3.high`, changes when a column is inserted
  between, and choices that relate two objects, or that the expansion
  makes, need keys too. Keys of net, terminal and label names and the
  relation ("clkb's gate access left of outp's via") would hold; a
  choice without such a key is searched again on update.
- **Sweeps.** A sweep's variants have no targets; a base variant's
  lockfile could give each variant a start, its entries kept where they
  still work there, rather than pins.
- **Each kind's modes and default** (the table above), decided by its
  step, which is most of the design work that remains.
- **The size of the exact solve.** Where exact disjunctions make the
  integer part too large for a full solve, their kind's default stays
  heuristic. In a lockfile's search, the optimality gap that HiGHS
  reports bounds how much more a longer search of the same model could
  gain; it says nothing of what replacing a heuristic choice with full
  auto would gain, which only solving the other model shows.

## Not chosen

- **Handing the lowering's choices to blocks' authors by default.** It
  would need a sweep tool to choose well across variants, and makes
  every block pay for what few need. Stating a choice stays possible.
- **A lockfile for every block.** Friction for no gain on most blocks.
- **Dimensions in a lockfile.** They are the solve's to derive, and
  would tie a lockfile to every parameter.
- **A time limit on builds' solves.** It would make builds depend on
  the machine's speed and load.
- **Splitting lowering.py first.** See [The files](#the-files).
