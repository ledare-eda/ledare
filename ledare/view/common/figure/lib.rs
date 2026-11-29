// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The figures' stylesheet (figure.css), which a view that draws figures
//! with the figure renderer (js/figure.mjs) adds to its shadow root after
//! the views' shared chrome (`view_common::html::CHROME_CSS`). A view that
//! draws none leaves it out, so the chrome carries no plot rules.

/// The figures' rules, each under the figure's host, `.lv-figure`, with the
/// figures' inks.
pub const FIGURE_CSS: &str = include_str!("figure.css");
