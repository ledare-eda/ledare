//! The diode bias's Rust, of what diode_bias_test.py, which holds the
//! check through its extension, can't reach: a diode's worst in NumPy's
//! order of its maximum, and the figure of a junction that the voltage
//! check's figures don't give.

use super::*;

fn waveforms(times: Vec<f64>, anode: Vec<f64>, cathode: Vec<f64>) -> VoltageWaveforms {
    let mut terminals = Dict::new();
    terminals.insert("a".to_string(), anode);
    terminals.insert("c".to_string(), cathode);
    let mut volts = Dict::new();
    volts.insert("D1".to_string(), Source::Owned(terminals));
    VoltageWaveforms { times, volts }
}

fn held_only(_: usize, _: usize) -> Result<Terminals, Fault> {
    Ok(Dict::new())
}

#[test]
fn the_worst_over_a_period() {
    let at = At {
        state: "cycling".to_string(),
        condition: "tt".to_string(),
    };
    let mut periods = Dict::new();
    periods.insert(
        at.clone(),
        waveforms(
            vec![0.0, 1e-9, 2e-9],
            vec![0.0, 0.5, 0.2],
            vec![0.0, 0.0, 0.0],
        ),
    );
    let found = worst("D1", "D1", &Dict::new(), &periods, &held_only)
        .ok()
        .unwrap();
    assert_eq!((found.volts, found.into), (0.5, Some(1e-9)));
    // A reverse-biased diode's forward bias is 0, less its tolerance.
    assert!(found.beyond < 0.5 && found.beyond > 0.49);
    let refused = worst("D2", "X1:D2", &Dict::new(), &periods, &held_only).unwrap_err();
    assert!(
        matches!(refused, Fault::Reported(w) if w == "cycling at tt gives no voltages of X1:D2")
    );
    let refused = worst("D1", "D1", &Dict::new(), &Dict::new(), &held_only).unwrap_err();
    assert!(matches!(refused, Fault::Reported(w) if w == "no DC state and no activity gives D1"));
}

#[test]
fn every_reading_found_before_what_measuring_one_raised() {
    let at = |state: &str| At {
        state: state.to_string(),
        condition: "tt".to_string(),
    };
    // An anode and a cathode that don't broadcast, which NumPy's
    // subtraction refused, at the first period.
    let mut periods = Dict::new();
    periods.insert(
        at("unbroadcast"),
        waveforms(vec![0.0, 1e-9], vec![0.1, 0.2], vec![0.0, 0.0, 0.0]),
    );
    let unbroadcast = worst("D1", "D1", &Dict::new(), &periods, &held_only).unwrap_err();
    assert!(matches!(
        &unbroadcast,
        Fault::Raised(r) if r.class == Class::ValueError && r.words.starts_with("operands could not be broadcast together")
    ));
    // A later period without the diode, which the Python found before it
    // measured the first: its error, not the first's.
    let mut volts = Dict::new();
    volts.insert("D2".to_string(), Source::Owned(Dict::new()));
    periods.insert(
        at("later"),
        VoltageWaveforms {
            times: vec![0.0],
            volts,
        },
    );
    let missing = worst("D1", "D1", &Dict::new(), &periods, &held_only).unwrap_err();
    assert!(matches!(missing, Fault::Reported(w) if w == "later at tt gives no voltages of D1"));
    // A later period whose waveforms are fetched, without the anode.
    let mut volts = Dict::new();
    volts.insert(
        "D1".to_string(),
        Source::At {
            reading: 0,
            device: 0,
        },
    );
    periods.insert(
        at("later"),
        VoltageWaveforms {
            times: vec![0.0],
            volts,
        },
    );
    let unfetched = worst("D1", "D1", &Dict::new(), &periods, &held_only).unwrap_err();
    assert!(matches!(unfetched, Fault::Raised(r) if r == Raised::key("a")));
}

#[test]
fn a_junction_without_figures() {
    let refused = figure(&VoltageFigures::default(), "core", "nmos").unwrap_err();
    assert!(matches!(
        refused,
        Fault::Reported(w) if w == "the voltage check's figures give no nmos of class core, \
            whose junction's forward bias holds a diode"
    ));
}
