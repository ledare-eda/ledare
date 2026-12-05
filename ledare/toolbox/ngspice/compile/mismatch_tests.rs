// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `ledare/toolbox/ngspice/compile/mismatch.rs`: RFC 7693 BLAKE2b-64
//! vectors, Wichura AS 241 inverse normal symmetry/monotonicity/CDF accuracy,
//! Shewchuk `exact_sum` cancellation and half-to-even ties, float spelling edge
//! cases (`-0.0`, subnormals, exponent boundaries, `.6g`/`.12g` ties), and
//! `mismatch_test.py` properties.

use blake2::digest::consts::{U20, U32, U48, U64};
use blake2::digest::{FixedOutput, Update};
use blake2::{Blake2b, Blake2b256, Blake2b512, Blake2bMac, Digest};
use compile_rust_proto::ledare::sim as compile;
use python_format::format_general;

use crate::mismatch::{
    self, Dealer, Draw, Estimated, SIGN, Unit, blake2b_64, exact_sum, normal, normal_inv_cdf,
    round_12g, uniform, unit,
};

/// Independent high-accuracy standard normal CDF `Phi(z)` for testing
/// `normal_inv_cdf` across all three AS 241 regions.
///
/// Uses the exact power series of `erf(x)` for `|x| <= 1.5` and Lentz's
/// continued fraction for `erfc(x)` for `|x| > 1.5`, giving full binary64
/// accuracy without `1 - erf(x)` cancellation across the entire domain
/// including extreme tails (`|z| ~ 37`).
fn reference_normal_cdf(z: f64) -> f64 {
    let x = z.abs() * std::f64::consts::FRAC_1_SQRT_2;
    let tail = if x <= 1.5 {
        // erf(x) = (2 / sqrt(pi)) * exp(-x^2) * sum_{k>=0} (2x^2)^k / (2k+1)!! * x
        let x2 = x * x;
        let mut term = x;
        let mut sum = term;
        for k in 1..200 {
            term *= (2.0 * x2) / ((2 * k + 1) as f64);
            sum += term;
            if term <= sum * 1e-17 {
                break;
            }
        }
        let erf_x = 2.0 * std::f64::consts::FRAC_2_SQRT_PI * 0.5 * (-x2).exp() * sum;
        0.5 * (1.0 - erf_x)
    } else {
        // erfc(x) = (exp(-x^2) / sqrt(pi)) * (1 / (x + (1/2) / (x + (2/2) / ...)))
        // evaluated via modified Lentz's algorithm for continued fractions.
        let tiny = 1e-300;
        let mut f = x;
        let mut c = f;
        let mut d = 0.0;
        for n in 1..400 {
            let a_n = 0.5 * (n as f64);
            d = x + a_n * d;
            if d == 0.0 {
                d = tiny;
            }
            c = x + a_n / c;
            if c == 0.0 {
                c = tiny;
            }
            d = 1.0 / d;
            let delta = c * d;
            f *= delta;
            if (delta - 1.0).abs() < 1e-16 {
                break;
            }
        }
        let inv_sqrt_pi = 0.5 * std::f64::consts::FRAC_2_SQRT_PI;
        0.5 * (-x * x).exp() * inv_sqrt_pi / f
    };
    if z < 0.0 { tail } else { 1.0 - tail }
}

/// RFC 7693 Appendix E deterministic pseudo-random byte generator (`selftest_seq`).
fn rfc7693_selftest_seq(len: usize, seed: u32) -> Vec<u8> {
    let mut a = 0xDEAD_4BAD_u32.wrapping_mul(seed);
    let mut b = 1u32;
    let mut out = Vec::with_capacity(len);
    for _ in 0..len {
        let t = a.wrapping_add(b);
        a = b;
        b = t;
        out.push((t >> 24) as u8);
    }
    out
}

