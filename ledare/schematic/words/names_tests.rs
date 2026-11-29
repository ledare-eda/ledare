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
