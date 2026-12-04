// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

#[test]
fn cfg_test_module_may_name_pdks() {
    assert_eq!("sky130A", "sky130A");
    assert_eq!("GF180MCU", "GF180MCU");
}
