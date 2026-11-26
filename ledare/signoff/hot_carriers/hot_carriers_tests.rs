//! The hot carriers' Rust, of what hot_carriers_test.py, which holds the
//! check through its extension, reaches only with care: squares rounded
//! once past 2^53 and a length of 0; NumPy's `where`, `sign` and `minimum`
//! of NaNs and zeros; NumPy's broadcasting and indexing errors of a
//! period's arrays; the frontier's order; Python's `max` and `min` of ties;
//! the stated walk's refusals; and the channels of a file, their failures
//! and a device without its current.

use super::*;

use channel_readings_rust_proto::ledare::HotCarriersReadings;
use channels_part_rust_proto::ledare::ChannelsPart;
use channels_part_rust_proto::ledare::channels_part::{
    Array as ChannelsArray, Device as ChannelsDevice, Named, Period as ChannelsPeriod,
};
use circuit_rust_proto::ledare::module::Body;
use circuit_rust_proto::ledare::{AgingCritical, Instance, Intent, Module, Netlist, intent};
use readings_rust_proto::ledare::pool_readings::reading::Measured;
use readings_rust_proto::ledare::pool_readings::{Cycled, CycledDevice, CycledTerminal, Reading};

fn mosfet(finger_width_nm: i64, fingers: i32, length_nm: i64) -> Mosfet {
    Mosfet {
        finger_width_nm,
        fingers,
        multiplier: 1,
        length_nm,
        ..Default::default()
    }
}

#[test]
fn squares_rounded_once_and_a_length_of_none() {
    // 2**60 + 1 nm over 280: Python's quotient, rounded once.
    let wide = mosfet((1 << 60) + 1, 1000, 280);
    assert_eq!(
        squares(&wide).unwrap().to_bits(),
        python_int::true_division_by(((1i128 << 60) + 1) * 1000, 280).to_bits()
    );
    assert_eq!(squares(&mosfet(1000, 0, 280)).unwrap(), 1000.0 / 280.0);
    assert_eq!(squares(&mosfet(1000, 1, -500)).unwrap(), -2.0);
    let refused = squares(&mosfet(1000, 1, 0)).unwrap_err();
    assert_eq!(
        (refused.class, refused.words.as_str()),
        (Class::ZeroDivisionError, "division by zero")
    );
}

#[test]
fn through_as_numpy_computes_it() {
    let found = through(
        &line(&[2e-6, -2e-6, 1e-5, 0.0, -0.0, f64::NAN]),
        &line(&[-1e-6, 3e-6, 2e-6, 1.0, -1.0, 1.0]),
    )
    .unwrap()
    .values;
    assert_eq!(&found[..5], &[1e-6, -2e-6, 0.0, 0.0, 0.0]);
    // NaN * 1.0 isn't below 0: 0.0, as `where` chose.
    assert_eq!(found[5], 0.0);
    let found = through(&line(&[f64::NAN]), &line(&[-1.0])).unwrap();
    assert_eq!(found.values, vec![0.0]);
    let refused = through(&line(&[1.0, 2.0, 3.0]), &line(&[1.0, 2.0])).unwrap_err();
    assert_eq!(
        refused.words,
        "operands could not be broadcast together with shapes (3,) (2,) "
    );
    // One value is taken at every time, as NumPy broadcasts it.
    assert_eq!(
        through(&line(&[2.0]), &line(&[-1.0, -3.0])).unwrap().values,
        vec![1.0, 2.0]
    );
    // Of two dimensions, broadcast as NumPy broadcast them.
    let column = Nd::of(vec![2.0, -3.0], vec![2, 1]);
    let found = through(&column, &line(&[-1.0, 4.0])).unwrap();
    assert_eq!(
        (found.values, found.shape),
        (vec![1.0, 0.0, 0.0, -3.0], vec![2, 2])
    );
}

fn at(state: &str) -> At {
    At {
        state: state.to_string(),
        condition: "tt".to_string(),
    }
}

fn period<'a>(at: &'a At, times: &[f64], current: &[f64], d: &[f64], s: &[f64]) -> Period<'a> {
    Period {
        at,
        times: Nd::line(times.to_vec()),
        current: Nd::line(current.to_vec()),
        drain_v: Nd::line(d.to_vec()),
        source_v: Nd::line(s.to_vec()),
        reltol: TRANSIENT_RELTOL,
    }
}

fn line(values: &[f64]) -> Nd<f64> {
    Nd::line(values.to_vec())
}

