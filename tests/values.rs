//! Areas, EICs and code lists.
#![allow(clippy::arithmetic_side_effects, clippy::unwrap_used)]

use entsoe::{Area, BusinessType, Code, DocumentType, Eic, PsrType};

#[test]
fn every_area_parses_by_code_and_eic() {
    for a in Area::all() {
        assert_eq!(a.code().parse::<Area>().unwrap(), *a);
        assert_eq!(a.eic().as_str().parse::<Area>().unwrap(), *a, "{a}");
        assert_eq!(Area::from_eic(a.eic()), Some(*a));
        assert!(a.eic().has_valid_check_char(), "{a} {}", a.eic());
        assert!(!a.name().is_empty());
    }
    assert_eq!("de-lu".parse::<Area>().unwrap(), Area::DE_LU);
    assert!("XX".parse::<Area>().is_err());
    assert!(Area::DE_AT_LU.valid_until().is_some());
    assert_eq!(Area::NO2.name(), "Norway NO2");
}

#[test]
fn eic_shape_and_check_character() {
    let e: Eic = "10YFR-RTE------C".parse().unwrap();
    assert!(e.has_valid_check_char());
    let wrong: Eic = "10YFR-RTE------D".parse().unwrap();
    assert!(!wrong.has_valid_check_char(), "reported, not enforced");
    for bad in ["", "10YFR-RTE------", "10YFR-RTE------CC", "10yfr-rte------c", "10YFR_RTE------C"] {
        assert!(bad.parse::<Eic>().is_err(), "{bad}");
    }
    assert_eq!(format!("{:?}", Area::FR.eic()), "Eic(10YFR-RTE------C, FR)");
    // Area, party and the German control areas (the vectors other EIC implementations use).
    for good in [
        "10YDE-EON------1",
        "10YDE-RWENET---I",
        "10YDE-VE-------2",
        "10YDE-ENBW-----N",
        "10Y1001A1001A82H",
        "11XSUEDWESTSTRO8",
        "11XENERGIE2----H",
        "11XENAGISME----J",
        "0000000000000000",
    ] {
        assert!(good.parse::<Eic>().unwrap().has_valid_check_char(), "{good}");
    }
    // A prefix whose check computes to '-' has no valid check character: the published code
    // `44Y-000000005710` ends in '0', and '-' is not accepted either.
    for prefix in ["44Y-00000000571", "10T1001A1001A11"] {
        for last in ['0', '-'] {
            let e: Eic = format!("{prefix}{last}").parse().unwrap();
            assert!(!e.has_valid_check_char(), "{e}");
        }
    }
}

#[test]
fn codes_round_trip() {
    for s in ["A44", "B16", "Z01", "A", "ABCDEFGH"] {
        assert_eq!(s.parse::<Code>().unwrap().as_str(), s);
    }
    // Multi-byte input never panics (found by fuzzing: "P˲").
    for odd in ["P˲", "PT˲", "Pé1", "PTé", "ééé"] {
        assert!(odd.parse::<entsoe::Resolution>().is_err(), "{odd}");
        assert!(odd.parse::<Area>().is_err() && odd.parse::<Eic>().is_err() && odd.parse::<Code>().is_err());
    }
    for bad in ["", "ABCDEFGHI", "A-1", "A 1", "Ä"] {
        assert!(bad.parse::<Code>().is_err(), "{bad}");
    }
}

#[test]
fn enums_know_their_codes_and_keep_unknown_ones() {
    assert_eq!("A44".parse::<DocumentType>().unwrap().to_string(), "A44");
    assert_eq!(PsrType::SolarUnspecified.code().as_str(), "B16");
    assert_eq!(PsrType::SolarUnspecified.title(), Some("Solar unspecified"));
    for code in ["B26", "B27", "B28", "B29"] {
        assert!(!matches!(code.parse::<PsrType>().unwrap(), PsrType::Other(_)), "{code}");
    }
    let unknown: BusinessType = "Z99".parse().unwrap();
    assert!(matches!(unknown, BusinessType::Other(_)));
    assert_eq!(unknown.to_string(), "Z99");
    assert_eq!(unknown.title(), None);
    assert!(entsoe::code::CODE_LIST_VERSION.parse::<u32>().unwrap() >= 96);
}

#[cfg(feature = "serde")]
#[test]
fn serde_uses_the_codes() {
    // The serde feature is exercised by tests/fixtures through Series; here the values alone.
}
