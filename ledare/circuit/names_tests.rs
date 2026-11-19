use super::*;

#[test]
fn a_name_is_an_identifier() {
    for name in ["M1", "_x", "a_b_9", "Z"] {
        assert!(is_name(name), "{name:?}");
    }
    for name in ["", "1M", "M-1", "M.d", "d[3]", "M 1", "é", "M1é"] {
        assert!(!is_name(name), "{name:?}");
    }
}

#[test]
fn a_module_name_starts_with_a_letter() {
    assert!(is_module_name("inverter_0123abcd"));
    assert!(!is_module_name("_chain"));
    assert!(!is_module_name("9ota"));
    assert!(!is_module_name(""));
}

#[test]
fn a_net_name_may_hold_dots_and_brackets() {
    for name in ["M1.d", "d[3]", "_n", "a.b[0].c"] {
        assert!(is_net_name(name), "{name:?}");
    }
    for name in [".d", "[3]", "a-b", "", "a b"] {
        assert!(!is_net_name(name), "{name:?}");
    }
}

#[test]
fn the_end_is_also_before_a_final_newline() {
    // As Python's `$` matches.
    for check in [is_name, is_module_name, is_net_name] {
        assert!(check("M1\n"));
        assert!(!check("M1\n\n"));
        assert!(!check("M\n1"));
        assert!(!check("\n"));
        assert!(!check("M1\r\n"));
    }
}
