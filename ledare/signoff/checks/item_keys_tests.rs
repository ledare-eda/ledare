// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `signoff_checks::item_keys` format/parse round-trips.

use signoff_checks::item_keys::{
    HOT_CARRIER_AGING_CRITICAL, HOT_CARRIER_BIDIRECTIONAL, HOT_CARRIER_DRAIN, HOT_CARRIER_FINDINGS,
    MOS_CAPACITORS_ITEM, RING_CONTACTS, RING_FINDINGS, RING_METAL, RING_ROOM, RING_SIDES,
    RING_WIDTH, RingItem, TAP_SUBSTRATE, TapRegionItem, VOLTAGE_CAUSES, VOLTAGE_QUANTITIES,
    VOLTAGE_SUPPLY, format_device_cut, format_expectation, format_group_rule,
    format_hot_carrier_item, format_net_layer, format_ring_metal, format_ring_side_finding,
    format_tap_n_well, format_voltage_item, format_voltage_node_cause, parse_ring_item,
    parse_tap_region_item, split_device_cut, split_expectation, split_group_rule,
    split_hot_carrier_item, split_net_layer, split_voltage_node_cause, split_voltage_quantity,
};

#[test]
fn net_layer_round_trip_and_rejections() {
    for (net, layer) in [("vdd", "m3"), ("X1/mid", "via1"), ("M1.d", "diff")] {
        let formatted = format_net_layer(net, layer);
        assert_eq!(split_net_layer(&formatted), Some((net, layer)));
    }
    for bad in ["vdd", ": m3", "vdd: ", " vdd: m3", "vdd: m 3", "vdd:m3"] {
        assert_eq!(split_net_layer(bad), None, "should reject {bad:?}");
    }
}

#[test]
fn device_cut_round_trip_and_rejections() {
    for (device, cut) in [("M1", "contact"), ("X1/M2", "via1")] {
        let formatted = format_device_cut(device, cut);
        assert_eq!(split_device_cut(&formatted), Some((device, cut)));
    }
    for bad in ["M1", ": contact", "M1: ", " M1: contact", "M1: via 1"] {
        assert_eq!(split_device_cut(bad), None, "should reject {bad:?}");
    }
}

#[test]
fn group_rule_round_trip_and_rejections() {
    for (group, rule) in [
        ("M1+M2", "end_dummies"),
        ("X1/M1+M2", "equal_coupling_per_unit"),
    ] {
        let formatted = format_group_rule(group, rule);
        assert_eq!(split_group_rule(&formatted), Some((group, rule)));
    }
    for bad in ["M1+M2", "M1+M2: ", "M1+M2:  end_dummies", "M1+M2: end "] {
        assert_eq!(split_group_rule(bad), None, "should reject {bad:?}");
    }
}

#[test]
fn expectation_round_trip_and_rejections() {
    let formatted = format_expectation("delay", "energy: peak");
    assert_eq!(
        split_expectation(&formatted),
        Some(("delay", "energy: peak"))
    );
    for bad in [
        "delay",
        ": energy",
        "delay test: energy",
        "a:b: energy",
        "delay: ",
        "delay:  energy",
    ] {
        assert_eq!(split_expectation(bad), None, "should reject {bad:?}");
    }
}

#[test]
fn voltages_round_trip_and_rejections() {
    assert!(VOLTAGE_QUANTITIES.contains(&"V_AC"));
    assert!(VOLTAGE_QUANTITIES.contains(&VOLTAGE_SUPPLY));
    for quantity in VOLTAGE_QUANTITIES {
        let item = format_voltage_item("M3", quantity);
        assert_eq!(split_voltage_quantity(&item), Some(("M3", *quantity)));
        assert_eq!(split_voltage_node_cause(&item), None);
    }
    for cause in VOLTAGE_CAUSES {
        let item = format_voltage_node_cause("X1/mid", cause);
        assert_eq!(split_voltage_node_cause(&item), Some(("X1/mid", cause)));
        assert_eq!(split_voltage_quantity(&item), None);
    }
    for bad in ["M3: V_BS", "M 3: V_GS", ": V_GS", "M3", "fn: forward bias"] {
        assert_eq!(split_voltage_quantity(bad), None, "quantity {bad:?}");
        assert_eq!(split_voltage_node_cause(bad), None, "cause {bad:?}");
    }
}

