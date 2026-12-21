// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Shared constants and interpolation helpers for the layout viewer.

export { COMPACT_WIDTH } from "../../common/js/viewport.mjs";

// Below this width the tabs fill the sidebar's strip, and their contents
// take a row of their own under them, opened by its tab.
export const MOBILE_WIDTH = 560;

export const BG = "#000000";
export const MAX_SCROLL = 1_000_000;
export const MAX_ZOOM_MULT = 64;
export const ANIM_MS = 450;
// How long a switch between two modes of one frame dissolves for.
export const DISSOLVE_MS = 160;
export const SVG_NS = "http://www.w3.org/2000/svg";
export const MONO = "ui-monospace, SFMono-Regular, Menlo, monospace";

export const BADGE_STYLE = {
  pmos: {
    fill: "rgba(244, 114, 182, 0.18)",
    stroke: "rgba(244, 114, 182, 0.72)",
    text: "#f9a8d4",
  },
  nmos: {
    fill: "rgba(96, 165, 250, 0.16)",
    stroke: "rgba(96, 165, 250, 0.68)",
    text: "#93c5fd",
  },
  cap: {
    fill: "rgba(45, 212, 191, 0.16)",
    stroke: "rgba(45, 212, 191, 0.7)",
    text: "#5eead4",
  },
  res: {
    fill: "rgba(251, 146, 60, 0.18)",
    stroke: "rgba(251, 146, 60, 0.7)",
    text: "#fdba74",
  },
  diode: {
    fill: "rgba(192, 132, 252, 0.18)",
    stroke: "rgba(192, 132, 252, 0.7)",
    text: "#d8b4fe",
  },
  cell: {
    fill: "rgba(129, 140, 248, 0.18)",
    stroke: "rgba(129, 140, 248, 0.7)",
    text: "#c7d2fe",
  },
  tap: {
    fill: "rgba(234, 179, 8, 0.15)",
    stroke: "rgba(234, 179, 8, 0.65)",
    text: "#fde047",
  },
  other: {
    fill: "rgba(148, 163, 184, 0.16)",
    stroke: "rgba(148, 163, 184, 0.65)",
    text: "#cbd5e1",
  },
};
export const COL_ANGLE = 0.84;
export const COL_COS = Math.cos(COL_ANGLE);
export const COL_SIN = Math.sin(COL_ANGLE);

export function lerp(a, b, t) {
  return a + (b - a) * t;
}

export function easeInOutCubic(t) {
  return t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;
}

// Spread 1D sorted coordinates so neighbours stay at least `minGap` apart
// while staying close to their target coordinates inside `[lo, hi]`.
