// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Alpine, the crate `alpine_js`: its build for a page, `dist/cdn.min.js`, at
//! the version that package.json pins and pnpm-lock.yaml checks by its
//! integrity, which a whole page of a view under ledare/view holds once, as
//! the schematic view's does (ledare/view/schematic/html.rs). A crate of its
//! own, as the file is the build's, so that a view's crate takes its script
//! from its source.

/// Alpine's text.
pub const ALPINE: &str = include_str!(env!("ALPINE"));
