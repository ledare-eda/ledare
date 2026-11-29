// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The strips' stylesheet (`strip.css`), which a view that shows in-cell
//! strips with the shared widget (`js/strip.mjs`) adds to its shadow root
//! after the views' shared chrome (`view_common::html::CHROME_CSS`). A view
//! that shows none leaves it out, so the chrome carries no strip rules.

#![deny(missing_docs)]

/// The strips' rules, each under the strip's host, `.lv-strip`, with the
/// strips' theme custom properties and shared ink fallbacks.
pub const STRIP_CSS: &str = include_str!("strip.css");
