// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The host of procedural layouts (proposals/done/procedural_layouts.md, "The
//! host", "Step 3 in detail"): evaluates a layout script, `<block>.stk.star`,
//! in one variant of its block with the `starlark` crate, and gives what
//! Stick's first three steps give of a diagram, so that the drawing step
//! reads a script's as it reads a diagram's: the rows' declarations, the
//! statements that the rows draw by, the parameters' first, the rows
//! placed, and the `Expanded`; or the script's errors at their places.
//!
//! - [`Inputs`] are the script's name and text, the variant's parameters,
//!   the circuit from the block's schematic, the PDK's descriptor and the
//!   cells of the blocks that its rows of cells place.
//! - [`run`] states the parameters' statements, then evaluates the script:
//!   its rows' words record each row's declaration as it is called, made
//!   and checked by the rows' crate's own constructors and checks, as
//!   Stick's expansion makes a diagram's, a row of cells' among them, and
//!   the meets, the line-ups and the fill's groups of rows of cells
//!   (cells.rs);
//!   `place_rows`, once, places them, as one frame or as frames side by
//!   side (frames.rs), by the request that the rows' inputs' crate derives
//!   (`rows_inputs::request`), with the children's cells, and checks their
//!   pairs against the schematic's, and gives the placed rows, a cell's
//!   pins among their pins; the routing's words make the things of the
//!   routing IR on them, each written into the graph at its call with its
//!   provenance, and give their handles (routing.rs, images.rs,
//!   correspondences.rs, things.rs, handles.rs), and hold it to the rows' objects
//!   (holds.rs); the statements' words state each
//!   statement, checked at its call as `Layout.state` checks it
//!   (stating.rs); then the checks after the run hold that the rows were
//!   placed, that
//!   `place_rows` took each row's and gap's value, that something of the
//!   graph meets every terminal and that the statements' images are stated
//!   alike (checks.rs), and that an order holds every stub from a capacitor
//!   unit's foot off its own plate (feet.rs). It gives the outputs, or every error as a
//!   [`Diagnostic`], which [`Diagnostic::render`] shows at its place.
//! - [`describe`] writes the outputs as text, a line each.
//! - A script with subcells (procedural_layouts.md, "Subcells"), each a
//!   call of a function of its top level that a row of cells places, the
//!   function of no parameters itself or bound to its arguments by
//!   `subcell` (calls.rs), is drawn in three modes, each writing what
//!   Stick's chain writes of a diagram's:
//!   [`plan`], which runs each cut's function up to its rows and writes
//!   each subcell's part at its level ([`Plan`]), the cut read from its
//!   declarations and held to the rules of the crate `cuts` (plan.rs);
//!   [`run`] of a subcell's call (`Inputs::of_subcell`), its function
//!   called with the arguments that its part records, given its callees'
//!   parts and cells, whose exports and statements are checked
//!   against the planned cut once it has run; and [`run`] of the block's
//!   own layout, given level 1's (`Inputs::with_subcells`).
//!
//! What a script reads beside its rows: `p()` and `value_in`, every host's
//! (`procedural_host`); `pdk()`, the PDK's name; `rules()`, the PDK's rules
//! as Ledare draws by them, the methods of the rows' Rust `tech::Tech`;
//! `matched_nets(net)`, the schematic's pair of a net and its image, as
//! routing/assistance.py's `MatchedNets` finds and checks it; the words of what
//! a name is of, `net`, `pin`, `part`, `port` and `port_group`, looked up in the
//! schematic (references.rs), and `part(name).port_group(group)`; and the
//! attributes of the handles that the routing's words give.
//!
//! The run, its dialect and bounds, the places and the diagnostics are
//! what every host shares, the crate `procedural_host`
//! (ledare/procedural/), whose run evaluates the script with this host's
//! words and state (host.rs). The host gives a script no clock,
//! randomness, file or environment, so a script is a function of its
//! inputs, and bounds the depth of its calls and the steps that it takes.
//! It shares with Stick the rows' crate, the IR and the `Expanded`'s
//! message and text's writer (`expanded_text`), never the front end's or
//! the expansion's code.

#![deny(missing_docs)]

mod calls;
mod cells;
mod centroids;
mod checks;
mod correspondences;
mod describe;
mod feet;
mod frames;
mod handles;
mod holds;
mod host;
mod images;
mod interface;
mod landings;
mod matched;
mod plan;
mod recorder;
mod references;
mod routing;
mod rows;
mod rules;
mod stating;
#[cfg(test)]
mod testing;
mod things;
mod values;
mod words;

pub use describe::describe;
pub use host::{Inputs, Outputs, run};
pub use plan::{Plan, plan};
pub use procedural_host::Diagnostic;
