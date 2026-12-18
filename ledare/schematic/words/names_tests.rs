// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn names_and_nets_have_their_forms() {
    for name in ["a", "_a", "A1_b"] {
        assert!(is_name(name), "{name}");
    }
    for name in ["", "3a", "a.b", "a-b", "é", "a\n"] {
        assert!(!is_name(name), "{name:?}");
    }
    for net in ["a", "_a", "XC.outn", "bus[3]"] {
        assert!(is_net(net), "{net}");
    }
    for net in ["", "3a", ".a", "a-b", "a b", "a\n"] {
        assert!(!is_net(net), "{net:?}");
    }
}

#[test]
fn a_name_of_another_form_is_refused_in_the_hosts_words() {
    assert_eq!(Name::part("M1").map(String::from), Ok("M1".to_string()));
    assert_eq!(
        Name::part("3a").map_err(|refused| refused.to_string()),
        Err("`3a` is no part's name: a letter or `_`, then letters, digits and `_`".to_string())
    );
    assert_eq!(
        Name::port("a b").map_err(|refused| refused.to_string()),
        Err("`a b` is no port's name: a letter or `_`, then letters, digits and `_`".to_string())
    );
    assert_eq!(
        Name::port_group("bottom_plates").map(String::from),
        Ok("bottom_plates".to_string())
    );
    assert_eq!(
        Name::port_group("1bad").map_err(|refused| refused.to_string()),
        Err(
            "`1bad` is no port group's name: a letter or `_`, then letters, digits and `_`"
                .to_string()
        )
    );
    assert_eq!(
        Net::new("XC.outn").map(String::from),
        Ok("XC.outn".to_string())
    );
    assert_eq!(
        Net::new("1x").map_err(|refused| refused.to_string()),
        Err(
            "`1x` is no net's name: a letter or `_`, then letters, digits, `_`, `.`, `[` and `]`"
                .to_string()
        )
    );
}

#[test]
fn a_net_that_begins_with_an_extracted_devices_name_is_refused() {
    for net in ["x2", "X0", "x10", "X1.y", "x2.t0.n1", "x0.a"] {
        assert!(extracted_device_name(net).is_some(), "{net}");
    }
    for net in [
        "x", "xa", "x2a", "xx1", "XX1.mid", "mx", "a.x2", "x_2", "y2", "x01", "X00.y",
    ] {
        assert!(extracted_device_name(net).is_none(), "{net}");
    }
    assert_eq!(
        extracted_device_name("X1.y").as_deref(),
        Some(
            "begins with `X1`, a name that the extraction gives a device (X0, X1, ...): ngspice \
             would read the net's extracted nodes (`X1.y.t0`, ...) as nodes inside that device"
        )
    );
}
