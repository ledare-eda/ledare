//! The voltage check's Rust, of what voltages_test.py, which holds the
//! check through its extension, can't reach: a period's time past its
//! figure in NumPy's order, and a negative zero as upb writes it. NumPy's
//! errors in its words and the devices' walk are devices_tests.rs's.

use super::*;

#[test]
fn a_time_past_its_figure() {
    let times = [0.0, 1e-9, 2e-9];
    assert_eq!(time_past(&times, &[-1.0, 1.0, -1.0]).ok(), Some(1e-9));
    assert_eq!(time_past(&times, &[1.0, 1.0, 0.0]).ok(), Some(2e-9));
    assert_eq!(time_past(&times, &[0.0, -1.0, 0.0]).ok(), Some(0.0));
    assert_eq!(time_past(&[], &[]).ok(), Some(0.0));
}

#[test]
fn a_negative_zero_written_as_protobufs_python_writes_it() {
    // A proto3 double that is -0.0 is written, as upb writes it, its
    // bits not 0 (voltages_test.py holds Python's bytes to the same).
    use buffa::Message;
    let found = VoltageFinding {
        volts: -0.0,
        ..Default::default()
    };
    let mut expected = vec![0x31];
    expected.extend((-0.0f64).to_le_bytes());
    assert_eq!(found.encode_to_vec(), expected);
    assert!(VoltageFinding::default().encode_to_vec().is_empty());
}
