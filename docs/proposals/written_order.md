<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: say order where it is meant

**Agreed 2026-12-23.** Steps 1 and 2 are implemented. The counts are of the
blocks' `.stk` files at `f6e728d45`.

A stick diagram has two problems with order. Where an order is meant, it is
often spread over many separate statements. Where none is meant, a wire's text
states one anyway. This proposal has three parts:

1. **Statements:** `left_to_right(a, b, c)` and `top_to_bottom(a, b, c)` replace
   `left_of(a, b)` and `above(a, b)`, and take a list.
2. **Joins:** a wire's plain list says only what is connected. `among(...)` and
   `in_order(...)` say where a column stands against contacts.
3. **The layout viewer** marks the whole list when one of its items is hovered.

Parts 1 and 3 should change no drawing. Part 2 may, so it starts with a trial.

This takes up "Bracketed joins" from the future work of
[explicit_references.md](done/explicit_references.md).

## Ordered statements

This is from
[fd_ota_top_to_bottom.stk](../../blocks/fd_ota/fd_ota_top_to_bottom.stk):

```python
# today
above(vss_pin_u, vss_pin_shu),
above(vss_pin_shu, vss_pin_g),
above(vss_pin_g, vss_pin_shl),
above(vss_pin_shl, vss_pin_l),

# proposed
top_to_bottom(vss_pin_u, vss_pin_shu, vss_pin_g, vss_pin_shl, vss_pin_l),
```

**The gain is certainty more than length.** Separate pairs may form a list, or
they may branch. A reader can only tell by comparing every name, without making
a mistake. A list can't branch.

The blocks almost never need a branch. Of the 17 groups that two or more
one-line pairs form today:

| The pairs form | Groups |
| -- | -- |
| A plain list | 15 |
| One list for each PDK, their pairs mixed together | 1 |
| A real branch, one track above two vias | 1 |

The mixed one becomes two lists that can be read on their own:

```python
top_to_bottom(cmfb_cl_u, cmfb_cl_pair, cmfb_cl_p, when = not gf180),
top_to_bottom(cmfb_cl_pair, cmfb_cl_cc, cmfb_cl_p, when = gf180),
```

### The rules

```
left_to_right(
    *items: Ref<Orderable> | ContactSet,
    layers: F<List[Layer]>? = None,
) -> Statement
top_to_bottom(
    *items: Ref<Orderable>,
    layers: F<List[Layer]>? = None,
) -> Statement
```

- **Items:** two or more, each once. `why` and `when` apply to the whole list.
- **Meaning:** each item stands before every later one, on each layer that both
  have metal on, or on those of them that `layers` names. Two vias of one column
  stand in a `top_to_bottom` list's order on that column, whatever `layers`
  says. The finer points of `left_of` and `above` stay, such as `above` without
  `layers` leaving the lower via of a stepped stack free.
- **Contacts:** `left_to_right` of one column and one contact set says what
  `left_of` says of them today, on every layer. Such a list has just those two
  items and takes no `layers`, and the next two rules don't concern it.
- **No empty steps:** something must hold every two neighbours in order, in a
  list of two as well: a layer that both have metal on, one of `layers` where it
  is given, or in `top_to_bottom` one column that both are vias of. If nothing
  does, in a variant that has the list, the diagram is refused there, naming the
  two and the layers of each.
- **No split lists:** a list may not start with the item, or the run of items,
  that another list ends with, where both have the same direction and are
  written with the same `when` and `layers`. So `(a, b)` and `(b, c)` are one
  list, and so are `(a, b, c)` and `(b, c, d)`. The diagram is refused at the
  later one, naming both. If each has a `why`, the joined list's `why` gives
  both reasons.

These rules are for diagrams. In a script only the words change: an order there
still holds each item against the next, as it does today.

**Why no empty steps.** Today `above(a, b)` between things with no common layer
is accepted and does nothing. A list with such a step would read as if it held
`b` between `a` and `c`, and `b` could land anywhere:

```python
# a, c: vias on m2 and m3.  b: a wire on m4 alone.
top_to_bottom(a, b, c),  # refused: a and b have no layer in common
top_to_bottom(a, c),  # what can be held
```