#[test]
fn a_frontier_of_currents_falling_and_voltages_rising() {
    let (early, late) = (at("a"), at("b"));
    let periods = [
        period(
            &early,
            &[0.0, 1.0, 2.0],
            &[3e-3, 1e-3, f64::NAN],
            &[1.0, 3.0, 9.0],
            &[0.0, 0.0, 0.0],
        ),
        // As far beyond at a lower current: not a frontier's point.
        period(&late, &[0.0, 1.0], &[2e-3, 5e-4], &[1.0, 3.5], &[0.0, 0.0]),
    ];
    let found = frontier(&periods, 1.0).unwrap();
    let points: Vec<(f64, f64, &str)> = found
        .iter()
        .map(|p| (p.current_ua, p.volts, p.state.as_str()))
        .collect();
    assert_eq!(
        points,
        vec![
            (3e-3 * 1e6, 1.0, "a"),
            (1e-3 * 1e6, 3.0, "a"),
            (5e-4 * 1e6, 3.5, "b")
        ]
    );
    // Reversed, nothing conducts the other way.
    assert!(frontier(&periods, -1.0).unwrap().is_empty());
}

#[test]
fn a_periods_arrays_refused_as_numpy_refused_them() {
    let early = at("a");
    // A drain's voltages of another length than its source's.
    let refused = frontier(
        &[period(
            &early,
            &[0.0],
            &[1.0],
            &[1.0, 2.0],
            &[0.0, 0.0, 0.0],
        )],
        1.0,
    )
    .unwrap_err();
    assert_eq!(
        refused.words,
        "operands could not be broadcast together with shapes (2,) (3,) "
    );
    // A current of another length than the voltages'.
    let refused = frontier(
        &[period(
            &early,
            &[0.0, 1.0],
            &[1.0, 1.0, 1.0],
            &[1.0, 2.0],
            &[0.0, 0.0],
        )],
        1.0,
    )
    .unwrap_err();
    assert_eq!(
        refused.words,
        "operands could not be broadcast together with shapes (3,) (2,) "
    );
    // A current of one value, taken at every time, which its index then
    // refuses past the first.
    let refused = frontier(
        &[period(
            &early,
            &[0.0, 1.0],
            &[1.0],
            &[1.0, 2.0],
            &[0.0, 0.0],
        )],
        1.0,
    )
    .unwrap_err();
    assert_eq!(
        (refused.class, refused.words.as_str()),
        (
            Class::IndexError,
            "index 1 is out of bounds for axis 0 with size 1"
        )
    );
    // Fewer times than values.
    let refused = frontier(
        &[period(
            &early,
            &[0.0],
            &[1.0, 1.0],
            &[1.0, 2.0],
            &[0.0, 0.0],
        )],
        1.0,
    )
    .unwrap_err();
    assert_eq!(
        refused.words,
        "index 1 is out of bounds for axis 0 with size 1"
    );
}

fn point(current_ua: f64, beyond_v: f64, state: &str) -> HotCarrierPoint {
    HotCarrierPoint {
        current_ua,
        volts: beyond_v + 0.1,
        beyond_v,
        state: state.to_string(),
        ..Default::default()
    }
}

#[test]
fn of_two_ways_as_far_the_first() {
    let device = HotCarrierDevice {
        forward: vec![point(10.0, 1.0, "f")],
        reverse: vec![point(10.0, 1.0, "r")],
        floor_ua: 5.0,
        ..Default::default()
    };
    assert_eq!(drain_finding(&device, 2.0, "M1: V_DS").state, "f");
    assert_eq!(
        bidirectional_finding(&device, 2.0, "M1: bidirectional").state,
        "f"
    );
    // Below the floor, neither way conducts.
    let low = HotCarrierDevice {
        floor_ua: 11.0,
        ..device.clone()
    };
    assert_eq!(drain_finding(&low, 2.0, "M1: V_DS").state, "");
    // One way alone isn't bidirectional.
    let one = HotCarrierDevice {
        reverse: Vec::new(),
        ..device
    };
    let found = bidirectional_finding(&one, 2.0, "M1: bidirectional");
    assert_eq!((found.value, found.limit), (0.0, 2.0));
}