#[test]
fn blake2b_matches_rfc_7693_appendix_a_appendix_e_and_64bit_vectors() {
    // RFC 7693 Appendix A: BLAKE2b-512("abc").
    let appendix_a: [u8; 64] = Blake2b512::digest(b"abc").into();
    assert_eq!(
        appendix_a,
        [
            0xba, 0x80, 0xa5, 0x3f, 0x98, 0x1c, 0x4d, 0x0d, 0x6a, 0x27, 0x97, 0xb6, 0x9f, 0x12,
            0xf6, 0xe9, 0x4c, 0x21, 0x2f, 0x14, 0x68, 0x5a, 0xc4, 0xb7, 0x4b, 0x12, 0xbb, 0x6f,
            0xdb, 0xff, 0xa2, 0xd1, 0x7d, 0x87, 0xc5, 0x39, 0x2a, 0xab, 0x79, 0x2d, 0xc2, 0x52,
            0xd5, 0xde, 0x45, 0x33, 0xcc, 0x95, 0x18, 0xd3, 0x8a, 0xa8, 0xdb, 0xf1, 0x92, 0x5a,
            0xb9, 0x23, 0x86, 0xed, 0xd4, 0x00, 0x99, 0x23,
        ]
    );

    // RFC 7693 Appendix E: full BLAKE2b self-test across output lengths
    // (20, 32, 48, 64) and input lengths (0, 3, 128, 129, 255, 1024), both
    // unkeyed and keyed.
    const IN_LENS: [usize; 6] = [0, 3, 128, 129, 255, 1024];
    let mut grand = Blake2b256::new();
    macro_rules! run_outlen {
        ($u:ty, $outlen:expr) => {
            for inlen in IN_LENS {
                let data = rfc7693_selftest_seq(inlen, inlen as u32);
                let unkeyed = Blake2b::<$u>::digest(&data);
                Digest::update(&mut grand, unkeyed.as_slice());

                let key = rfc7693_selftest_seq($outlen, $outlen as u32);
                let mut mac =
                    Blake2bMac::<$u>::new_with_salt_and_personal(Some(&key), &[], &[]).unwrap();
                Update::update(&mut mac, &data);
                let keyed = mac.finalize_fixed();
                Digest::update(&mut grand, keyed.as_slice());
            }
        };
    }
    run_outlen!(U20, 20);
    run_outlen!(U32, 32);
    run_outlen!(U48, 48);
    run_outlen!(U64, 64);
    let selftest: [u8; 32] = grand.finalize().into();
    assert_eq!(
        selftest,
        [
            0xc2, 0x3a, 0x78, 0x00, 0xd9, 0x81, 0x23, 0xbd, 0x10, 0xf5, 0x06, 0xc6, 0x1e, 0x29,
            0xda, 0x56, 0x03, 0xd7, 0x63, 0xb8, 0xbb, 0xad, 0x2e, 0x73, 0x7f, 0x5e, 0x76, 0x5a,
            0x7b, 0xcc, 0xd4, 0x75,
        ]
    );

    // 8-byte (64-bit) BLAKE2b digests used by `mismatch::uniform`.
    assert_eq!(
        blake2b_64(b""),
        [0xe4, 0xa6, 0xa0, 0x57, 0x74, 0x79, 0xb2, 0xb4]
    );
    assert_eq!(
        blake2b_64(b"abc"),
        [0xd8, 0xbb, 0x14, 0xd8, 0x33, 0xd5, 0x95, 0x59]
    );
    // Multi-block input (> 128-byte BLAKE2b block size).
    assert_eq!(
        blake2b_64(&[b'A'; 200]),
        [0x92, 0x62, 0xf6, 0x3d, 0x18, 0xef, 0x7d, 0xde]
    );
    assert_eq!(
        blake2b_64(b"7\0DUT/X1/M1#3:vth0"),
        [0x8a, 0x2d, 0x9f, 0x48, 0x8e, 0x91, 0x5c, 0xb2]
    );

    // Uniform extraction matches Python `(int.from_bytes(digest, "big") >> 12 + 0.5) / 2**52` to the bit.
    assert_eq!(
        uniform(7, "DUT/X1/M1#3:vth0").to_bits(),
        0.5397586395398027_f64.to_bits()
    );
}

