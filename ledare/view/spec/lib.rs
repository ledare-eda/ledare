// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A block's bench and spec as a page (docs/internal/decisions/specs.md, "A block's
//! bench and spec are shown by `<block>_<pdk>_bench_view`, ..."): what each
//! of the spec's expectations asks, and how the bench measures it, as the
//! files and the runner say, nothing simulated.
//!
//! This crate is `bench_view`:
//!
//! - [`fill`] makes the view's content, a [`proto::BenchView`], from what a
//!   spec check reads, through the runner's loading, conditions and scopes
//!   (`spec_fixtures`);
//! - [`results`] adds a spec check's results to it, of the check's reports
//!   and its pool's extractions, `statistic` what a line's statistic is,
//!   `samples` a line of groups' samples, as the run computed each group's
//!   statistic from them, [`curves`] what its pool's simulations saved,
//!   and [`op`] the operating
//!   point that each kept, on the block's schematic;
//! - [`html`] writes it as a page or a fragment, with [`fixture_view`]'s
//!   views of the fixtures, the schematic view's, and the inline script, `js/*.mjs` bundled, which draws a spec view's
//!   results from what [`results_html`] gives it;
//! - [`summary`] writes it as plain text;
//! - [`select`] resolves what a view opens with (`--focus`, the hash).

pub mod child_forms;
pub mod curves;
pub use view_common::display;
pub mod figures;
pub mod fill;
pub mod fixture_view;
pub mod html;
pub mod live;
pub mod op;
pub mod results;
pub mod results_html;
pub(crate) mod samples;
pub mod select;
pub(crate) mod statistic;
pub mod summary;

#[cfg(test)]
mod testing;

/// The view's content: bench_view.proto's messages.
pub use bench_view_rust_proto::ledare::spec::view as proto;

/// The flags of `bench_view`, in their order on its usage line.
pub const USAGE: &str = "usage: bench_view --bench=<file.bench> --spec=<file.spec> \
    --descriptors=<FileDescriptorSet> --parameters-type=<full name> \
    --requirements-type=<full name> [--type=<name>=<description>]... \
    --circuit=<schematic_circuit.binpb> --parameters=<binpb> --requirements=<binpb> \
    --pdk-descriptor=<binpb> --simulation=<binpb> [--scenes-dir=<dir>] \
    --block=<name> --pdk=<name> [--bench-name=<path>] [--spec-name=<path>] \
    [--output=<page.html>] [--summary=<summary.txt>] [--data=<view.binpb>] \
    [--report=<schematic|postlayout>=<report.binpb>]... \
    [--calls=<schematic|postlayout>=<extracted.binpb>]... \
    [--plan=<schematic|postlayout>=<plan.binpb>]... \
    [--compiled=<schematic|postlayout>=<compiled.binpb>]... \
    [--simulations=<schematic|postlayout>=<simulations.binpb>]... \
    [--results=<schematic|postlayout>=<set>=<directory>]... \
    [--first=<schematic|postlayout>=<compile_inputs.binpb>]... \
    [--figures=<schematic|postlayout>=<responses.binpb>]... \
    [--fragment] [--saved-curves] [--all-curves] [--id=<id>] [--height=<px>] [--focus=<selector>] \
    [--layout=<layout_view_fragment.html>] \
    [--probe-group=<block's label>@<pdk>] [--block-scene=<scene.binpb>] \
    [--block-declarations=<declarations.binpb> --block-schematic=<block.schi> \
     [--block-title=<name>] [--child=<field>=<key>]... [--module=<key> ...]...] \
    [--block-under-test=<postlayout>=<block_under_test.binpb>] \
    [--unsimulated=<kind>|<why>]...";
