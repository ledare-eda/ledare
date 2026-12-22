// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the Python tests, which test the assembly through rows/native.py,
//! don't reach of the placement's own types and of a PDK's MOSFET classes.
//! What the pieces in native/ do is tested beside each.

use super::*;
use crate::declarations::Taps;

/// The cases that mirrored_test.py held the rows' copies of Python's
/// methods to while their Python lived, `NativeContact.obstacle`,
/// `TapDistance.moved` and `.describe`, `NativeRing.moved`, the names of
/// `Transistors`, `Resistors`, `Instances` and `CapacitorUnits`, and
/// `Taps(net, source=None)` (proposals/cpython_shaped_helpers.md, step 5),
/// each made as the Python's generators made it, its whole answer held to
/// an oracle that states what the Python did. A few dozen of the Python's
/// own answers, recorded at a150faf0e by
/// ledare/layout/record_mirrored_cases.py, are held as anchors, each case
/// written as the record writes it; every oracle agreed with the whole
/// record, 2,153 cases, once, before it went. `TapDistance.describe`
/// keeps all 60 of its recorded answers, as its oracle: they are Python's
/// formats "g" and ".3f" of a float, which no oracle short of
/// `python_format`, the crate that the Rust writes them with, restates.
mod mirrored_cases {
    use crate::declarations::{CapacitorUnits, Instances, Resistors, Taps, Transistors};
    use crate::native::{Contact, Ring, TapDistance};
    use crate::text::Value;
    use devices::{Rect, Shape};
    use ledare_literals::{float, quoted};
    use std::collections::HashMap;