#[test]
fn uniform_extremes_stay_strictly_inside_open_unit_interval() {
    let scale = (1u64 << 52) as f64;
    let bottom = 0.5 / scale;
    let top = (((1u64 << 52) - 1) as f64 + 0.5) / scale;
    assert!(bottom > 0.0);
    assert!(top < 1.0);
    let lo = normal_inv_cdf(bottom).unwrap();
    let hi = normal_inv_cdf(top).unwrap();
    assert!(lo.is_finite() && lo < -8.0);
    assert!(hi.is_finite() && hi > 8.0);
    assert_eq!(lo.to_bits(), (-hi).to_bits());
}

#[test]
fn normal_inv_cdf_symmetry_monotonicity_cdf_accuracy_and_domain_refusals() {
    // Domain refusals.
    for bad in [
        0.0,
        -0.0,
        1.0,
        -0.1,
        1.1,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ] {
        assert!(normal_inv_cdf(bad).is_err(), "expected err for {bad:?}");
    }

    // Center point is exact 0.0.
    assert_eq!(normal_inv_cdf(0.5).unwrap(), 0.0);

    // Dense grid spanning all three Wichura AS 241 regions:
    // - extreme lower tail (p < exp(-25) ~ 1.39e-11),
    // - intermediate lower tail (exp(-25) <= p < 0.075),
    // - central region (0.075 <= p <= 0.925),
    // - intermediate and extreme upper tails.
    let lower_probs = [
        1e-300,
        1e-200,
        1e-100,
        1e-50,
        1e-25,
        0.5 / ((1u64 << 52) as f64), // lowest 52-bit half-step (~1.11e-16)
        1e-15,
        1e-12,
        1.3e-11, // just below exp(-25) (Region 3)
        1.4e-11, // just above exp(-25) (Region 2)
        1e-10,
        1e-8,
        1e-6,
        1e-4,
        1e-3,
        0.01,
        0.05,
        0.074999999999, // just inside Region 2
        0.075,          // boundary into Region 1
        0.1,
        0.15865525393145707, // Phi(-1)
        0.25,
        0.4,
        0.499,
    ];

    // Strict monotonicity across all lower probabilities and their upper mirrors.
    let mut all_probs: Vec<f64> = lower_probs.to_vec();
    all_probs.push(0.5);
    for &p in lower_probs.iter().rev() {
        let mirror = 1.0 - p;
        if mirror < 1.0 && mirror > 0.5 {
            all_probs.push(mirror);
        }
    }
    let mut prev_z = f64::NEG_INFINITY;
    for &p in &all_probs {
        let z = normal_inv_cdf(p).unwrap();
        assert!(z.is_finite(), "non-finite inv_cdf({p})");
        assert!(z > prev_z, "not monotonic at p={p}: {z} <= {prev_z}");
        prev_z = z;
    }

    // Exact odd symmetry whenever `1.0 - p` is exact (`p` dyadic or cleanly representable).
    for k in 1..52 {
        let p = 2.0_f64.powi(-k);
        if p < 0.5 && (1.0 - p) + p == 1.0 {
            let lo = normal_inv_cdf(p).unwrap();
            let hi = normal_inv_cdf(1.0 - p).unwrap();
            assert_eq!(lo.to_bits(), (-hi).to_bits(), "symmetry failed at 2^-{k}");
        }
    }

    // CDF round-trip accuracy across all three regions (down to 1e-100 where
    // exp(-z^2/2) stays well above subnormal underflow).
    for &p in &lower_probs {
        if p < 1e-100 {
            continue;
        }
        let z = normal_inv_cdf(p).unwrap();
        let got_p = reference_normal_cdf(z);
        let rel_err = (got_p - p).abs() / p;
        assert!(
            rel_err < 1e-13,
            "CDF round-trip failed at p={p:e}: z={z:.17}, got_p={got_p:e}, rel_err={rel_err:e}"
        );
    }
    // Check known quantiles: Phi(-1), Phi(0), Phi(1), Phi(1.959963984540054).
    assert!((normal_inv_cdf(0.15865525393145707).unwrap() + 1.0).abs() < 1e-15);
    assert!((normal_inv_cdf(0.8413447460685429).unwrap() - 1.0).abs() < 1e-15);
    assert!((normal_inv_cdf(0.975).unwrap() - 1.959963984540054).abs() < 1e-14);
}

