// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// What a view reads of a reference to something inside a block, as Ledare
// names it (ledare/circuit/references.rs, `circuit_references`): the
// instances that hold it, outermost first, each followed by "/", then its
// leaf. An instance's and a device's name is an identifier; a net's leaf is
// a name with a bus's brackets, `d[3]`, or a connection's form, a part, ".", and
// its pin, `M1.d`. The views have no binding of the crate, so this holds
// the forms that they read to its grammar.

// An instance's, a device's or a pin's name: validate.py's `_NAME`.
const NAME = /^[A-Za-z_][A-Za-z0-9_]*$/;
// A net's identifier, of no dot: a name that may hold a bus's brackets.
const NET = /^[A-Za-z_][A-Za-z0-9_[\]]*$/;
// A connection's form: a part's name, ".", a terminal's or a port's.
const PIN = /^[A-Za-z_][A-Za-z0-9_]*\.[A-Za-z_][A-Za-z0-9_]*$/;

/**
 * The outermost instance that holds `reference`, a placed block's device
 * (`kind` "device") or net (`kind` "net"): "X1" of "X1/M3", "X1/X3/M3",
 * "X1/mid" and "X1/X3/M1.d". Null of a reference of the block's own, "M3",
 * and of a text of no reference's form, which names nothing, as the former
 * spelling "X1:M3" or "X1/X3:M3" doesn't.
 *
 * @param {string} reference
 * @param {"device" | "net"} kind
 * @returns {string | null}
 */
export function holderOf(reference, kind) {
  const parts = reference.split("/");
  if (parts.length < 2) return null;
  const leaf = parts[parts.length - 1];
  if (!parts.slice(0, -1).every((part) => NAME.test(part))) return null;
  const named =
    kind === "device" ? NAME.test(leaf) : NET.test(leaf) || PIN.test(leaf);
  return named ? parts[0] : null;
}