fn module(name: &str, critical: &[&str], instances: &[(&str, &str)]) -> Module {
    Module {
        name: name.to_string(),
        body: Some(Body::Netlist(Box::new(Netlist {
            intents: critical
                .iter()
                .map(|d| Intent {
                    kind: Some(intent::Kind::AgingCritical(Box::new(AgingCritical {
                        device: d.to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                })
                .collect(),
            instances: instances
                .iter()
                .map(|(i, m)| Instance {
                    name: i.to_string(),
                    module: m.to_string(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

#[test]
fn the_stated_devices_where_each_is_placed() {
    let package = Package {
        top: "top".to_string(),
        modules: vec![
            module("top", &["M3"], &[("X1", "child"), ("X2", "child")]),
            module("child", &["M1"], &[]),
        ],
        ..Default::default()
    };
    let found = stated(&package, "top").unwrap();
    let mut items: Vec<&str> = found.iter().map(String::as_str).collect();
    items.sort();
    assert_eq!(items, vec!["M3", "X1:M1", "X2:M1"]);
    let cycle = Package {
        top: "top".to_string(),
        modules: vec![
            module("top", &[], &[("X1", "a")]),
            module("a", &["M1"], &[("X2", "top")]),
        ],
        ..Default::default()
    };
    assert_eq!(stated(&cycle, "top"), Err(Raised::recursion()));
    let missing = Package {
        top: "top".to_string(),
        modules: vec![module("top", &[], &[("X1", "gone")])],
        ..Default::default()
    };
    assert_eq!(stated(&missing, "top"), Err(Raised::key("gone")));
    // SPICE text states nothing and places nothing.
    let spice = Package {
        top: "top".to_string(),
        modules: vec![
            module("top", &[], &[("X1", "text")]),
            Module {
                name: "text".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert!(stated(&spice, "top").unwrap().is_empty());
}

fn cycled(devices: &[(&str, &[&str])]) -> Reading {
    Reading {
        state: "cycling".to_string(),
        condition: "tt".to_string(),
        measured: Some(Measured::Cycled(Box::new(Cycled {
            times: vec![0.0, 1e-9],
            devices: devices
                .iter()
                .map(|(name, terminals)| CycledDevice {
                    name: name.to_string(),
                    terminals: terminals
                        .iter()
                        .map(|t| CycledTerminal {
                            name: t.to_string(),
                            values: vec![1.0, 2.0],
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

#[test]
fn a_files_channels_and_their_failures() {
    let found = channels::of_file(HotCarriersReadings {
        channels: vec![cycled(&[("M1", &["id", "d", "s"]), ("M2", &["id", "s"])])],
        ..Default::default()
    })
    .unwrap();
    let period = found.get(&at("cycling")).unwrap();
    assert_eq!(period.amperes.len(), 2);
    let m1 = period.volts.get(&"M1".to_string()).unwrap();
    assert_eq!(m1.keys().cloned().collect::<Vec<_>>(), vec!["d", "s"]);
    // A device without its current, as the Python's dict refused it.
    let refused = channels::of_file(HotCarriersReadings {
        channels: vec![cycled(&[("M1", &["d", "s"])])],
        ..Default::default()
    })
    .unwrap_err();
    assert_eq!(refused, Raised::key("id"));
    for (name, class) in [
        ("ChannelsError", Class::ChannelsError),
        ("RawFileError", Class::RawFileError),
        ("KeyError", Class::KeyError),
    ] {
        let refused = channels::of_file(HotCarriersReadings {
            failure: "words".to_string(),
            failure_type: name.to_string(),
            ..Default::default()
        })
        .unwrap_err();
        assert_eq!(refused.class, class);
    }
    let refused = channels::of_file(HotCarriersReadings {
        failure: "words".to_string(),
        failure_type: "Mystery".to_string(),
        ..Default::default()
    })
    .unwrap_err();
    assert_eq!(
        refused.words,
        "the readings record a failure of an unknown class, 'Mystery': words"
    );
}

#[test]
fn a_figure_of_each_kind() {
    use quantity_rust_proto::ledare::Quantity;
    let fraction = HotCarrierFigures {
        drain: buffa::MessageField::some(HotCarrierFigure {
            figure: Some(Figure::Fraction(0.5)),
            ..Default::default()
        }),
        current: buffa::MessageField::some(HotCarrierFigure {
            figure: Some(Figure::PerSquare(Box::new(Quantity {
                value: Some(1.0),
                unit: Some("uA".to_string()),
                ..Default::default()
            }))),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(figure(&fraction, FRACTION).unwrap(), Value::Figure(0.5));
    assert_eq!(figure(&fraction, CURRENT).unwrap(), Value::Figure(1000.0));
    // A fraction where a current goes, and none.
    let swapped = HotCarrierFigures {
        current: fraction.drain.clone(),
        ..Default::default()
    };
    for field in [FRACTION, CURRENT] {
        assert!(matches!(
            figure(&swapped, field),
            Err(Fault::Reported(words)) if words == format!(
                "the PDK's answer gives no {field} figure, nor why (signoff.hot_carriers)"
            )
        ));
    }
}

#[test]
fn a_frontier_beyond_the_tolerance_alone() {
    // At exactly the tolerance, 2 * VNTOL of a reltol of 0, no point; at
    // the next double above it, one.
    let here = at("boundary");
    let tolerance = 2.0 * VNTOL;
    let mut exact = period(&here, &[0.0], &[1.0], &[tolerance], &[0.0]);
    exact.reltol = 0.0;
    assert!(
        frontier(std::slice::from_ref(&exact), 1.0)
            .unwrap()
            .is_empty()
    );
    exact.drain_v.values[0] = tolerance.next_up();
    assert_eq!(frontier(&[exact], 1.0).unwrap().len(), 1);
}

/// Channels of one MOSFET, M1, held, at each of `states`, each period the
/// same.
fn same_channels(states: &[&str]) -> Dict<At, Channels> {
    let mut channels = Dict::new();
    for state in states {
        let mut volts = Dict::new();
        volts.insert("d".to_string(), Values::Owned(line(&[1.0])));
        volts.insert("s".to_string(), Values::Owned(line(&[0.0])));
        let mut amperes = Dict::new();
        amperes.insert("M1".to_string(), Values::Owned(line(&[1e-3])));
        let mut by_device = Dict::new();
        by_device.insert("M1".to_string(), volts);
        channels.insert(
            at(state),
            Channels {
                times: Values::Owned(line(&[1e-9])),
                amperes,
                volts: by_device,
            },
        );
    }
    channels
}

fn none(_: usize) -> Result<Nd<f64>, Fault> {
    panic!("held channels fetch nothing")
}

#[test]
fn of_periods_as_strong_the_first() {
    let channels = same_channels(&["first", "second"]);
    let hot = HotReadings {
        currents: Vec::new(),
        voltages: &Dict::new(),
        channels: &channels,
        fetch: &none,
    };
    let read = periods("M1", "M1", &hot, &[]).unwrap();
    let points = frontier(&read, 1.0).unwrap();
    assert_eq!(points.len(), 1);
    assert_eq!(points[0].state, "first");
}

#[test]
fn a_devices_series_fetched_where_it_is_read() {
    // Of channels read in process, each series fetched of its index, the
    // times first, then the current, the drain's and the source's, of the
    // device read alone.
    let mut channels = Dict::new();
    let mut volts = Dict::new();
    let mut each = Dict::new();
    each.insert("d".to_string(), Values::At(2));
    each.insert("s".to_string(), Values::At(3));
    volts.insert("M1".to_string(), each);
    let mut other = Dict::new();
    other.insert("d".to_string(), Values::At(5));
    other.insert("s".to_string(), Values::At(6));
    volts.insert("M2".to_string(), other);
    let mut amperes = Dict::new();
    amperes.insert("M1".to_string(), Values::At(1));
    amperes.insert("M2".to_string(), Values::At(4));
    channels.insert(
        at("cycling"),
        Channels {
            times: Values::At(0),
            amperes,
            volts,
        },
    );
    let fetched = std::cell::RefCell::new(Vec::new());
    let fetch = |k: usize| -> Result<Nd<f64>, Fault> {
        fetched.borrow_mut().push(k);
        Ok(Nd::line(vec![1e-9 * k as f64, 2e-9]))
    };
    let hot = HotReadings {
        currents: Vec::new(),
        voltages: &Dict::new(),
        channels: &channels,
        fetch: &fetch,
    };
    let read = periods("M1", "M1", &hot, &[]).unwrap();
    assert_eq!(read.len(), 1);
    assert_eq!(*fetched.borrow(), vec![0, 1, 2, 3]);
}

/// A chain of `levels` modules below the top, each placing the next, the
/// last stating its MOSFET aging-critical.
fn chain(levels: usize) -> Package {
    let mut modules: Vec<Module> = (0..levels)
        .map(|k| module(&format!("m{k}"), &[], &[("X", &format!("m{}", k + 1))]))
        .collect();
    modules.push(module(&format!("m{levels}"), &["M1"], &[]));
    Package {
        top: "m0".to_string(),
        modules,
        ..Default::default()
    }
}

#[test]
fn a_hierarchy_levels_deep_is_refused() {
    // A module 299 levels below the top is walked, one 300 levels below,
    // which the Python walked, and one of 1,200, which it refused, are
    // refused alike.
    let found = stated(&chain(LEVELS - 1), "m0").unwrap();
    assert_eq!(found.len(), 1);
    assert!(found.iter().next().unwrap().ends_with(":M1"));
    assert_eq!(stated(&chain(LEVELS), "m0"), Err(Raised::recursion()));
    assert_eq!(stated(&chain(1200), "m0"), Err(Raised::recursion()));
}

/// A module of SPICE text, which states and places nothing.
fn spice(name: &str) -> Module {
    Module {
        name: name.to_string(),
        body: Some(Body::ExternalSpice(Box::default())),
        ..Default::default()
    }
}

#[test]
fn a_spice_leaf_levels_deep_is_refused() {
    // A chain whose last module is SPICE text, which the Python entered a
    // level of its own: 299 levels below the top walked, 300 and 1,200
    // refused, as any module is.
    let spiced = |levels: usize| {
        let mut package = chain(levels);
        let last = package.modules.len() - 1;
        package.modules[last] = spice(&format!("m{levels}"));
        package
    };
    assert!(stated(&spiced(LEVELS - 1), "m0").unwrap().is_empty());
    assert_eq!(stated(&spiced(LEVELS), "m0"), Err(Raised::recursion()));
    assert_eq!(stated(&spiced(1200), "m0"), Err(Raised::recursion()));
    // A module whose subtree is SPICE text alone, walked once 298 levels
    // below the top, its leaf at 299; placed again a level lower, its leaf
    // 300 below the top, refused: its levels below count the leaf.
    let depth = LEVELS - 3;
    let mut modules: Vec<Module> = (0..depth)
        .map(|k| module(&format!("m{k}"), &[], &[("X", &format!("m{}", k + 1))]))
        .collect();
    modules.push(module(&format!("m{depth}"), &[], &[("A", "a"), ("Y", "y")]));
    modules.push(module("y", &[], &[("A", "a")]));
    modules.push(module("a", &[], &[("S", "s")]));
    modules.push(spice("s"));
    let package = Package {
        top: "m0".to_string(),
        modules,
        ..Default::default()
    };
    assert_eq!(stated(&package, "m0"), Err(Raised::recursion()));
    // A level higher, both placements' leaves within the limit.
    let higher = Package {
        top: "m1".to_string(),
        ..package
    };
    assert!(stated(&higher, "m1").unwrap().is_empty());
}

#[test]
fn a_block_placed_many_times_walked_once() {
    // 30 modules, each placing two of the next, none stating anything: 2^30
    // placements, walked in the time of 30 modules. Then a statement at the
    // bottom, found where each placement puts it; and a module missing at
    // the bottom of the first branch, refused there, first.
    let levels = 30;
    let mut modules: Vec<Module> = (0..levels)
        .map(|k| {
            let next = format!("m{}", k + 1);
            module(&format!("m{k}"), &[], &[("A", &next), ("B", &next)])
        })
        .collect();
    modules.push(module(&format!("m{levels}"), &[], &[]));
    let mut package = Package {
        top: "m0".to_string(),
        modules,
        ..Default::default()
    };
    assert!(stated(&package, "m0").unwrap().is_empty());
    let short = Package {
        modules: package.modules[..4]
            .iter()
            .cloned()
            .chain([module("m4", &["M1"], &[])])
            .collect(),
        ..package.clone()
    };
    assert_eq!(stated(&short, "m0").unwrap().len(), 16);
    package.modules.pop();
    assert_eq!(
        stated(&package, "m0"),
        Err(Raised::key(&format!("m{levels}")))
    );
}

#[test]
fn a_periods_arrays_of_other_shapes_as_numpy_read_them() {
    let here = at("cycling");
    // Times of one sample, of two dimensions, read as the one.
    let mut single = period(&here, &[0.0], &[1.0], &[1.0], &[0.0]);
    single.times = Nd::of(vec![0.0], vec![1, 1]);
    let found = frontier(&[single], 1.0).unwrap();
    assert_eq!(found.len(), 1);
    // Times of two samples, of two dimensions: `float` of a row of two.
    let mut wide = period(&here, &[0.0, 1.0], &[1.0, 1.0], &[1.0, 1.0], &[0.0, 0.0]);
    wide.times = Nd::of(vec![0.0, 1e-9], vec![1, 2]);
    let refused = frontier(&[wide], 1.0).unwrap_err();
    assert_eq!(
        (refused.class, refused.words.as_str()),
        (
            Class::TypeError,
            "only length-1 arrays can be converted to Python scalars"
        )
    );
    // Of no dimensions: its product with the sign NumPy's scalar, which it
    // indexes in its own words; the times an array, in others.
    let mut scalar = period(&here, &[0.0], &[1.0], &[1.0], &[0.0]);
    scalar.current = Nd::of(vec![1.0], vec![]);
    let refused = frontier(&[scalar], 1.0).unwrap_err();
    assert_eq!(refused.words, "invalid index to scalar variable.");
    let times = Nd::of(vec![0.0], vec![]);
    assert_eq!(
        times.row(0).unwrap_err().words,
        "too many indices for array: array is 0-dimensional, but 1 were indexed"
    );
    // Shapes that don't broadcast, in NumPy's words.
    let mut square = period(&here, &[0.0], &[1.0], &[1.0], &[0.0]);
    square.drain_v = Nd::of(vec![1.0; 6], vec![2, 3]);
    square.source_v = line(&[0.0; 4]);
    let refused = frontier(&[square], 1.0).unwrap_err();
    assert_eq!(
        refused.words,
        "operands could not be broadcast together with shapes (2,3) (4,) "
    );
}

/// An array of the channels apart, of `values` and `shape`.
fn array(values: &[f64], shape: &[u64]) -> Option<ChannelsArray> {
    Some(ChannelsArray {
        values: values.to_vec(),
        shape: shape.to_vec(),
        ..Default::default()
    })
}

/// A named array of the channels apart, of one dimension.
fn named(name: &str, values: &[f64]) -> Named {
    Named {
        name: name.to_string(),
        values: array(values, &[values.len() as u64]).into(),
        ..Default::default()
    }
}

#[test]
fn the_channels_apart_each_array_of_its_shape() {
    // A device of currents and no voltages, and one of voltages of no
    // terminal: each read as the in-process channels gave it; the times
    // of two dimensions, as NumPy held them.
    let period = ChannelsPeriod {
        state: "cycling".to_string(),
        condition: "tt".to_string(),
        times: array(&[0.0, 1e-9], &[1, 2]).into(),
        amperes: vec![named("M1", &[1.0, 2.0]), named("M2", &[1.0, 2.0])],
        volts: vec![
            ChannelsDevice {
                name: "M1".to_string(),
                terminals: vec![named("d", &[1.0, 2.0]), named("s", &[0.0, 0.0])],
                ..Default::default()
            },
            ChannelsDevice {
                name: "M3".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let found = channels::of_part(ChannelsPart {
        periods: vec![period.clone()],
        ..Default::default()
    })
    .unwrap();
    let read = found.get(&at("cycling")).unwrap();
    assert_eq!(
        read.times,
        Values::Owned(Nd::of(vec![0.0, 1e-9], vec![1, 2]))
    );
    assert_eq!(
        read.amperes.keys().cloned().collect::<Vec<_>>(),
        vec!["M1", "M2"]
    );
    assert_eq!(
        read.volts.keys().cloned().collect::<Vec<_>>(),
        vec!["M1", "M3"]
    );
    assert!(read.volts.get(&"M3".to_string()).unwrap().is_empty());
    assert!(read.volts.get(&"M2".to_string()).is_none());
    // An array of no dimensions, of its one value; and a shape that its
    // values don't fill, refused.
    let mut scalar = period.clone();
    scalar.times = array(&[0.0], &[]).into();
    let found = channels::of_part(ChannelsPart {
        periods: vec![scalar],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(
        found.get(&at("cycling")).unwrap().times,
        Values::Owned(Nd::of(vec![0.0], vec![]))
    );
    // NumPy's scalar, which NumPy indexes in its own words.
    let mut numpy = period.clone();
    let mut times = array(&[0.0], &[]).unwrap();
    times.scalar = true;
    numpy.times = Some(times).into();
    let found = channels::of_part(ChannelsPart {
        periods: vec![numpy],
        ..Default::default()
    })
    .unwrap();
    let Values::Owned(times) = &found.get(&at("cycling")).unwrap().times else {
        panic!("held")
    };
    assert_eq!(
        times.row(0).unwrap_err().words,
        "invalid index to scalar variable."
    );
    let mut short = period;
    short.times = array(&[0.0], &[2]).into();
    let refused = channels::of_part(ChannelsPart {
        periods: vec![short],
        ..Default::default()
    })
    .unwrap_err();
    assert_eq!(refused.class, Class::ValueError);
}