#[test]
fn exact_sum_handles_cancellation_ill_conditioned_vectors_and_half_to_even_ties() {
    // Signed zeros and empty slice match Python `math.fsum` (+0.0).
    assert_eq!(exact_sum(&[]).unwrap().to_bits(), 0.0_f64.to_bits());
    assert_eq!(exact_sum(&[0.0]).unwrap().to_bits(), 0.0_f64.to_bits());
    assert_eq!(exact_sum(&[-0.0]).unwrap().to_bits(), 0.0_f64.to_bits());
    assert_eq!(
        exact_sum(&[-0.0, -0.0]).unwrap().to_bits(),
        0.0_f64.to_bits()
    );
    assert_eq!(
        exact_sum(&[-0.0, 0.0]).unwrap().to_bits(),
        0.0_f64.to_bits()
    );
    assert_eq!(
        exact_sum(&[1.0, -1.0]).unwrap().to_bits(),
        0.0_f64.to_bits()
    );
    // Intermediate and final finite overflow -> Err.
    let max_half_ulp = 0.5 * (f64::MAX - f64::MAX.next_down());
    for overflowing in [
        vec![f64::MAX, f64::MAX, -f64::MAX],
        vec![f64::MAX, f64::MAX],
        vec![-f64::MAX, -f64::MAX],
        vec![f64::MAX, max_half_ulp],
        vec![f64::MAX, max_half_ulp / 2.0, max_half_ulp / 2.0],
    ] {
        let err = exact_sum(&overflowing).unwrap_err();
        assert!(
            err.contains("overflow"),
            "expected overflow error for {overflowing:?}, got {err:?}"
        );
    }
    // Any non-finite input (NaN, +inf, -inf), alone or mixed with finite or
    // other non-finite values in any order -> Err.
    for non_finite in [
        vec![f64::NAN],
        vec![f64::INFINITY],
        vec![f64::NEG_INFINITY],
        vec![f64::NAN, 1.0],
        vec![1.0, f64::NAN],
        vec![f64::INFINITY, 1.0],
        vec![1.0, f64::INFINITY],
        vec![f64::NEG_INFINITY, 1.0],
        vec![1.0, f64::NEG_INFINITY],
        vec![f64::MAX, f64::INFINITY, f64::MAX],
        vec![f64::INFINITY, f64::MAX, f64::MAX],
        vec![f64::MAX, f64::MAX, f64::INFINITY],
        vec![f64::MAX, f64::NAN, f64::MAX],
        vec![f64::NAN, f64::MAX, f64::MAX],
        vec![f64::MAX, f64::MAX, f64::NAN],
        vec![f64::MAX, -f64::MAX, f64::INFINITY],
        vec![f64::INFINITY, f64::MAX, -f64::MAX],
        vec![f64::INFINITY, f64::NEG_INFINITY],
        vec![f64::NEG_INFINITY, f64::INFINITY],
        vec![f64::NAN, f64::INFINITY],
        vec![f64::INFINITY, f64::NAN],
        vec![f64::NAN, f64::NEG_INFINITY],
        vec![f64::NEG_INFINITY, f64::NAN],
        vec![f64::NAN, f64::INFINITY, f64::NEG_INFINITY],
        vec![f64::INFINITY, f64::NEG_INFINITY, f64::NAN],
        vec![f64::NEG_INFINITY, f64::NAN, f64::INFINITY],
        vec![f64::INFINITY, f64::NEG_INFINITY, f64::MAX, f64::MAX],
        vec![f64::MAX, f64::MAX, f64::INFINITY, f64::NEG_INFINITY],
    ] {
        let err = exact_sum(&non_finite).unwrap_err();
        assert!(
            err.contains("non-finite"),
            "expected non-finite error for {non_finite:?}, got {err:?}"
        );
    }

    // Catastrophic cancellation and exact decimal accumulation.
    assert_eq!(
        exact_sum(&[1e100, 1.0, -1e100, 1e-100, 1e50, -1e50]).unwrap(),
        1.0
    );
    assert_eq!(exact_sum(&[0.1; 10]).unwrap(), 1.0);
    assert_eq!(exact_sum(&[1e16, 1.0, -1e16]).unwrap(), 1.0);
    assert_eq!(
        exact_sum(&[1.0, 1e100, 1.0, -1e100, 1e-100, 1e50, -1e-100, -1e50]).unwrap(),
        2.0
    );

    // Exact half-ULP ties at 1.0 (even LSB: ulp+ = 2^-52, ulp- = 2^-53).
    let half_up = 2.0_f64.powi(-53);
    let ulp_up = 2.0_f64.powi(-52);
    let tiny = 2.0_f64.powi(-107);

    // Exact tie on even 1.0 -> stays 1.0.
    assert_eq!(exact_sum(&[1.0, half_up]).unwrap(), 1.0);
    // Tie + positive tail -> rounds up to 1.0 + 2^-52.
    assert_eq!(exact_sum(&[1.0, half_up, tiny]).unwrap(), 1.0 + ulp_up);
    assert_eq!(exact_sum(&[tiny, 1.0, half_up]).unwrap(), 1.0 + ulp_up);
    // Tie + negative tail -> stays 1.0.
    assert_eq!(exact_sum(&[1.0, half_up, -tiny]).unwrap(), 1.0);

    // Exact tie on odd (1.0 + 2^-52): rounds up to even (1.0 + 2*2^-52).
    let odd = 1.0 + ulp_up;
    assert_eq!(exact_sum(&[odd, half_up]).unwrap(), 1.0 + 2.0 * ulp_up);
    // Just below midpoint on odd -> stays at odd.
    assert_eq!(exact_sum(&[odd, half_up, -tiny]).unwrap(), odd);
    // Just above midpoint on odd -> rounds up to even.
    assert_eq!(
        exact_sum(&[odd, half_up, tiny]).unwrap(),
        1.0 + 2.0 * ulp_up
    );

    // Power-of-two negative boundary: ulp below 1.0 is 2^-53, half-ulp is 2^-54.
    let half_down = -2.0_f64.powi(-54);
    let ulp_down = -2.0_f64.powi(-53);
    let tiny_down = 2.0_f64.powi(-108);
    // Exact tie below power-of-two 1.0 -> even 1.0 wins.
    assert_eq!(exact_sum(&[1.0, half_down]).unwrap(), 1.0);
    // Pushed further negative -> rounds down to 1.0 - 2^-53.
    assert_eq!(
        exact_sum(&[1.0, half_down, -tiny_down]).unwrap(),
        1.0 + ulp_down
    );
    // Pushed back toward 1.0 -> stays 1.0.
    assert_eq!(exact_sum(&[1.0, half_down, tiny_down]).unwrap(), 1.0);

    // Subnormal accumulation: 1000 * min_subnormal is exact.
    let min_sub = f64::from_bits(1);
    let subnormals = vec![min_sub; 1000];
    assert_eq!(exact_sum(&subnormals).unwrap(), 1000.0 * min_sub);

    // Permutation invariance across an ill-conditioned vector.
    let base = [
        1e30, -1e30, 1e15, -1e15, 1.0, half_up, tiny, -0.5, 0.5, -1e-16, 1e-16,
    ];
    let want = exact_sum(&base).unwrap();
    assert_eq!(want, 1.0 + ulp_up);
    let mut rev = base;
    rev.reverse();
    assert_eq!(exact_sum(&rev).unwrap(), want);
    for rot in 1..base.len() {
        let mut rotated = base;
        rotated.rotate_left(rot);
        assert_eq!(exact_sum(&rotated).unwrap(), want, "rotation {rot}");
    }
}

