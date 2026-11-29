// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Listener lifecycle helpers shared by Ledare's interactive HTML views so
// every mounted fragment unregisters all window/document/DOM listeners on
// destroy().

export function addListener(bag, target, type, fn, opts) {
  target.addEventListener(type, fn, opts);
  bag.push(() => target.removeEventListener(type, fn, opts));
}

export function clearListeners(bag) {
  while (bag.length > 0) bag.pop()();
}