    /// Recorded cases: each copy's path, a case's inputs and the Python's
    /// answer, as the record wrote them.
    const ANCHORS: &[(&str, &str, &str)] = &[
        // rows::native::Contact::obstacle: 11 of 11.
        (
            "rows::native::Contact::obstacle",
            r#"(Contact('a'),)"#,
            r#"'native.a'"#,
        ),
        (
            "rows::native::Contact::obstacle",
            r#"(Contact('pair.vss.sd.0'),)"#,
            r#"'native.pair.vss.sd.0'"#,
        ),
        (
            "rows::native::Contact::obstacle",
            r#"(Contact('µ'),)"#,
            r#"'native.µ'"#,
        ),
        (
            "rows::native::Contact::obstacle",
            r#"(Contact(''),)"#,
            r#"'native.'"#,
        ),
        (
            "rows::native::Contact::obstacle",
            r#"(Contact('row.rail'),)"#,
            r#"'native.row.rail'"#,
        ),
        (
            "rows::native::Contact::obstacle",
            r#"(Contact('native.x'),)"#,
            r#"'native.native.x'"#,
        ),
        (
            "rows::native::Contact::obstacle",
            r#"(Contact('a.b.c'),)"#,
            r#"'native.a.b.c'"#,
        ),
        (
            "rows::native::Contact::obstacle",
            r#"(Contact(' '),)"#,
            r#"'native. '"#,
        ),
        (
            "rows::native::Contact::obstacle",
            r#"(Contact('M1.d.sd.12'),)"#,
            r#"'native.M1.d.sd.12'"#,
        ),
        (
            "rows::native::Contact::obstacle",
            r#"(Contact('loads.R1.a'),)"#,
            r#"'native.loads.R1.a'"#,
        ),
        (
            "rows::native::Contact::obstacle",
            r#"(Contact('xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx'),)"#,
            r#"'native.xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx'"#,
        ),
        // rows::native::TapDistance::moved: 29 of 240.
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 0, ('t',)), 0, 0)"#,
            r#"(0.0, 0.0, 0.0, 5.0, 0, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 0, ('t',)), 5, -7)"#,
            r#"(0.0, 5.0, -7.0, 5.0, 0, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 0, ('t',)), 9007199254740993, -9007199254740993)"#,
            r#"(0.0, 9007199254740992.0, -9007199254740992.0, 5.0, 0, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 0, ('t',)), -1000, 3)"#,
            r#"(0.0, -1000.0, 3.0, 5.0, 0, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 15000, ('t',)), 9007199254740993, -9007199254740993)"#,
            r#"(0.0, 9007199254740992.0, -9007199254740992.0, 5.0, 15000, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 20001, ('t',)), -1000, 3)"#,
            r#"(0.0, -1000.0, 3.0, 5.0, 20001, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 15000, ('below', 'above')), 5, -7)"#,
            r#"(0.0, 5.0, -7.0, 5.0, 15000, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 20001, ('below', 'above')), 9007199254740993, -9007199254740993)"#,
            r#"(0.0, 9007199254740992.0, -9007199254740992.0, 5.0, 20001, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 15000, ('t',)), 0, 0)"#,
            r#"(3000.125, 1.5, -2.25, 5.0, 15000, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 20001, ('t',)), 5, -7)"#,
            r#"(3000.125, 6.5, -9.25, 5.0, 20001, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 6000, ('below', 'above')), -1000, 3)"#,
            r#"(3000.125, -998.5, 0.75, 5.0, 6000, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 20001, ('below', 'above')), 0, 0)"#,
            r#"(3000.125, 1.5, -2.25, 5.0, 20001, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 6000, ('t',)), 9007199254740993, -9007199254740993)"#,
            r#"(10000000000.0, 1.0007199254740992e+16, -1.0007199254740992e+16, 0.0, 6000, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 20001, ('t',)), 0, 0)"#,
            r#"(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 20001, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 6000, ('below', 'above')), 5, -7)"#,
            r#"(10000000000.0, 1000000000000005.0, -1000000000000007.0, 0.0, 6000, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 123456, ('below', 'above')), -1000, 3)"#,
            r#"(10000000000.0, 999999999999000.0, -999999999999997.0, 0.0, 123456, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 6000, ('t',)), 0, 0)"#,
            r#"(0.3, 0.1, 0.2, 0.125, 6000, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 123456, ('t',)), 9007199254740993, -9007199254740993)"#,
            r#"(0.3, 9007199254740992.0, -9007199254740992.0, 0.125, 123456, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 0, ('below', 'above')), -1000, 3)"#,
            r#"(0.3, -999.9, 3.2, 0.125, 0, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 123456, ('below', 'above')), 5, -7)"#,
            r#"(0.3, 5.1, -6.8, 0.125, 123456, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 0, ('t',)), -1000, 3)"#,
            r#"(12345.678901, -7789.123456, 98768.4321, 5.0, 0, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 123456, ('t',)), 0, 0)"#,
            r#"(12345.678901, -6789.123456, 98765.4321, 5.0, 123456, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 0, ('below', 'above')), 9007199254740993, -9007199254740993)"#,
            r#"(12345.678901, 9007199254734203.0, -9007199254642227.0, 5.0, 0, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 15000, ('below', 'above')), -1000, 3)"#,
            r#"(12345.678901, -7789.123456, 98768.4321, 5.0, 15000, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 0, ('t',)), 5, -7)"#,
            r#"(inf, 5.0, -7.0, 5.0, 0, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 15000, ('t',)), 9007199254740993, -9007199254740993)"#,
            r#"(inf, 9007199254740992.0, -9007199254740992.0, 5.0, 15000, ['t'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 0, ('below', 'above')), 0, 0)"#,
            r#"(inf, 0.0, 0.0, 5.0, 0, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 15000, ('below', 'above')), 5, -7)"#,
            r#"(inf, 5.0, -7.0, 5.0, 15000, ['below', 'above'])"#,
        ),
        (
            "rows::native::TapDistance::moved",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 20001, ('below', 'above')), -1000, 3)"#,
            r#"(inf, -1000.0, 3.0, 5.0, 20001, ['below', 'above'])"#,
        ),
        // rows::native::TapDistance::describe: 60 of 60.
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 0, ('t',)),)"#,
            r#"'furthest point (0, 0) um, tap distance 0.000 um, limit 0 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 6000, ('t',)),)"#,
            r#"'furthest point (0, 0) um, tap distance 0.000 um, limit 6 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 15000, ('t',)),)"#,
            r#"'furthest point (0, 0) um, tap distance 0.000 um, limit 15 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 123456, ('t',)),)"#,
            r#"'furthest point (0, 0) um, tap distance 0.000 um, limit 123.456 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 20001, ('t',)),)"#,
            r#"'furthest point (0, 0) um, tap distance 0.000 um, limit 20.001 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 0, ('below', 'above')),)"#,
            r#"'furthest point (0, 0) um, tap distance 0.000 um, limit 0 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 6000, ('below', 'above')),)"#,
            r#"'furthest point (0, 0) um, tap distance 0.000 um, limit 6 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 15000, ('below', 'above')),)"#,
            r#"'furthest point (0, 0) um, tap distance 0.000 um, limit 15 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 123456, ('below', 'above')),)"#,
            r#"'furthest point (0, 0) um, tap distance 0.000 um, limit 123.456 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.0, 0.0, 0.0, 5.0, 20001, ('below', 'above')),)"#,
            r#"'furthest point (0, 0) um, tap distance 0.000 um, limit 20.001 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 0, ('t',)),)"#,
            r#"'furthest point (0.0015, -0.00225) um, tap distance 3.000 um, limit 0 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 6000, ('t',)),)"#,
            r#"'furthest point (0.0015, -0.00225) um, tap distance 3.000 um, limit 6 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 15000, ('t',)),)"#,
            r#"'furthest point (0.0015, -0.00225) um, tap distance 3.000 um, limit 15 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 123456, ('t',)),)"#,
            r#"'furthest point (0.0015, -0.00225) um, tap distance 3.000 um, limit 123.456 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 20001, ('t',)),)"#,
            r#"'furthest point (0.0015, -0.00225) um, tap distance 3.000 um, limit 20.001 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 0, ('below', 'above')),)"#,
            r#"'furthest point (0.0015, -0.00225) um, tap distance 3.000 um, limit 0 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 6000, ('below', 'above')),)"#,
            r#"'furthest point (0.0015, -0.00225) um, tap distance 3.000 um, limit 6 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 15000, ('below', 'above')),)"#,
            r#"'furthest point (0.0015, -0.00225) um, tap distance 3.000 um, limit 15 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 123456, ('below', 'above')),)"#,
            r#"'furthest point (0.0015, -0.00225) um, tap distance 3.000 um, limit 123.456 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(3000.125, 1.5, -2.25, 5.0, 20001, ('below', 'above')),)"#,
            r#"'furthest point (0.0015, -0.00225) um, tap distance 3.000 um, limit 20.001 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 0, ('t',)),)"#,
            r#"'furthest point (1e+12, -1e+12) um, tap distance 10000000.000 um, limit 0 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 6000, ('t',)),)"#,
            r#"'furthest point (1e+12, -1e+12) um, tap distance 10000000.000 um, limit 6 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 15000, ('t',)),)"#,
            r#"'furthest point (1e+12, -1e+12) um, tap distance 10000000.000 um, limit 15 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 123456, ('t',)),)"#,
            r#"'furthest point (1e+12, -1e+12) um, tap distance 10000000.000 um, limit 123.456 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 20001, ('t',)),)"#,
            r#"'furthest point (1e+12, -1e+12) um, tap distance 10000000.000 um, limit 20.001 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 0, ('below', 'above')),)"#,
            r#"'furthest point (1e+12, -1e+12) um, tap distance 10000000.000 um, limit 0 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 6000, ('below', 'above')),)"#,
            r#"'furthest point (1e+12, -1e+12) um, tap distance 10000000.000 um, limit 6 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 15000, ('below', 'above')),)"#,
            r#"'furthest point (1e+12, -1e+12) um, tap distance 10000000.000 um, limit 15 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 123456, ('below', 'above')),)"#,
            r#"'furthest point (1e+12, -1e+12) um, tap distance 10000000.000 um, limit 123.456 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(10000000000.0, 1000000000000000.0, -1000000000000000.0, 0.0, 20001, ('below', 'above')),)"#,
            r#"'furthest point (1e+12, -1e+12) um, tap distance 10000000.000 um, limit 20.001 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 0, ('t',)),)"#,
            r#"'furthest point (0.0001, 0.0002) um, tap distance 0.000 um, limit 0 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 6000, ('t',)),)"#,
            r#"'furthest point (0.0001, 0.0002) um, tap distance 0.000 um, limit 6 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 15000, ('t',)),)"#,
            r#"'furthest point (0.0001, 0.0002) um, tap distance 0.000 um, limit 15 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 123456, ('t',)),)"#,
            r#"'furthest point (0.0001, 0.0002) um, tap distance 0.000 um, limit 123.456 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 20001, ('t',)),)"#,
            r#"'furthest point (0.0001, 0.0002) um, tap distance 0.000 um, limit 20.001 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 0, ('below', 'above')),)"#,
            r#"'furthest point (0.0001, 0.0002) um, tap distance 0.000 um, limit 0 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 6000, ('below', 'above')),)"#,
            r#"'furthest point (0.0001, 0.0002) um, tap distance 0.000 um, limit 6 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 15000, ('below', 'above')),)"#,
            r#"'furthest point (0.0001, 0.0002) um, tap distance 0.000 um, limit 15 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 123456, ('below', 'above')),)"#,
            r#"'furthest point (0.0001, 0.0002) um, tap distance 0.000 um, limit 123.456 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(0.3, 0.1, 0.2, 0.125, 20001, ('below', 'above')),)"#,
            r#"'furthest point (0.0001, 0.0002) um, tap distance 0.000 um, limit 20.001 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 0, ('t',)),)"#,
            r#"'furthest point (-6.78912, 98.7654) um, tap distance 12.346 um, limit 0 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 6000, ('t',)),)"#,
            r#"'furthest point (-6.78912, 98.7654) um, tap distance 12.346 um, limit 6 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 15000, ('t',)),)"#,
            r#"'furthest point (-6.78912, 98.7654) um, tap distance 12.346 um, limit 15 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 123456, ('t',)),)"#,
            r#"'furthest point (-6.78912, 98.7654) um, tap distance 12.346 um, limit 123.456 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 20001, ('t',)),)"#,
            r#"'furthest point (-6.78912, 98.7654) um, tap distance 12.346 um, limit 20.001 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 0, ('below', 'above')),)"#,
            r#"'furthest point (-6.78912, 98.7654) um, tap distance 12.346 um, limit 0 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 6000, ('below', 'above')),)"#,
            r#"'furthest point (-6.78912, 98.7654) um, tap distance 12.346 um, limit 6 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 15000, ('below', 'above')),)"#,
            r#"'furthest point (-6.78912, 98.7654) um, tap distance 12.346 um, limit 15 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 123456, ('below', 'above')),)"#,
            r#"'furthest point (-6.78912, 98.7654) um, tap distance 12.346 um, limit 123.456 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(12345.678901, -6789.123456, 98765.4321, 5.0, 20001, ('below', 'above')),)"#,
            r#"'furthest point (-6.78912, 98.7654) um, tap distance 12.346 um, limit 20.001 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 0, ('t',)),)"#,
            r#"'furthest point (0, 0) um, tap distance inf um, limit 0 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 6000, ('t',)),)"#,
            r#"'furthest point (0, 0) um, tap distance inf um, limit 6 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 15000, ('t',)),)"#,
            r#"'furthest point (0, 0) um, tap distance inf um, limit 15 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 123456, ('t',)),)"#,
            r#"'furthest point (0, 0) um, tap distance inf um, limit 123.456 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 20001, ('t',)),)"#,
            r#"'furthest point (0, 0) um, tap distance inf um, limit 20.001 um, held by tap row t'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 0, ('below', 'above')),)"#,
            r#"'furthest point (0, 0) um, tap distance inf um, limit 0 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 6000, ('below', 'above')),)"#,
            r#"'furthest point (0, 0) um, tap distance inf um, limit 6 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 15000, ('below', 'above')),)"#,
            r#"'furthest point (0, 0) um, tap distance inf um, limit 15 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 123456, ('below', 'above')),)"#,
            r#"'furthest point (0, 0) um, tap distance inf um, limit 123.456 um, held by tap rows below and above'"#,
        ),
        (
            "rows::native::TapDistance::describe",
            r#"(TapDistance(inf, 0.0, 0.0, 5.0, 20001, ('below', 'above')),)"#,
            r#"'furthest point (0, 0) um, tap distance inf um, limit 20.001 um, held by tap rows below and above'"#,
        ),
        // rows::native::Ring::moved: 29 of 558.
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 0, 1, 1), Rect(0, 0, 1, 1))), 0, 0)"#,
            r#"(((0, 0, 1, 1), (0, 0, 1, 1)), [('m1', (0, 0, 1, 1), 'vss'), ('tap', (0, 0, 1, 1), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 0, 1, 1), Rect(0, 0, 1, 1))), 3, -2)"#,
            r#"(((3, -2, 4, -1), (3, -2, 4, -1)), [('m1', (3, -2, 4, -1), 'vss'), ('tap', (3, -2, 4, -1), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 0, 1, 1), Rect(0, 0, 1, 1))), -5, 7)"#,
            r#"(((-5, 7, -4, 8), (-5, 7, -4, 8)), [('m1', (-5, 7, -4, 8), 'vss'), ('tap', (-5, 7, -4, 8), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 0, 1, 2), Rect(0, 0, 3, 2))), 0, 0)"#,
            r#"(((0, 0, 1, 2), (0, 0, 3, 2)), [('m1', (0, 0, 1, 2), 'vss'), ('tap', (0, 0, 3, 2), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 0, 1, 3), Rect(1, 0, 3, 3))), 3, -2)"#,
            r#"(((3, -2, 4, 1), (4, -2, 6, 1)), [('m1', (3, -2, 4, 1), 'vss'), ('tap', (4, -2, 6, 1), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 1, 1, 3), Rect(0, 1, 1, 2))), 3, -2)"#,
            r#"(((3, -1, 4, 1), (3, -1, 4, 0)), [('m1', (3, -1, 4, 1), 'vss'), ('tap', (3, -1, 4, 0), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 2, 1, 3), Rect(0, 1, 3, 3))), -5, 7)"#,
            r#"(((-5, 9, -4, 10), (-5, 8, -2, 10)), [('m1', (-5, 9, -4, 10), 'vss'), ('tap', (-5, 8, -2, 10), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 0, 2, 1), Rect(1, 2, 3, 3))), -5, 7)"#,
            r#"(((-5, 7, -3, 8), (-4, 9, -2, 10)), [('m1', (-5, 7, -3, 8), 'vss'), ('tap', (-4, 9, -2, 10), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 0, 2, 3), Rect(0, 0, 3, 2))), 0, 0)"#,
            r#"(((0, 0, 2, 3), (0, 0, 3, 2)), [('m1', (0, 0, 2, 3), 'vss'), ('tap', (0, 0, 3, 2), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 1, 2, 2), Rect(1, 0, 3, 3))), 0, 0)"#,
            r#"(((0, 1, 2, 2), (1, 0, 3, 3)), [('m1', (0, 1, 2, 2), 'vss'), ('tap', (1, 0, 3, 3), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 2, 2, 3), Rect(0, 1, 1, 2))), 0, 0)"#,
            r#"(((0, 2, 2, 3), (0, 1, 1, 2)), [('m1', (0, 2, 2, 3), 'vss'), ('tap', (0, 1, 1, 2), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 0, 3, 1), Rect(0, 1, 3, 3))), 3, -2)"#,
            r#"(((3, -2, 6, -1), (3, -1, 6, 1)), [('m1', (3, -2, 6, -1), 'vss'), ('tap', (3, -1, 6, 1), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 0, 3, 2), Rect(1, 2, 3, 3))), 3, -2)"#,
            r#"(((3, -2, 6, 0), (4, 0, 6, 1)), [('m1', (3, -2, 6, 0), 'vss'), ('tap', (4, 0, 6, 1), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 1, 3, 2), Rect(0, 0, 2, 1))), -5, 7)"#,
            r#"(((-5, 8, -2, 9), (-5, 7, -3, 8)), [('m1', (-5, 8, -2, 9), 'vss'), ('tap', (-5, 7, -3, 8), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 1, 3, 3), Rect(1, 0, 2, 2))), -5, 7)"#,
            r#"(((-5, 8, -2, 10), (-4, 7, -3, 9)), [('m1', (-5, 8, -2, 10), 'vss'), ('tap', (-4, 7, -3, 9), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(0, 2, 3, 3), Rect(2, 0, 3, 3))), -5, 7)"#,
            r#"(((-5, 9, -2, 10), (-3, 7, -2, 10)), [('m1', (-5, 9, -2, 10), 'vss'), ('tap', (-3, 7, -2, 10), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(1, 0, 2, 2), Rect(0, 1, 3, 3))), 0, 0)"#,
            r#"(((1, 0, 2, 2), (0, 1, 3, 3)), [('m1', (1, 0, 2, 2), 'vss'), ('tap', (0, 1, 3, 3), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(1, 0, 2, 3), Rect(1, 2, 3, 3))), 0, 0)"#,
            r#"(((1, 0, 2, 3), (1, 2, 3, 3)), [('m1', (1, 0, 2, 3), 'vss'), ('tap', (1, 2, 3, 3), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(1, 1, 2, 3), Rect(0, 0, 2, 1))), 3, -2)"#,
            r#"(((4, -1, 5, 1), (3, -2, 5, -1)), [('m1', (4, -1, 5, 1), 'vss'), ('tap', (3, -2, 5, -1), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(1, 2, 2, 3), Rect(1, 0, 2, 2))), 3, -2)"#,
            r#"(((4, 0, 5, 1), (4, -2, 5, 0)), [('m1', (4, 0, 5, 1), 'vss'), ('tap', (4, -2, 5, 0), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(1, 0, 3, 1), Rect(2, 0, 3, 3))), -5, 7)"#,
            r#"(((-4, 7, -2, 8), (-3, 7, -2, 10)), [('m1', (-4, 7, -2, 8), 'vss'), ('tap', (-3, 7, -2, 10), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(1, 0, 3, 3), Rect(0, 1, 2, 2))), -5, 7)"#,
            r#"(((-4, 7, -2, 10), (-5, 8, -3, 9)), [('m1', (-4, 7, -2, 10), 'vss'), ('tap', (-5, 8, -3, 9), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(1, 1, 3, 2), Rect(1, 1, 2, 3))), -5, 7)"#,
            r#"(((-4, 8, -2, 9), (-4, 8, -3, 10)), [('m1', (-4, 8, -2, 9), 'vss'), ('tap', (-4, 8, -3, 10), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(1, 2, 3, 3), Rect(0, 0, 2, 1))), 0, 0)"#,
            r#"(((1, 2, 3, 3), (0, 0, 2, 1)), [('m1', (1, 2, 3, 3), 'vss'), ('tap', (0, 0, 2, 1), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(2, 0, 3, 1), Rect(1, 0, 2, 2))), 0, 0)"#,
            r#"(((2, 0, 3, 1), (1, 0, 2, 2)), [('m1', (2, 0, 3, 1), 'vss'), ('tap', (1, 0, 2, 2), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(2, 0, 3, 2), Rect(2, 0, 3, 3))), 3, -2)"#,
            r#"(((5, -2, 6, 0), (5, -2, 6, 1)), [('m1', (5, -2, 6, 0), 'vss'), ('tap', (5, -2, 6, 1), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(2, 1, 3, 2), Rect(0, 1, 2, 2))), 3, -2)"#,
            r#"(((5, -1, 6, 0), (3, -1, 5, 0)), [('m1', (5, -1, 6, 0), 'vss'), ('tap', (3, -1, 5, 0), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(2, 1, 3, 3), Rect(1, 1, 2, 3))), -5, 7)"#,
            r#"(((-3, 8, -2, 10), (-4, 8, -3, 10)), [('m1', (-3, 8, -2, 10), 'vss'), ('tap', (-4, 8, -3, 10), 'vss')])"#,
        ),
        (
            "rows::native::Ring::moved",
            r#"(Ring((Rect(2, 2, 3, 3), Rect(2, 2, 3, 3))), -5, 7)"#,
            r#"(((-3, 9, -2, 10), (-3, 9, -2, 10)), [('m1', (-3, 9, -2, 10), 'vss'), ('tap', (-3, 9, -2, 10), 'vss')])"#,
        ),
        // rows::declarations::Transistors::names: 29 of 340.
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors((), None),)"#,
            r#"[]"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors((), ()),)"#,
            r#"[]"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors((), ()),)"#,
            r#"[]"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors((), ('M9',)),)"#,
            r#"['M9']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('µ',), ('µ',)),)"#,
            r#"['µ', 'µ']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M1', 'M2'), ('M9',)),)"#,
            r#"['M1', 'M2', 'M9']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M2', 'M2'), ()),)"#,
            r#"['M2', 'M2']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('µ', 'M1'), ('M1', 'µ')),)"#,
            r#"['µ', 'M1', 'M1', 'µ']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('a b', 'M1'), None),)"#,
            r#"['a b', 'M1']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('a b', 'a b'), ()),)"#,
            r#"['a b', 'a b']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M1', 'M1', 'µ'), ('M9',)),)"#,
            r#"['M1', 'M1', 'µ', 'M9']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M1', 'M2', 'µ'), None),)"#,
            r#"['M1', 'M2', 'µ']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M1', 'µ', 'M2'), ('M2', 'µ', 'M1')),)"#,
            r#"['M1', 'µ', 'M2', 'M2', 'µ', 'M1']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M1', 'a b', 'M2'), None),)"#,
            r#"['M1', 'a b', 'M2']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M2', 'M1', 'M1'), ()),)"#,
            r#"['M2', 'M1', 'M1']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M2', 'M1', 'a b'), ('M9',)),)"#,
            r#"['M2', 'M1', 'a b', 'M9']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M2', 'M2', 'a b'), None),)"#,
            r#"['M2', 'M2', 'a b']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M2', 'µ', 'µ'), ('µ', 'µ', 'M2')),)"#,
            r#"['M2', 'µ', 'µ', 'µ', 'µ', 'M2']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('M2', 'a b', 'M2'), ('M9',)),)"#,
            r#"['M2', 'a b', 'M2', 'M9']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('µ', 'M1', 'M2'), ()),)"#,
            r#"['µ', 'M1', 'M2']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('µ', 'M2', 'M1'), ('M9',)),)"#,
            r#"['µ', 'M2', 'M1', 'M9']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('µ', 'µ', 'M1'), None),)"#,
            r#"['µ', 'µ', 'M1']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('µ', 'µ', 'a b'), ('a b', 'µ', 'µ')),)"#,
            r#"['µ', 'µ', 'a b', 'a b', 'µ', 'µ']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('µ', 'a b', 'µ'), ('M9',)),)"#,
            r#"['µ', 'a b', 'µ', 'M9']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('a b', 'M1', 'µ'), ()),)"#,
            r#"['a b', 'M1', 'µ']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('a b', 'M2', 'M2'), ('M2', 'M2', 'a b')),)"#,
            r#"['a b', 'M2', 'M2', 'M2', 'M2', 'a b']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('a b', 'µ', 'M2'), None),)"#,
            r#"['a b', 'µ', 'M2']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('a b', 'a b', 'M1'), ()),)"#,
            r#"['a b', 'a b', 'M1']"#,
        ),
        (
            "rows::declarations::Transistors::names",
            r#"(Transistors(('a b', 'a b', 'a b'), ('M9',)),)"#,
            r#"['a b', 'a b', 'a b', 'M9']"#,
        ),
        // rows::declarations::Resistors::names: 29 of 312.
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M1',), None, ()),)"#,
            r#"['M1']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M1',), ('M1\'',), ('M1',)),)"#,
            r#"['M1', 'M1\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M2',), None, ()),)"#,
            r#"['M2']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M2',), ('M2\'',), ('M2',)),)"#,
            r#"['M2', 'M2\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M1', 'M2'), None, ()),)"#,
            r#"['M1', 'M2']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M2', 'µ'), ('M2\'', 'µ\''), ('M2',)),)"#,
            r#"['M2', 'µ', 'M2\'', 'µ\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('µ', 'a b'), ('µ\'', 'a b\''), ('µ',)),)"#,
            r#"['µ', 'a b', 'µ\'', 'a b\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('a b', 'M\'1'), None, ()),)"#,
            r#"['a b', 'M\'1']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M\'1', 'M1'), None, ()),)"#,
            r#"['M\'1', 'M1']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M1', 'M2', 'a b'), ('M1\'', 'M2\'', 'a b\''), ('M1',)),)"#,
            r#"['M1', 'M2', 'a b', 'M1\'', 'M2\'', 'a b\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M1', 'µ', 'M\'1'), ('M1\'', 'µ\'', 'M\'1\''), ('M1',)),)"#,
            r#"['M1', 'µ', 'M\'1', 'M1\'', 'µ\'', 'M\'1\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M1', '', 'a b'), None, ()),)"#,
            r#"['M1', '', 'a b']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M2', 'M1', 'µ'), None, ()),)"#,
            r#"['M2', 'M1', 'µ']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M2', 'µ', ''), None, ()),)"#,
            r#"['M2', 'µ', '']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M2', '', 'M1'), ('M2\'', '\'', 'M1\''), ('M2',)),)"#,
            r#"['M2', '', 'M1', 'M2\'', '\'', 'M1\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M2', 'M\'1', 'a b'), ('M2\'', 'M\'1\'', 'a b\''), ('M2',)),)"#,
            r#"['M2', 'M\'1', 'a b', 'M2\'', 'M\'1\'', 'a b\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('µ', 'M2', 'a b'), None, ()),)"#,
            r#"['µ', 'M2', 'a b']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('µ', 'a b', 'M\'1'), None, ()),)"#,
            r#"['µ', 'a b', 'M\'1']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('µ', 'M\'1', 'M2'), ('µ\'', 'M\'1\'', 'M2\''), ('µ',)),)"#,
            r#"['µ', 'M\'1', 'M2', 'µ\'', 'M\'1\'', 'M2\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('a b', 'M1', 'M\'1'), ('a b\'', 'M1\'', 'M\'1\''), ('a b',)),)"#,
            r#"['a b', 'M1', 'M\'1', 'a b\'', 'M1\'', 'M\'1\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('a b', 'µ', 'M2'), ('a b\'', 'µ\'', 'M2\''), ('a b',)),)"#,
            r#"['a b', 'µ', 'M2', 'a b\'', 'µ\'', 'M2\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('a b', 'M\'1', 'M1'), None, ()),)"#,
            r#"['a b', 'M\'1', 'M1']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('', 'M1', 'a b'), None, ()),)"#,
            r#"['', 'M1', 'a b']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('', 'µ', 'M1'), ('\'', 'µ\'', 'M1\''), ('',)),)"#,
            r#"['', 'µ', 'M1', '\'', 'µ\'', 'M1\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('', 'a b', 'µ'), ('\'', 'a b\'', 'µ\''), ('',)),)"#,
            r#"['', 'a b', 'µ', '\'', 'a b\'', 'µ\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M\'1', 'M1', 'µ'), None, ()),)"#,
            r#"['M\'1', 'M1', 'µ']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M\'1', 'M2', ''), None, ()),)"#,
            r#"['M\'1', 'M2', '']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M\'1', 'a b', 'M2'), ('M\'1\'', 'a b\'', 'M2\''), ('M\'1',)),)"#,
            r#"['M\'1', 'a b', 'M2', 'M\'1\'', 'a b\'', 'M2\'']"#,
        ),
        (
            "rows::declarations::Resistors::names",
            r#"(Resistors(('M\'1', '', 'a b'), ('M\'1\'', '\'', 'a b\''), ('M\'1',)),)"#,
            r#"['M\'1', '', 'a b', 'M\'1\'', '\'', 'a b\'']"#,
        ),
        // rows::declarations::Instances::names: 29 of 468.
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M1',), None, (), ()),)"#,
            r#"['M1']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M1',), ('M1\'',), ('M1',), ()),)"#,
            r#"['M1', 'M1\'']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M1',), None, (), (('M1', 90),)),)"#,
            r#"['M1']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M2',), None, (), ()),)"#,
            r#"['M2']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M2',), ('M2\'',), ('M2',), ()),)"#,
            r#"['M2', 'M2\'']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M2',), None, (), (('M2', 90),)),)"#,
            r#"['M2']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M1', 'M2'), None, (), (('M2', 90),)),)"#,
            r#"['M1', 'M2']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M2', 'a b'), None, (), (('a b', 90),)),)"#,
            r#"['M2', 'a b']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('µ', 'M\'1'), ('µ\'', 'M\'1\''), ('µ',), ()),)"#,
            r#"['µ', 'M\'1', 'µ\'', 'M\'1\'']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('', 'M2'), None, (), ()),)"#,
            r#"['', 'M2']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M\'1', 'a b'), None, (), ()),)"#,
            r#"['M\'1', 'a b']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M1', 'µ', 'M2'), None, (), (('M2', 90),)),)"#,
            r#"['M1', 'µ', 'M2']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M1', 'a b', 'M\'1'), ('M1\'', 'a b\'', 'M\'1\''), ('M1',), ()),)"#,
            r#"['M1', 'a b', 'M\'1', 'M1\'', 'a b\'', 'M\'1\'']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M1', 'M\'1', 'a b'), None, (), ()),)"#,
            r#"['M1', 'M\'1', 'a b']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M2', 'µ', 'a b'), None, (), ()),)"#,
            r#"['M2', 'µ', 'a b']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M2', 'a b', 'M\'1'), None, (), (('M\'1', 90),)),)"#,
            r#"['M2', 'a b', 'M\'1']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M2', 'M\'1', 'a b'), ('M2\'', 'M\'1\'', 'a b\''), ('M2',), ()),)"#,
            r#"['M2', 'M\'1', 'a b', 'M2\'', 'M\'1\'', 'a b\'']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('µ', 'M2', 'a b'), ('µ\'', 'M2\'', 'a b\''), ('µ',), ()),)"#,
            r#"['µ', 'M2', 'a b', 'µ\'', 'M2\'', 'a b\'']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('µ', '', 'M1'), None, (), ()),)"#,
            r#"['µ', '', 'M1']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('µ', 'M\'1', 'a b'), None, (), (('a b', 90),)),)"#,
            r#"['µ', 'M\'1', 'a b']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('a b', 'M2', 'µ'), None, (), (('µ', 90),)),)"#,
            r#"['a b', 'M2', 'µ']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('a b', '', 'M1'), ('a b\'', '\'', 'M1\''), ('a b',), ()),)"#,
            r#"['a b', '', 'M1', 'a b\'', '\'', 'M1\'']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('a b', 'M\'1', ''), None, (), ()),)"#,
            r#"['a b', 'M\'1', '']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('', 'M2', 'µ'), None, (), (('µ', 90),)),)"#,
            r#"['', 'M2', 'µ']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('', 'a b', 'M1'), None, (), (('M1', 90),)),)"#,
            r#"['', 'a b', 'M1']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('', 'M\'1', 'a b'), ('\'', 'M\'1\'', 'a b\''), ('',), ()),)"#,
            r#"['', 'M\'1', 'a b', '\'', 'M\'1\'', 'a b\'']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M\'1', 'M2', 'a b'), None, (), ()),)"#,
            r#"['M\'1', 'M2', 'a b']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M\'1', 'a b', 'M2'), None, (), ()),)"#,
            r#"['M\'1', 'a b', 'M2']"#,
        ),
        (
            "rows::declarations::Instances::names",
            r#"(Instances(('M\'1', '', 'a b'), None, (), (('a b', 90),)),)"#,
            r#"['M\'1', '', 'a b']"#,
        ),
        // rows::declarations::CapacitorUnits::names: 29 of 152.
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M1',)),)"#,
            r#"['M1']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M2',)),)"#,
            r#"['M2']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('µ',)),)"#,
            r#"['µ']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('a b',)),)"#,
            r#"['a b']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M1', 'µ')),)"#,
            r#"['M1', 'µ']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M2', 'a b')),)"#,
            r#"['M2', 'a b']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('µ', '-')),)"#,
            r#"['µ']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('-', 'M1')),)"#,
            r#"['M1']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M1', 'M1', 'µ')),)"#,
            r#"['M1', 'µ']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M1', 'M2', 'a b')),)"#,
            r#"['M1', 'M2', 'a b']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M1', 'µ', '-')),)"#,
            r#"['M1', 'µ']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M1', '-', 'M1')),)"#,
            r#"['M1']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M2', 'M1', 'M2')),)"#,
            r#"['M2', 'M1']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M2', 'M2', 'µ')),)"#,
            r#"['M2', 'µ']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M2', 'µ', 'a b')),)"#,
            r#"['M2', 'µ', 'a b']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('M2', 'a b', '-')),)"#,
            r#"['M2', 'a b']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('µ', 'M1', 'M2')),)"#,
            r#"['µ', 'M1', 'M2']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('µ', 'M2', 'µ')),)"#,
            r#"['µ', 'M2']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('µ', 'µ', 'a b')),)"#,
            r#"['µ', 'a b']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('µ', 'a b', '-')),)"#,
            r#"['µ', 'a b']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('a b', 'M1', 'M1')),)"#,
            r#"['a b', 'M1']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('a b', 'M2', 'M2')),)"#,
            r#"['a b', 'M2']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('a b', 'µ', 'µ')),)"#,
            r#"['a b', 'µ']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('a b', 'a b', 'a b')),)"#,
            r#"['a b']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('a b', '-', '-')),)"#,
            r#"['a b']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('-', 'M2', 'M1')),)"#,
            r#"['M2', 'M1']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('-', 'µ', 'M2')),)"#,
            r#"['µ', 'M2']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('-', 'a b', 'µ')),)"#,
            r#"['a b', 'µ']"#,
        ),
        (
            "rows::declarations::CapacitorUnits::names",
            r#"(CapacitorUnits(('-', '-', 'a b')),)"#,
            r#"['a b']"#,
        ),
        // rows::declarations::Taps::on: 12 of 12.
        (
            "rows::declarations::Taps::on",
            r#"('M1',)"#,
            r#"('', 'M1', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('M2',)"#,
            r#"('', 'M2', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('µ',)"#,
            r#"('', 'µ', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('a b',)"#,
            r#"('', 'a b', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('',)"#,
            r#"('', '', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('M\'1',)"#,
            r#"('', 'M\'1', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('vss',)"#,
            r#"('', 'vss', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('vdd',)"#,
            r#"('', 'vdd', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('v"dd',)"#,
            r#"('', 'v"dd', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('',)"#,
            r#"('', '', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('名',)"#,
            r#"('', '名', 'None', '1', 'None', '', '', None)"#,
        ),
        (
            "rows::declarations::Taps::on",
            r#"('a\\b',)"#,
            r#"('', 'a\\b', 'None', '1', 'None', '', '', None)"#,
        ),
    ];

    /// Devices' names, of a row's string or not, as the rows name them.
    const NAMES: [&str; 6] = ["M1", "M2", "µ", "a b", "", "M'1"];

    fn strs(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    /// A Python tuple of strs, `('a',)`, `('a', 'b')`, `()`.
    fn tuple(items: &[String]) -> String {
        let written: Vec<String> = items.iter().map(|s| quoted(s)).collect();
        match written.len() {
            1 => format!("({},)", written[0]),
            _ => format!("({})", written.join(", ")),
        }
    }

    fn list(items: &[String]) -> String {
        let written: Vec<String> = items.iter().map(|s| quoted(s)).collect();
        format!("[{}]", written.join(", "))
    }

    fn halves(right: &Option<Vec<String>>) -> String {
        right.as_deref().map_or("None".to_string(), tuple)
    }

    fn rect(r: &Rect) -> String {
        format!("Rect({}, {}, {}, {})", r.x0, r.y0, r.x1, r.y1)
    }

    fn corners(r: &Rect) -> String {
        format!("({}, {}, {}, {})", r.x0, r.y0, r.x1, r.y1)
    }

    /// `itertools.product(items, repeat=count)`, in its order.
    fn product<T: Clone>(items: &[T], count: usize) -> Vec<Vec<T>> {
        let mut found = vec![Vec::new()];
        for _ in 0..count {
            found = found
                .into_iter()
                .flat_map(|head| {
                    items.iter().map(move |item| {
                        let mut next = head.clone();
                        next.push(item.clone());
                        next
                    })
                })
                .collect();
        }
        found
    }

    /// `itertools.permutations(items, count)`, in its order.
    fn permutations<T: Clone>(items: &[T], count: usize) -> Vec<Vec<T>> {
        if count == 0 {
            return vec![Vec::new()];
        }
        let mut found = Vec::new();
        for (k, item) in items.iter().enumerate() {
            let mut rest = items.to_vec();
            rest.remove(k);
            for mut tail in permutations(&rest, count - 1) {
                tail.insert(0, item.clone());
                found.push(tail);
            }
        }
        found
    }

    /// Every rectangle in 0..3, as mirrored_test.py's `SMALL`.
    fn small() -> Vec<Rect> {
        let spans = [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)];
        let mut found = Vec::new();
        for (x0, x1) in spans {
            for (y0, y1) in spans {
                found.push(Rect::new(x0, y0, x1, y1));
            }
        }
        found
    }

    /// Each anchor of `path` held to the cases made: its inputs among
    /// them, written alike, and its answer theirs; with `all`, every case
    /// anchored.
    fn anchored(path: &str, cases: &[(String, String)], all: bool) {
        let answers: HashMap<&str, &str> = cases
            .iter()
            .map(|(inputs, answer)| (inputs.as_str(), answer.as_str()))
            .collect();
        let mut held = 0;
        for (anchor, inputs, answer) in ANCHORS {
            if *anchor != path {
                continue;
            }
            assert_eq!(answers.get(inputs), Some(answer), "{path}: {inputs}");
            held += 1;
        }
        assert!(held > 0, "{path}: no anchor");
        if all {
            assert_eq!(held, cases.len(), "{path}: every case anchored");
        }
    }

    /// The oracle of the names of a row of two halves: its left half's,
    /// then its right half's, if it has one, as `left + (right or ())`.
    fn left_then_right(left: &[String], right: &Option<Vec<String>>) -> Vec<String> {
        let mut names = left.to_vec();
        if let Some(right) = right {
            names.extend(right.iter().cloned());
        }
        names
    }

    /// A rectangle moved, in 128 bits, as Python's ints add, and back in
    /// 64, where every case's lands.
    fn shifted(r: &Rect, dx: i64, dy: i64) -> Rect {
        let at =
            |v: i64, d: i64| i64::try_from(i128::from(v) + i128::from(d)).expect("within 64 bits");
        Rect::new(at(r.x0, dx), at(r.y0, dy), at(r.x1, dx), at(r.y1, dy))
    }

    #[test]
    fn a_contacts_obstacle_is_its_name_after_native() {
        let long = "x".repeat(300);
        let names = [
            "a",
            "pair.vss.sd.0",
            "µ",
            "",
            "row.rail",
            "native.x",
            "a.b.c",
            " ",
            "M1.d.sd.12",
            "loads.R1.a",
            &long,
        ];
        let mut cases = Vec::new();
        for (k, name) in names.iter().enumerate() {
            let contact = Contact {
                name: name.to_string(),
                shape: Shape::new("", Rect::new(0, 0, 1, 1), ""),
                region: Rect::new(0, 0, 1, 1),
                kind: "sd",
                up: None,
                matched: false,
                upright: false,
                no_cuts: Vec::new(),
                scope: String::new(),
                device: String::new(),
                terminal: String::new(),
                site_key: String::new(),
                optional_site: false,
                site_region: None,
                site_orientation: physical_interface_rust_proto::ledare::Axis::AXIS_UNSPECIFIED,
                site_designated_rect: None,
                site_designated_orientation:
                    physical_interface_rust_proto::ledare::Axis::AXIS_UNSPECIFIED,
                site_mating_ends: Vec::new(),
                site_origins: Vec::new(),
                checked_site: false,
            };
            let inputs = format!("(Contact({}),)", quoted(name));
            let obstacle = contact.obstacle();
            assert_eq!(
                obstacle,
                format!("native.{name}"),
                "Contact::obstacle[{k}]: {inputs}"
            );
            cases.push((inputs, quoted(&obstacle)));
        }
        anchored("rows::native::Contact::obstacle", &cases, true);
    }

    fn tap_distances() -> Vec<TapDistance> {
        let mut found = Vec::new();
        for (distance, x, y, tolerance) in [
            (0.0, 0.0, 0.0, 5.0),
            (3000.125, 1.5, -2.25, 5.0),
            (1e10, 1e15, -1e15, 0.0),
            (0.3, 0.1, 0.2, 0.125),
            (12345.678901, -6789.123456, 98765.4321, 5.0),
            (f64::INFINITY, 0.0, 0.0, 5.0),
        ] {
            for taps in [strs(&["t"]), strs(&["below", "above"])] {
                for limit in [0, 6000, 15000, 123456, 20001] {
                    found.push(TapDistance {
                        furthest: ::taps::Furthest {
                            distance,
                            x,
                            y,
                            tolerance,
                        },
                        limit,
                        taps: taps.clone(),
                    });
                }
            }
        }
        found
    }

    fn tap_distance(t: &TapDistance) -> String {
        let f = &t.furthest;
        format!(
            "TapDistance({}, {}, {}, {}, {}, {})",
            float(f.distance),
            float(f.x),
            float(f.y),
            float(f.tolerance),
            t.limit,
            tuple(&t.taps)
        )
    }

    #[test]
    fn a_tap_distance_moves_its_furthest_point_alone() {
        let mut cases = Vec::new();
        for t in tap_distances() {
            for (dx, dy) in [(0, 0), (5, -7), ((1 << 53) + 1, -(1 << 53) - 1), (-1000, 3)] {
                let inputs = format!("({}, {dx}, {dy})", tap_distance(&t));
                // Python's float plus an int: the int as the nearest float,
                // a tie to the even, then the sum.
                let expected = TapDistance {
                    furthest: ::taps::Furthest {
                        x: t.furthest.x + dx as f64,
                        y: t.furthest.y + dy as f64,
                        ..t.furthest
                    },
                    ..t.clone()
                };
                let m = t.moved(dx, dy);
                assert_eq!(m, expected, "TapDistance::moved: {inputs}");
                let f = &m.furthest;
                cases.push((
                    inputs,
                    format!(
                        "({}, {}, {}, {}, {}, {})",
                        float(f.distance),
                        float(f.x),
                        float(f.y),
                        float(f.tolerance),
                        m.limit,
                        list(&m.taps)
                    ),
                ));
            }
        }
        assert_eq!(cases.len(), 240);
        anchored("rows::native::TapDistance::moved", &cases, false);
    }

    #[test]
    fn a_tap_distance_is_described_as_the_python_described_it() {
        let cases: Vec<(String, String)> = tap_distances()
            .iter()
            .map(|t| (format!("({},)", tap_distance(t)), quoted(&t.describe())))
            .collect();
        assert_eq!(cases.len(), 60);
        anchored("rows::native::TapDistance::describe", &cases, true);
    }

    #[test]
    fn a_ring_moves_its_columns_and_shapes_alone() {
        let small = small();
        let mut cases = Vec::new();
        for (k, pair) in product(&small, 2).into_iter().enumerate() {
            if k % 7 != 0 {
                continue;
            }
            let (left, right) = (pair[0], pair[1]);
            let ring = Ring {
                name: "r".to_string(),
                net: "vss".to_string(),
                kind: "ptap".to_string(),
                taps: ("top".to_string(), "bottom".to_string()),
                rows: strs(&["a"]),
                columns: (left, right),
                shapes: vec![
                    Shape::new("m1", left, "vss"),
                    Shape::new("tap", right, "vss"),
                ],
                around: String::new(),
            };
            for (dx, dy) in [(0, 0), (3, -2), (-5, 7)] {
                let inputs = format!("(Ring(({}, {})), {dx}, {dy})", rect(&left), rect(&right));
                let expected = Ring {
                    columns: (shifted(&left, dx, dy), shifted(&right, dx, dy)),
                    shapes: ring
                        .shapes
                        .iter()
                        .map(|s| Shape::new(&s.layer, shifted(&s.rect, dx, dy), &s.net))
                        .collect(),
                    ..ring.clone()
                };
                let m = ring.moved(dx, dy);
                assert_eq!(m, expected, "Ring::moved: {inputs}");
                let shapes: Vec<String> = m
                    .shapes
                    .iter()
                    .map(|s| {
                        format!(
                            "({}, {}, {})",
                            quoted(&s.layer),
                            corners(&s.rect),
                            quoted(&s.net)
                        )
                    })
                    .collect();
                cases.push((
                    inputs,
                    format!(
                        "(({}, {}), [{}])",
                        corners(&m.columns.0),
                        corners(&m.columns.1),
                        shapes.join(", ")
                    ),
                ));
            }
        }
        assert_eq!(cases.len(), 558);
        anchored("rows::native::Ring::moved", &cases, false);
    }

    #[test]
    fn a_row_of_transistors_names_its_halves_left_then_right() {
        let mut cases = Vec::new();
        for count in 0..4 {
            for left in product(&strs(&NAMES[..4]), count) {
                let reversed: Vec<String> = left.iter().rev().cloned().collect();
                for right in [None, Some(Vec::new()), Some(reversed), Some(strs(&["M9"]))] {
                    let row = Transistors {
                        name: String::new(),
                        left: left.clone(),
                        right: right.clone(),
                        marks: Vec::new(),
                        sd: Value::from("up"),
                        dummies: Value::Int(0),
                        butted: Value::Bool(false),
                        source: None,
                    };
                    let inputs = format!("(Transistors({}, {}),)", tuple(&left), halves(&right));
                    let names: Vec<String> = row.names().cloned().collect();
                    assert_eq!(
                        names,
                        left_then_right(&left, &right),
                        "Transistors: {inputs}"
                    );
                    cases.push((inputs, list(&names)));
                }
            }
        }
        assert_eq!(cases.len(), 340);
        anchored("rows::declarations::Transistors::names", &cases, false);
    }

    #[test]
    fn a_row_of_resistors_names_its_halves_left_then_right() {
        let mut cases = Vec::new();
        for count in 1..4 {
            for left in permutations(&strs(&NAMES), count) {
                let primed: Vec<String> = left.iter().map(|n| format!("{n}'")).collect();
                for (right, flipped) in [(None, Vec::new()), (Some(primed), left[..1].to_vec())] {
                    let row = Resistors {
                        left: left.clone(),
                        right: right.clone(),
                        name: Value::from("r"),
                        tap: Value::from("down"),
                        flipped: Value::Tuple(
                            flipped.iter().map(|n| Value::from(n.as_str())).collect(),
                        ),
                        flipped_names: flipped.clone(),
                        turned: Vec::new(),
                        source: None,
                    };
                    let inputs = format!(
                        "(Resistors({}, {}, {}),)",
                        tuple(&left),
                        halves(&right),
                        tuple(&flipped)
                    );
                    let names = row.names();
                    assert_eq!(names, left_then_right(&left, &right), "Resistors: {inputs}");
                    cases.push((inputs, list(&names)));
                }
            }
        }
        assert_eq!(cases.len(), 312);
        anchored("rows::declarations::Resistors::names", &cases, false);
    }

    #[test]
    fn a_row_of_cells_names_its_halves_left_then_right() {
        let mut cases = Vec::new();
        for count in 1..4 {
            for left in permutations(&strs(&NAMES), count) {
                let primed: Vec<String> = left.iter().map(|n| format!("{n}'")).collect();
                let last = left[left.len() - 1].clone();
                for (right, mirrored, turned) in [
                    (None, Vec::new(), Vec::new()),
                    (Some(primed), left[..1].to_vec(), Vec::new()),
                    (None, Vec::new(), vec![(last, 90)]),
                ] {
                    let row = Instances {
                        left: left.clone(),
                        right: right.clone(),
                        name: Value::from("r"),
                        mirrored: mirrored.clone(),
                        turned: turned.clone(),
                        source: None,
                    };
                    let turns: Vec<String> = turned
                        .iter()
                        .map(|(n, k)| format!("({}, {k})", quoted(n)))
                        .collect();
                    let turns = match turns.len() {
                        1 => format!("({},)", turns[0]),
                        _ => format!("({})", turns.join(", ")),
                    };
                    let inputs = format!(
                        "(Instances({}, {}, {}, {turns}),)",
                        tuple(&left),
                        halves(&right),
                        tuple(&mirrored)
                    );
                    let names = row.names();
                    assert_eq!(names, left_then_right(&left, &right), "Instances: {inputs}");
                    cases.push((inputs, list(&names)));
                }
            }
        }
        assert_eq!(cases.len(), 468);
        anchored("rows::declarations::Instances::names", &cases, false);
    }

    #[test]
    fn a_row_of_capacitor_units_names_each_capacitor_once_by_its_first_place() {
        let mut places = strs(&NAMES[..4]);
        places.push("-".to_string());
        let mut cases = Vec::new();
        for count in 1..4 {
            for row in product(&places, count) {
                if row.iter().all(|p| p == "-") {
                    continue;
                }
                let units = CapacitorUnits {
                    places: row.clone(),
                    right: None,
                    name: Value::from("u"),
                    legs: Value::from("down"),
                    turned: Vec::new(),
                    source: None,
                };
                let inputs = format!("(CapacitorUnits({}),)", tuple(&row));
                // `dict.fromkeys` of the places but "-": each once, in the
                // order of its first place.
                let mut first: Vec<String> = Vec::new();
                for place in row.iter().filter(|p| *p != "-") {
                    if !first.contains(place) {
                        first.push(place.clone());
                    }
                }
                let names = units.names();
                assert_eq!(names, first, "CapacitorUnits: {inputs}");
                cases.push((inputs, list(&names)));
            }
        }
        assert_eq!(cases.len(), 152);
        anchored("rows::declarations::CapacitorUnits::names", &cases, false);
    }

    #[test]
    fn a_row_of_taps_on_a_net_takes_the_pythons_defaults() {
        let mut nets = strs(&NAMES);
        nets.extend(strs(&["vss", "vdd", "v\"dd", "\u{85}", "名", "a\\b"]));
        let mut cases = Vec::new();
        for net in &nets {
            let t = Taps::on(net);
            let inputs = format!("({},)", quoted(net));
            // `Taps(net, source=None)`'s dataclass defaults.
            let expected = Taps {
                name: String::new(),
                net: net.clone(),
                rail_width: Value::None,
                contact_rows: Value::Int(1),
                width: Value::None,
                ring: String::new(),
                around: String::new(),
                source: None,
            };
            assert_eq!(t, expected, "Taps::on: {inputs}");
            cases.push((
                inputs,
                format!(
                    "({}, {}, {}, {}, {}, {}, {}, {})",
                    quoted(&t.name),
                    quoted(&t.net),
                    quoted(&t.rail_width.repr()),
                    quoted(&t.contact_rows.repr()),
                    quoted(&t.width.repr()),
                    quoted(&t.ring),
                    quoted(&t.around),
                    t.source.as_deref().map_or("None".to_string(), quoted)
                ),
            ));
        }
        anchored("rows::declarations::Taps::on", &cases, true);
    }
}