#[test]
fn hot_carriers_round_trip_and_rejections() {
    assert_eq!(
        HOT_CARRIER_FINDINGS,
        [
            HOT_CARRIER_DRAIN,
            HOT_CARRIER_BIDIRECTIONAL,
            HOT_CARRIER_AGING_CRITICAL
        ]
    );
    for finding in HOT_CARRIER_FINDINGS {
        let item = format_hot_carrier_item("X1/M3", finding);
        assert_eq!(split_hot_carrier_item(&item), Some(("X1/M3", finding)));
    }
    for bad in ["M3: V_GS", "M3: drain", "M3"] {
        assert_eq!(split_hot_carrier_item(bad), None, "should reject {bad:?}");
    }
}

#[test]
fn guard_rings_round_trip_and_rejections() {
    assert_eq!(RING_FINDINGS, [RING_CONTACTS, RING_ROOM, RING_WIDTH]);
    let metal = format_ring_metal("pair_ring");
    assert_eq!(metal, format!("pair_ring: {RING_METAL}"));
    assert_eq!(
        parse_ring_item(&metal),
        Some(RingItem::Metal { ring: "pair_ring" })
    );
    for side in RING_SIDES {
        for finding in RING_FINDINGS {
            let item = format_ring_side_finding("pair_ring", side, finding);
            assert_eq!(
                parse_ring_item(&item),
                Some(RingItem::SideFinding {
                    ring: "pair_ring",
                    side,
                    finding,
                })
            );
        }
    }
    for bad in [
        "pair_ring",
        "pair ring: metal",
        "pair:ring: metal",
        ": metal",
        "pair_ring: north contacts",
        "pair_ring: top metal",
        "pair_ring: top contacts extra",
    ] {
        assert_eq!(parse_ring_item(bad), None, "should reject {bad:?}");
    }
}

#[test]
fn tap_contacts_round_trip_and_ordinals() {
    assert_eq!(
        parse_tap_region_item(TAP_SUBSTRATE),
        Some(TapRegionItem::Substrate)
    );
    let simple = format_tap_n_well("X1/M7", None);
    assert_eq!(simple, "n-well of X1/M7");
    assert_eq!(
        parse_tap_region_item(&simple),
        Some(TapRegionItem::NWell {
            device: "X1/M7",
            ordinal: None,
        })
    );
    let numbered = format_tap_n_well("M7", Some((2, 2)));
    assert_eq!(numbered, "n-well of M7 (2 of 2)");
    assert_eq!(
        parse_tap_region_item(&numbered),
        Some(TapRegionItem::NWell {
            device: "M7",
            ordinal: Some((2, 2)),
        })
    );
    // Malformed ordinals are NOT stripped so reference validation rejects them.
    for bad_suffix in [
        "n-well of M7 (1 of 1)",
        "n-well of M7 (0 of 2)",
        "n-well of M7 (3 of 2)",
        "n-well of M7 (01 of 2)",
        "n-well of M7 (1 of 02)",
    ] {
        assert_eq!(
            parse_tap_region_item(bad_suffix),
            Some(TapRegionItem::NWell {
                device: bad_suffix.strip_prefix("n-well of ").unwrap(),
                ordinal: None,
            }),
            "malformed suffix should stay attached for {bad_suffix:?}"
        );
    }
    assert_eq!(parse_tap_region_item("M7"), None);
}

#[test]
fn mos_capacitors_constant() {
    assert_eq!(MOS_CAPACITORS_ITEM, "MOS capacitors");
}
