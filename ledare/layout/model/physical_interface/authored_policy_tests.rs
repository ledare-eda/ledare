// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

#[test]
fn check_private_port_optional_sites_validates_keys_duplicates_and_nonempty_default() {
    use crate::check_private_port_optional_sites;

    let sites = vec!["top".to_string(), "bot".to_string(), "probe".to_string()];

    // Valid subset leaving at least one site in default selection.
    assert!(check_private_port_optional_sites("vdd", 7u32, &sites, &["probe".into()]).is_empty());
    assert!(check_private_port_optional_sites("vdd", 7u32, &sites, &[]).is_empty());

    // Unknown site key is rejected naming available sites.
    let unknown = check_private_port_optional_sites("vdd", 7u32, &sites, &["ghost".into()]);
    assert_eq!(unknown.len(), 1);
    assert_eq!(unknown[0].0, 7u32);
    assert!(
        unknown[0].1.contains("ghost") && unknown[0].1.contains("top"),
        "{:?}",
        unknown[0]
    );

    // Duplicate site key is rejected.
    let dup =
        check_private_port_optional_sites("vdd", 7u32, &sites, &["probe".into(), "probe".into()]);
    assert_eq!(dup.len(), 1);
    assert!(dup[0].1.contains("more than once"), "{:?}", dup[0]);

    // Marking every site optional leaves an empty default selection and is rejected.
    let all_opt = check_private_port_optional_sites("vdd", 7u32, &sites, &sites);
    assert_eq!(all_opt.len(), 1);
    assert!(
        all_opt[0].1.contains("every site as optional")
            && all_opt[0].1.contains("at least one site"),
        "{:?}",
        all_opt[0]
    );
}
