use super::*;

fn pins(word: &DeviceWord) -> Vec<proto::Pin> {
    word.pins
        .iter()
        .map(|pin| proto::Pin {
            pin: pin.to_string(),
            net: "n".to_string(),
            ..Default::default()
        })
        .collect()
}

#[test]
fn each_kind_is_its_words() {
    for word in &DEVICE_WORDS {
        assert_eq!(DeviceWord::of(word.kind), Some(word));
        assert_eq!(DeviceWord::named(word.word), Some(word));
    }
    assert_eq!(DeviceWord::of(device::Kind::KIND_UNSPECIFIED), None);
    assert_eq!(DeviceWord::named("mosfet"), None);
}

#[test]
fn a_mosfet_alone_takes_its_size_as_one() {
    for word in &DEVICE_WORDS {
        let mosfet = matches!(word.kind, device::Kind::NMOS | device::Kind::PMOS);
        assert_eq!(word.by_size == [SIZE], mosfet, "{}", word.word);
        assert_eq!(word.by_size.is_empty(), !mosfet, "{}", word.word);
    }
    let keywords: Vec<&str> = NMOS.sizes.iter().map(|s| s.size.keyword()).collect();
    assert_eq!(keywords, Size::ALL.map(Size::keyword));
}

#[test]
fn a_size_left_out_is_its_default() {
    let made = |word: &DeviceWord, sizes: Sizes| {
        word.device("class".to_string(), pins(word), sizes)
            .expect("a device")
    };
    let given = Sizes {
        width_nm: Some(1000),
        length_nm: Some(180),
        ..Default::default()
    };
    let nmos = made(&NMOS, given);
    assert_eq!(nmos.kind.as_known(), Some(device::Kind::NMOS));
    assert_eq!(nmos.device_class, "class");
    assert_eq!(
        (nmos.width_nm, nmos.length_nm, nmos.fingers, nmos.multiplier),
        (Some(1000), 180, Some(1), Some(1))
    );
    let resistor = made(&RESISTOR, given);
    assert_eq!(
        (
            resistor.width_nm,
            resistor.length_nm,
            resistor.fingers,
            resistor.multiplier
        ),
        (Some(1000), 180, None, Some(1))
    );
    let resistor = made(
        &RESISTOR,
        Sizes {
            width_nm: None,
            ..given
        },
    );
    assert_eq!(resistor.width_nm, None, "its class's own");
    // A size that the kind doesn't take stays unset.
    let diode = made(
        &DIODE,
        Sizes {
            fingers: Some(2),
            multiplier: Some(3),
            ..given
        },
    );
    assert_eq!((diode.fingers, diode.multiplier), (None, None));
    assert_eq!(diode.pins.len(), 2);
}

#[test]
fn a_device_refuses_a_size_left_out_and_a_count_past_32_bits() {
    let refused = |word: &DeviceWord, sizes: Sizes| {
        word.device("class".to_string(), pins(word), sizes)
            .expect_err("refused")
            .to_string()
    };
    assert_eq!(
        refused(
            &CAPACITOR,
            Sizes {
                length_nm: Some(1),
                ..Default::default()
            }
        ),
        "`capacitor` takes `w = `, which is left out"
    );
    assert_eq!(
        refused(
            &NMOS,
            Sizes {
                width_nm: Some(1),
                length_nm: Some(1),
                multiplier: Some(1 << 31),
                ..Default::default()
            }
        ),
        "`multiplier` is 2147483648, beyond the 32 bits that a circuit holds"
    );
}

#[test]
fn a_mosfet_size_is_its_four_sizes() {
    let read = MosfetSize::read(|size| match size {
        Size::Width => Some(2000),
        Size::Length => Some(500),
        Size::Fingers => Some(2),
        Size::Multiplier => Some(3),
    })
    .expect("a size");
    assert_eq!(
        read.sizes(),
        Sizes {
            width_nm: Some(2000),
            length_nm: Some(500),
            fingers: Some(2),
            multiplier: Some(3),
        }
    );
    // The first field unset, in the order of the four.
    let unset = MosfetSize::read(|size| match size {
        Size::Width | Size::Fingers => Some(1),
        Size::Length | Size::Multiplier => None,
    });
    assert_eq!(unset, Err(Unset(Size::Length)));
    assert_eq!(
        unset.map_err(|unset| unset.to_string()),
        Err("`size.l` is unset".to_string())
    );
}