**Why no split lists.** Without this rule, `top_to_bottom(a, b)` and
`top_to_bottom(b, c)` would bring back the search for matching names. With it,
two lists that share an item either branch, run in different directions or hold
under different conditions.

It is closer to a lint rule than to a rule about meaning, but Stick has such
rules already, such as writing a wire's columns in the order of `columns`. It
also leaves fewer ways to write one chain, which helps a graphical editor: a new
step at the end of a list extends the list.

**How a list is held.** On each layer, each item is ordered against the next one
in the list that has metal there. For two neighbours that is the order that
`left_of` or `above` gives today. For two items further apart it is a new order,
and it is left out where the steps between already put the two in order.

They do if every item from the one to the other stands at one place: all of its
metal that the list orders is at one coordinate in the list's direction. A via
stands at one place. So does a wire up and down, or a column left to right.
These don't:

- a column up and down, or a wire across, which is long
- a track of several wires up and down, as each wire has a height of its own
- a column left to right that a cell's rail pin parts into runs
- a stepped stack of vias, where the list orders its lower via too.

```python
# a: a via on m2 and m3.  c: a via on m3 and m4.
# b: a track with one wire on m2 and another on m4, neither with metal on m3.
top_to_bottom(a, b, c),
```

Here `a` is held above the m2 wire, and `c` below the m4 wire. Nothing holds the
two wires at one height, so the steps alone would let `c` stand above `a`. The
list therefore orders `a` against `c` on m3. No list in the blocks needs such an
extra order today, as all are of vias.

