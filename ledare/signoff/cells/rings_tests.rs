// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The guard rings' rules read of gf180mcuD's descriptor: how many contacts
//! fit in a region, as `primitives::cuts` counts them, and a region whose
//! arithmetic would pass 64 bits refused as an overflow (commit 4eb6293ae).

use buffa::Message;
use pdk_rust_proto::ledare::Pdk;

use super::*;

/// gf180mcuD's descriptor, as the build compiled it.
fn descriptor() -> Pdk {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    Pdk::decode_from_slice(&bytes).expect("the descriptor decodes")
}

/// gf180mcuD's rules.
fn gf180() -> Tech {
    Tech::new(descriptor()).expect("its rules")
}

/// A ring's side whose ends hold in 64 bits and whose width doesn't: refused
/// as an overflow, where the primitive's arithmetic panicked; and one whose
/// contacts' last edge would pass them. A side that holds counts its
/// contacts as the primitive does.
#[test]
fn a_side_wider_than_64_bits_is_refused_as_an_overflow() {
    let tech = gf180();
    let wide = Rect::new(-(1 << 62) - 100_000, 0, (1 << 62) + 100_000, 500);
    assert_eq!(fit(&tech, &wide, None), Err(Failure::Overflow));
    assert_eq!(fit(&tech, &wide, Some(280)), Err(Failure::Overflow));
    let edge = Rect::new(i64::MAX - 100, 0, i64::MAX, 500);
    assert_eq!(fit(&tech, &edge, None), Err(Failure::Overflow));
    let held = Rect::new(0, 0, 5000, 500);
    let cuts = primitives::cuts(&tech, "contact", &held, "", None).expect("the cuts");
    assert_eq!(fit(&tech, &held, None), Ok(cuts.len() as i128));
    assert!(cuts.len() > 1);
}

/// A pitch below 0, of contacts 1,000 nm square 1,001 nm apart less, on a
/// grid of 1 nm: the first contact of a region 1 nm wide at `i64::MAX` -
/// 200 has the highest edge, past 64 bits, which the last's doesn't show;
/// refused as an overflow, where the primitive panicked (commit 4eb6293ae).
#[test]
fn a_negative_pitch_s_first_contact_past_64_bits_is_refused() {
    let mut pdk = descriptor();
    pdk.grid_nm = 1;
    for cut in &mut pdk.layout.get_or_insert_default().cuts {
        if cut.name == "contact" {
            cut.size_nm = 1000;
            cut.space_nm = -1001;
            cut.array_space_nm = 0;
        }
    }
    let tech = Tech::new(pdk).expect("its rules");
    let region = Rect::new(i64::MAX - 200, 0, i64::MAX - 199, 1000);
    assert_eq!(fit(&tech, &region, None), Err(Failure::Overflow));
    assert_eq!(fit(&tech, &region, Some(-1001)), Err(Failure::Overflow));
    let held = Rect::new(0, 0, 1, 1000);
    let cuts = primitives::cuts(&tech, "contact", &held, "", None).expect("the cuts");
    assert_eq!(fit(&tech, &held, None), Ok(cuts.len() as i128));
}