#[test]
fn native_place_reads_mos_classes_with_no_hardcoded_core_name() {
    use circuit_rust_proto::ledare::{Mosfet, Polarity};
    use pdk_rust_proto::ledare::{MosClassLayout, tap_distance};

    use crate::declarations::Transistors;
    use crate::fixtures::varied;

    let make_row_and_devices = |device_class: &str| {
        let mut devices = BTreeMap::new();
        devices.insert(
            "MN1".to_string(),
            Mosfet {
                d: "out".into(),
                g: "in".into(),
                s: "vss".into(),
                b: "vss".into(),
                cell: "nfet_03v3".into(),
                device_class: device_class.into(),
                polarity: Polarity::NMOS.into(),
                finger_width_nm: 1000,
                length_nm: 280,
                fingers: 1,
                multiplier: 1,
                ..Default::default()
            },
        );
        let rows = [
            Native::Cell(CellRow::Transistors(Transistors {
                name: "nmos".into(),
                left: vec!["MN1".into()],
                right: None,
                marks: Vec::new(),
                sd: Value::from("up"),
                dummies: Value::Int(0),
                butted: Value::Bool(false),
                source: Some("cls.stk:1".into()),
            })),
            Native::Cell(CellRow::Taps(Taps {
                name: "tie".into(),
                source: Some("cls.stk:2".into()),
                ..Taps::on("vss")
            })),
        ];
        (devices, rows)
    };

    // 1. Descriptor whose unmarked class is named "thin" (no "core" in mos_classes)
    //    draws "thin" end-to-end and refuses "core" naming "thin".
    let renamed = varied("gf180mcuD", |pdk| {
        pdk.device_classes[0].name = "thin".into();
        pdk.layout.get_or_insert_default().mos_classes = vec![MosClassLayout {
            device_class: "thin".into(),
            ..Default::default()
        }];
        if let Some(tap_distance::Answer::Limits(limits)) = &mut pdk
            .signoff
            .get_or_insert_default()
            .tap_distance
            .get_or_insert_default()
            .answer
        {
            for rule in &mut limits.rules {
                if rule.device_class == "core" {
                    rule.device_class = "thin".into();
                }
            }
        }
    });
    let empty_res = BTreeMap::new();
    let empty_cap = BTreeMap::new();
    let empty_dio = BTreeMap::new();
    let empty_set = BTreeSet::new();
    let empty_inst = BTreeMap::new();
    let empty_cells = BTreeMap::new();
    let empty_mods = BTreeMap::new();
    let empty_sub = BTreeMap::new();
    let empty_units = BTreeMap::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = uncontacted::Circuit::default();
    let grounds: BTreeSet<String> = ["vss".to_string()].into();

    let (thin_devices, rows) = make_row_and_devices("thin");
    let given = Given {
        tech: &renamed,
        least: LeastRows::default(),
        devices: &thin_devices,
        resistors: &empty_res,
        capacitors: &empty_cap,
        diodes: &empty_dio,
        matched: &empty_set,
        current: &[],
        single: &[],
        grounds: &grounds,
        single_at: &[],
        untaken: &empty_untaken,
        uncontacted: &empty_uncontacted,
        rows: (0, 0),
        children: Children {
            instances: &empty_inst,
            cells: &empty_cells,
            differing: &empty_set,
            modules: &empty_mods,
            subcells: &empty_sub,
            child_interfaces: None,
        },
        fill_groups: &[],
        units: &empty_units,
        script: false,
    };
    let placed = place(
        &given,
        &rows,
        &[StatedGap::AtLeast(0)],
        None,
        &[],
        &[],
        &[],
        &[],
    )
    .expect("descriptor with unmarked class 'thin' draws it");
    assert_eq!(placed.rows.len(), 2);

    // 2. Descriptor with no mos_classes entry draws none (even "core").
    let none = varied("gf180mcuD", |pdk| {
        pdk.layout.get_or_insert_default().mos_classes.clear();
    });
    let (core_devices, core_rows) = make_row_and_devices("core");
    let none_given = Given {
        tech: &none,
        devices: &core_devices,
        ..given
    };
    let err = place(
        &none_given,
        &core_rows,
        &[StatedGap::AtLeast(0)],
        None,
        &[],
        &[],
        &[],
        &[],
    )
    .unwrap_err();
    match err {
        Failure::Problems { problems, .. } => {
            assert_eq!(problems.len(), 1);
            assert_eq!(
                problems[0].wrong,
                "MN1 is a core device, which gf180mcuD's layout rules give no layout"
            );
            assert_eq!(problems[0].valid, "its rows draw no MOSFET class");
        }
        other => panic!("expected Problems, got {other:?}"),
    }
}