The expansion must judge this by the metal that it made and the orders that it
stated, not by the kind of item. It once took a pair for implied by an order
that nothing had stated, and the lowering drew the pair reversed
([routing.md](../internal/decisions/routing.md#stick-diagrams)).

**The two rules shouldn't trap an author.** A joined list has the same
neighbours as its two parts, so if neither part has an empty step, the whole has
none. It adds an order only on a layer that a shared item lacks, and only where
the steps between don't settle it. That order can conflict with something else
in the diagram, such as the order of `rows`. An author who doesn't want it names
the `layers` of each list, and lists with different `layers` stay apart.

### Scripts

Scripts get the same two words. Of the 43 calls of `left_of` and `above` that
the blocks' scripts had, 15 already passed more than two things. `name`, `own`
and `label` stay as they are.

`top_to_bottom()` was taken there. It asked for the metal fill to be mirrored
across the middle row, and its name didn't mention fill. No block's script
called it, only Ledare's own tests. It becomes `mirrored_fill()`, and the option
`frame(top_to_bottom = True)` becomes `mirrored_fill = True`. Both keep their
`axis`. The sign-off report already uses the word for this.

### What else has to follow

- **`above = [...]` on a row** keeps its name. It lists the tracks over the row
  and would no longer share a word with a statement.
- **Conflict messages** name the pair that can't hold as well as its list. For a
  list of five, the list alone would say less than `above(a, b)` does today.
- **The choices report** suggests cuts and gaps, but no order, so nothing
  changes there.
- **Old words are simply unknown.** There is no alias and no hint.

## Joins on a wire

A row has already placed its contacts. A column that joins the same wire still
needs a place across. The three forms differ in where the column `x` may stand:

```
                                C     C     C
contacts, x               =========================   anywhere
among(contacts, x)              =============         from the first contact to the last
in_order(contacts, x)                        ======   right of all of them
in_order(x, contacts)     ======                      left of all of them
```

The wire then runs as far as it must to reach the contacts and `x`.

| Meaning | Today | Proposed |
| -- | -- | -- |
| Anywhere | can't be written | `contacts, x` |
| Within the contacts | `[contacts, x]` | `among(contacts, x)` |
| On one side | `contacts, x` | `in_order(contacts, x)` |

### Why change it

- **Readers don't expect a plain list to state a side.** In a small test, 3 of
  10 fresh readers from five models read `wire("t", contacts(load), t_col)`
  correctly. The test was written before nets became references, and it didn't
  state the left-to-right rule. Readers of `[contacts(r), x]` were right 2 times
  in 5, and of `among(contacts(r), x)` 5 times in 5. `in_order` has not been
  tested.
- **Authors must state something they may not mean.** There is no way to say
  "connected, anywhere". A resize can then make the written side false, and the
  diagram is refused though its circuit is fine. The authors of a downstream SAR
  ADC recorded 19 builds in one round spent on this. The figure is from their
  own notes, read by an agent, and has not been checked against the builds.
- **Rails already work this way.** The order of a rail's joins says nothing, and
  where a column lands is the lowering's choice within what `columns` says
  ([stick_format.md](../stick_format.md#rails)). A plain wire would follow the
  same rule.

### The rules

```
wire(net, *joins: Join | Among | InOrder, ...)
among(*joins: Join) -> Among
in_order(*joins: Join | Among) -> InOrder
```

`Among` and `InOrder` are not joins: they take no label or `cuts`, and nothing
but a wire or a strap accepts them.

- **A plain list** says what is connected. The formatter writes contacts and
  gates first and then the columns in the order of `columns`, as on a rail, so
  that the text doesn't look like a claim about sides.
- **`among`** holds at least one contact or gate set and at least one column.
  Each column stands at or between the outermost contacts and gate vias in the
  group. This is what brackets mean today.
- **`in_order`** compares the items of its own list, each a join or an `among`.
  A column stands right of every contact and gate via in the items before its
  own, and left of every one in the items after. It says nothing within an item.
  This is what a plain list means today, with the same refusal where the rows
  place them the other way. It holds at least one set and one column, counting
  those inside an `among`.
- **Together:** `among` may stand inside `in_order`, more than once. Nothing
  else nests. A column then lands only on or between those contacts of its
  `among` that the rows place where `in_order` allows, as it does with brackets
  today.

```python
in_order(among(gate(tail), ibias), ibias_link)  # ibias within, ibias_link right
in_order(among(contacts(left(r)), a), among(contacts(right(r)), b))
```

**`columns` still counts in a plain list.** Where `columns` writes a column
outside a row's ends, the column stands outside that row's contacts on every
wire that lists both plainly. The wire's own order says this today. `columns`
alone wouldn't always, as it binds a column only against a row that the column
reaches. About 60 of 350 such pairs don't reach, and with this rule their wires
keep their drawings.

Two things release it. `among` or `in_order` on the wire decides instead, where
`columns` doesn't bind the two. And `unordered` may name such a row, which is
refused today where the column doesn't reach it.

This is for a column and a row of one frame. Across frames, a column stands on
the side that the order of `frames` holds it on today, which gives the side on
every such wire in the blocks. Where that order holds nothing, the side is open,
and `in_order` states it.

**A free end names its side.** `end()` is first or last in the list today, which
a plain list can no longer say. Write `end("left")` or `end("right")`, at most
one of each, outside any group. What places a free end doesn't change. There are
70 in the blocks, 6 of them on a wire that also takes contacts.

**Straps** between things side by side take the same three forms. A rail in one
is still written first or last, as that names the end of the rail that the strap
lands on. `columns` has to agree with that already, so it claims nothing new.
Straps between things one above the other don't change.

**What reads a wire's order today must read what is held instead.** The symmetry
statements take from it which way a wire leaves each contact. `keep_clear` and
`shield` take from it how far a wire can reach. So do the edits of tracks and
the ends of exported pins. For a column whose side is open, they must treat it
as they treat one in brackets today. The formatter's order must never count as a
proof.

### What it means for today's wires

| What the wire has today | Wires | Becomes |
| -- | -- | -- |
| No contacts together with a column | 247 | Unchanged |
| Sides that `columns` gives too | 272 | A plain list, with the same drawing |
| Brackets alone | 113 | `among`, or a plain list where that draws as well |
| A side that `columns` doesn't give | 78 | `in_order`, or a plain list where that draws as well |
| Brackets and sides together | 9 | Both of the above |

So about 200 of 719 wires depend on the trial. In all, 84 wires state a side
that `columns` doesn't give, and 31 of them are in the folded cascode.

### The trial

The question is how often the freedom hurts. The lowering prefers vias of two
cuts and few line ends, then a small box and short wires. It doesn't know what a
block's specs are sensitive to.

1. **Draw an open column.** Today a landing stands between two known points of
   its wire. An open one may also stand beyond the last contact, where the wire
   must grow to reach it. This looks possible in Stick's expansion alone, with a
   run between two free ends that all of its vias land within, as it already
   makes for some facing joins (`expansion/run/`). That is untested.
2. **Free the sides.** Write the folded cascode's 31 wires with a side of their
   own as plain lists, and keep its brackets. Compare area, solve work, DRC, LVS
   and the post-layout results with today's, on both PDKs.
3. **Free the brackets,** apart from step 2. Write its 24 bracketed wires as
   plain lists, but for the 4 whose column `centred_on` places, which need their
   group.
4. **Free both,** and compare again.
5. **Add back what is needed.** In each of the three, put in `in_order` or
   `among` only where the result got worse, and count them.
6. **Replay the ADC's resizes** that were refused, and see whether they draw
   without an edit. One of the recorded cases was about brackets, not plain
   order, and its cause may be a side that `columns` states. This proposal
   wouldn't fix that. `unordered` might.

**If few sides come back,** adopt the rules above. As a starting point, take
"few" to be under a third of the 31 wires, with no spec result or solve limit
worse. The count for brackets decides only whether today's brackets become
`among` or plain lists.

**If many do,** the sides carry real intent and shouldn't be dropped silently.
Adopt the same words, but refuse a plain list that leaves a column's side open,
so that the author has to choose. Then add a word for an open side, such as
`anywhere(contacts, x)`, or the resizes that started this would still be
refused.

## The layout viewer

Hovering a via, or the header of a column or a track, draws its nearest limit on
each side. Where that limit is a free column, track or row, it is an amber arrow
with its name and "(order only)". So the canvas shows one neighbour each way,
and up and down it only shows those in the same frame. Each of the 44 lists of
the top-to-bottom FD OTA has vias in more than one frame, so no hover could
follow any of them to its end.

With lists, **hovering any item shows its whole list on the canvas:** one line
along the list, with a tick at each item.

```
 vss_pin_u    □ ─┐
 vss_pin_shu  □ ─┼─    the item under the pointer: a white tick
                 │
 vss_pin_g    □ ─┤
                 │
 vss_pin_shl  □ ─┤
 vss_pin_l    □ ─┘
```

- **No names, numbers or arrows.** The names here are only for this page. A
  hover shows no more labels than it would without the list. The inspector says
  which item it is: "2 of 5 in `top_to_bottom(...)`".
- **The line and the list's items are amber,** as "order only" is. The hovered
  item stays white.
- **The rest of the hover stays:** the hard limits and the region where the item
  may stand. Where the nearest limit is the item's neighbour in the list, or
  what holds that neighbour, the line takes its place and its label goes.
- **The line stands where it hides least,** beside the items, and the labels
  that stay are placed clear of it.
- **An item in several lists** shows a line for each. That happens where the
  order branches, where the lists differ in direction, `when` or `layers`, and
  for a column that is also ordered against contacts.
- **It works where the hover does:** in Logical and Proportional, and pinned by
  a click. Mask and Interface don't show a single via or column, and draw no
  line.

A prototype put a numbered name at each item and an arrow between each two.
There were too many labels, and it wasn't clear what an arrow's head meant.

The expansion records each written list beside the graph, with what each item
became: a via's node, or the cell's pin that it lands on; a column's or a wire's
nodes and pieces; and contacts. The graph keeps its pairs, so the lowering and
every drawing stay as they are.

**Orders that nobody wrote as a list keep their nearest limits.** What `rows`
and `columns` imply, and what the solver chose, is a partial order. Drawing it
as a list would claim more than is true. A script's orders keep theirs too, as
its expansion doesn't record them as lists.

The drawing is a decision of the
[layout library's](../internal/decisions/layout_library.md).

## Steps

1. **Ordered statements,** in diagrams and scripts, with the rename of
   `top_to_bottom()`. Every drawing should stay as it is. **Implemented.**
2. **The viewer's hover,** after step 1. **Implemented.**
3. **The trial,** on a branch. It doesn't depend on steps 1 and 2.
4. **The join forms,** by the trial's outcome, so that blocks migrate once.

Before step 4, repeat the reading test with the three forms side by side.

Steps 1 and 4 change the Stick guide, and step 1 the guide to procedural layouts
too. The decisions on brackets, on the written order as the graph's orders and
on `unordered` in [routing.md](../internal/decisions/routing.md#stick-diagrams)
change with step 4.

## Acceptance

- **Step 1:** each list expands to the orders that its pairs did, and in the
  blocks to no others, so no drawing changes.
  - Refused, each at its place: one item, an item twice, a contact set in a list
    of three, two neighbours that nothing holds in order, and a list that
    continues another.
  - Accepted: a branch, two lists that share an item in different directions or
    under different `when` or `layers`, two vias of one column where one lands
    on a pin, and a stepped via stack against a wire on its lower metal.
  - Two tracks whose stacks step across one m1 wire, one from above and one from
    below, draw the same from a joined list as from its two parts.
  - The outer order is stated with a column in the middle of a `top_to_bottom`
    list, and with the track of two wires above.
  - Every order in the blocks' diagrams holds something today. At least two of
    Ledare's own tests accept an order that holds nothing, and change.
- **Step 2:** hovering each item of a list draws the same line, with a tick at
  each of the same items, in Logical and Proportional, and no label more than
  without the list. An item in no list hovers as before. Tried on two lists that
  share an item, and on diagrams with subcells.
- **Step 4:** the 272 wires whose sides `columns` gives draw as before. Fixtures
  cover each form on a wire and a strap, with contacts, gate vias, parts, a row
  of cells, a mirrored half, two groups in one `in_order` and a group of which
  one contact is eligible. The tests of `mirror_y` and `keep_clear` that rest on
  a wire's order today still pass, and formatting a diagram changes neither. New
  tests put an open column on a wire that `shield` reads and on one with an
  exported pin. The column is written last and lands within the contacts or left
  of them.

## Open questions

1. **Is one leftover case acceptable?** Yes, settled with step 1. If `b` doesn't
   stand at one place, and `a` and `c` have no layer in common, a list can hold
   both steps and still let `c` stand before `a`. The two can't touch, so no
   layout goes wrong, but the list reads as if it held them. The case is rare,
   and refusing it needs a rule about such items that is hard to explain.
2. **How do facing joins pair when a column is open?** Contacts of two rows that
   face each other may share a via, unless a column is written between them. An
   open column is written nowhere in particular. 24 wires have contacts of two
   rows and a column outside brackets, but only 4 of them leave its side open.
   The folded cascode's `ibias` wire is one. The trial has to settle this.
3. **Is `mirrored_fill()` the right name?** The call does more than mirror fill.
   In a subcell it also records the axis that `place_rows` aligns frames by, and
   lets passive rows pair top to bottom. A name for the symmetry itself might
   say more.

## Not chosen

- **`in_order(a, b)` as the statement.** Between things on different wires it
  doesn't say which direction it means, and the items don't settle it: two vias
  can be ordered either way. Inside a wire the direction is clear.
- **`left_of(contacts, x)` beside the wire** where a side is meant. It repeats
  the contacts and stands away from the wire that it is about.
- **Keeping `left_of` with a list form of `above` alone.** `left_of` is clear as
  it is, but the two would then look like different kinds of statement.
- **Ordering a list's neighbours alone.** An item in the middle that doesn't
  stand at one place would leave the ones around it unordered on the layers that
  it lacks.
- **Stating every pair of a list.** Where a step between already orders two
  items, a direct order adds nothing but the space that the two nets need, up
  and down or across, even where the two stand clear of each other the other
  way. That can make a joined list impossible where its parts were not.
- **Leaving split lists to a suggestion.** Every list would again have to be
  checked against the names of all the others.
- **Renaming brackets to `among` and nothing else.** A plain list would still
  state a side that readers don't expect.
- **An entry for each list in the viewer's sidebar.** The Statements tab doesn't
  list authored orders today, but the question comes up while looking at an item
  in the drawing, and 44 more rows would bury the others.
- **Lists in the routing graph for the viewer's sake.** One item can stand for
  several vias on several layers, so a list isn't always one chain there.