#[test]
fn mismatch_test_py_properties_and_float_spelling_edge_cases() {
    assert_eq!(SIGN, "ledare_sign");

    // `unit` formatting and determinism / sensitivity to seed and identity.
    let id = unit("DUT/X1/M1", 3, "vth0");
    assert_eq!(id, "DUT/X1/M1#3:vth0");
    let v = normal(7, &id);
    assert_eq!(v, normal(7, &id));
    assert_ne!(v, normal(8, &id));
    assert_ne!(v, normal(7, "DUT/X1/M1#2:vth0"));

    // Standard normal distribution check over 4,000 seeds (mean ~ 0, sigma ~ 1).
    let samples: Vec<f64> = (1..=4000).map(|s| normal(s, "M1#0:vth0")).collect();
    let mean = exact_sum(&samples).unwrap() / (samples.len() as f64);
    let var = exact_sum(
        &samples
            .iter()
            .map(|&x| (x - mean) * (x - mean))
            .collect::<Vec<_>>(),
    )
    .unwrap()
        / ((samples.len() - 1) as f64);
    let std_dev = var.sqrt();
    assert!(mean.abs() < 0.06, "mean out of 4-sigma band: {mean}");
    assert!(
        (std_dev - 1.0).abs() < 0.05,
        "sigma out of 4-sigma band: {std_dev}"
    );

    // Multi-unit Draw: sum over sqrt(n), rounded to 12 significant digits, still ~ N(0, 1).
    let units: Vec<String> = (0..4).map(|i| unit("M1", i, "vth0")).collect();
    let draw = Draw {
        parameter: "ledare_mm_0".into(),
        units: units.clone(),
    };
    let expected = units.iter().map(|u| normal(5, u)).sum::<f64>() / 2.0;
    let val5 = draw.value(5);
    assert!((val5 - expected).abs() <= 1e-11 * expected.abs().max(1.0));
    assert_eq!(val5, format_general(val5, 12).parse::<f64>().unwrap());

    let draw_samples: Vec<f64> = (1..=2000).map(|s| draw.value(s)).collect();
    let d_mean = exact_sum(&draw_samples).unwrap() / (draw_samples.len() as f64);
    let d_var = exact_sum(
        &draw_samples
            .iter()
            .map(|&x| (x - d_mean) * (x - d_mean))
            .collect::<Vec<_>>(),
    )
    .unwrap()
        / ((draw_samples.len() - 1) as f64);
    assert!(
        (d_var.sqrt() - 1.0).abs() < 0.06,
        "4-unit draw sigma out of range: {}",
        d_var.sqrt()
    );

    // Dealer numbering, `.6g` formatting, empty-units refusal, and proto conversion.
    let mut dealer = Dealer::default();
    assert_eq!(
        dealer.deal(vec!["M1#0:vth0".into()], None).unwrap(),
        "{ledare_sign*ledare_mm_0}"
    );
    assert_eq!(
        dealer.deal(vec!["M2#0:vth0".into()], None).unwrap(),
        "{ledare_sign*ledare_mm_1}"
    );
    assert_eq!(
        dealer
            .deal(vec!["R1#0:r_rsh0".into()], Some(3.47e-08))
            .unwrap(),
        "{ledare_sign*3.47e-08*ledare_mm_2}"
    );
    assert_eq!(
        dealer
            .draws
            .iter()
            .map(|d| d.parameter.as_str())
            .collect::<Vec<_>>(),
        vec!["ledare_mm_0", "ledare_mm_1", "ledare_mm_2"]
    );
    assert_eq!(
        dealer.deal(Vec::new(), None).unwrap_err(),
        "a draw needs at least one unit"
    );

    // Float spelling edge cases for `.6g` in `Dealer::deal` and `.12g` in `round_12g`:
    // `-0.0`, subnormals, exponent boundaries (`1e-5`/`1e-4`/`1e5`/`1e6`/`1e12`), and ties.
    let mut edge_dealer = Dealer::default();
    for (scale, want_scale) in [
        (0.0, "0"),
        (-0.0, "-0"),
        (1e-5, "1e-05"),
        (1e-4, "0.0001"),
        (1e5, "100000"),
        (1e6, "1e+06"),
        (999999.5, "1e+06"), // exact half-to-even tie crossing exponent 6
        (0.125, "0.125"),
        (f64::from_bits(1), "4.94066e-324"), // smallest positive subnormal at .6g
    ] {
        let idx = edge_dealer.draws.len();
        let expr = edge_dealer
            .deal(vec![format!("R{idx}#0:r")], Some(scale))
            .unwrap();
        assert_eq!(
            expr,
            format!("{{ledare_sign*{want_scale}*ledare_mm_{idx}}}"),
            "scale={scale:?}"
        );
    }

    // `.12g` rounding edge cases (`round_12g`): signed zero, subnormal,
    // boundaries, and exact decimal half-to-even ties at the 12th digit.
    assert_eq!(round_12g(0.0).to_bits(), 0.0_f64.to_bits());
    assert_eq!(round_12g(-0.0).to_bits(), (-0.0_f64).to_bits());
    assert_eq!(round_12g(f64::from_bits(1)), 5e-324);
    assert_eq!(round_12g(1e-5), 1e-5);
    assert_eq!(round_12g(1e-4), 1e-4);
    assert_eq!(round_12g(1e12), 1e12);
    // Exact decimal midpoint ties (`.5` in the 13th significant digit):
    assert_eq!(round_12g(123_456_789_012.5), 123_456_789_012.0);
    assert_eq!(round_12g(123_456_789_013.5), 123_456_789_014.0);
    assert_eq!(round_12g(-123_456_789_012.5), -123_456_789_012.0);
    assert_eq!(round_12g(-123_456_789_013.5), -123_456_789_014.0);
    assert_eq!(round_12g(100_000_000_000.5), 100_000_000_000.0);
    assert_eq!(round_12g(100_000_000_001.5), 100_000_000_002.0);
    assert_eq!(round_12g(999_999_999_999.5), 1e12);
    assert_eq!(format_general(999_999_999_999.5, 12), "1e+12");

    // Proto helpers `Estimated::from_proto` and `Unit::from_proto`.
    let est = Estimated::from_proto(&compile::Estimate {
        name: "estimated_resistor_mismatch".into(),
        cell: "ppolyf_u_1k".into(),
        parameter: "r_rsh0".into(),
        parallel: "m".into(),
        scale: Some(3.47e-08),
        ..Default::default()
    });
    assert_eq!(est.name, "estimated_resistor_mismatch");
    assert_eq!(est.scale, Some(3.47e-08));

    let u = Unit::from_proto(&compile::Unit {
        instance: "X4".into(),
        device: "X1/M1".into(),
        index: 2,
        cell: "nfet_03v3".into(),
        ..Default::default()
    });
    assert_eq!(
        u,
        Unit {
            instance: "X4".into(),
            device: "X1/M1".into(),
            index: 2,
            cell: "nfet_03v3".into(),
        }
    );

    // Sanity check `mismatch::normal` is finite for a range of identities.
    assert!(mismatch::normal(1, "DUT/M1#0:vth0").is_finite());
}
