//! ICAO Doc 9303 Part 3 §6 transliteration tests for the MRZ profile: Latin-based characters
//! (three styles), the Cyrillic language columns, Chinese pinyin options and the warnings for
//! unmapped characters.

use serde_json::json;
use symbolgen_payload::mrz::{
    build, icao_cyrillic_char, icao_latin_char, pinyin_surname, sanitize_mrz_field,
    sanitize_mrz_field_with, CyrillicLanguage, TransliterationOptions, TransliterationStyle,
};

fn sanitize(input: &str, options: &TransliterationOptions) -> String {
    sanitize_mrz_field_with(input, options).0
}

#[test]
fn latin_table_styles() {
    use TransliterationStyle::*;
    assert_eq!(icao_latin_char('Ä', Expanded), Some("AE"));
    assert_eq!(icao_latin_char('Ä', Simple), Some("A"));
    assert_eq!(icao_latin_char('Å', Expanded), Some("AA"));
    assert_eq!(icao_latin_char('Å', Simple), Some("A"));
    assert_eq!(icao_latin_char('Ö', Expanded), Some("OE"));
    assert_eq!(icao_latin_char('Ö', Simple), Some("O"));
    assert_eq!(icao_latin_char('Ü', Expanded), Some("UE"));
    assert_eq!(icao_latin_char('Ü', Simple), Some("U"));
    assert_eq!(icao_latin_char('Ü', XxSuffix), Some("UXX"));
    assert_eq!(icao_latin_char('Ñ', Expanded), Some("N"));
    assert_eq!(icao_latin_char('Ñ', XxSuffix), Some("NXX"));
    assert_eq!(icao_latin_char('Æ', Expanded), Some("AE"));
    assert_eq!(icao_latin_char('Ø', Expanded), Some("OE"));
    assert_eq!(icao_latin_char('Œ', Expanded), Some("OE"));
    assert_eq!(icao_latin_char('ß', Expanded), Some("SS"));
    assert_eq!(icao_latin_char('ẞ', Expanded), Some("SS"));
    assert_eq!(icao_latin_char('Þ', Expanded), Some("TH"));
    assert_eq!(icao_latin_char('Ð', Expanded), Some("D"));
    assert_eq!(icao_latin_char('Đ', Expanded), Some("D"));
    assert_eq!(icao_latin_char('Ł', Expanded), Some("L"));
    assert_eq!(icao_latin_char('Ĳ', Expanded), Some("IJ"));
    assert_eq!(icao_latin_char('ı', Expanded), Some("I"));
    assert_eq!(icao_latin_char('Ž', Expanded), Some("Z"));
    assert_eq!(icao_latin_char('æ', Expanded), Some("AE"));
    assert_eq!(icao_latin_char('é', Expanded), Some("E"));
    assert_eq!(icao_latin_char('ż', Expanded), Some("Z"));
    // Characters outside the table are not transliterated here.
    assert_eq!(icao_latin_char('Ж', Expanded), None);
    assert_eq!(icao_latin_char('山', Expanded), None);

    assert_eq!(
        sanitize("Jürgen", &TransliterationOptions::default()),
        "JUERGEN"
    );
    let simple = TransliterationOptions {
        style: Simple,
        ..Default::default()
    };
    assert_eq!(sanitize("Jürgen", &simple), "JURGEN");
    let xx = TransliterationOptions {
        style: XxSuffix,
        ..Default::default()
    };
    assert_eq!(sanitize("Jürgen", &xx), "JUXXRGEN");
    assert_eq!(
        sanitize("Térèsa", &TransliterationOptions::default()),
        "TERESA"
    );
    assert_eq!(
        sanitize("CAÑON", &TransliterationOptions::default()),
        "CANON"
    );
    assert_eq!(sanitize("CAÑON", &xx), "CANXXON");
    assert_eq!(
        sanitize("Østergård", &TransliterationOptions::default()),
        "OESTERGAARD"
    );
    assert_eq!(
        sanitize("Straße", &TransliterationOptions::default()),
        "STRASSE"
    );
}

#[test]
fn cyrillic_language_columns() {
    use CyrillicLanguage::*;
    let ru = |s: &str| {
        let opts = TransliterationOptions {
            cyrillic: Russian,
            ..Default::default()
        };
        sanitize(s, &opts)
    };
    assert_eq!(ru("Иванов"), "IVANOV");
    assert_eq!(ru("Юлия Щеглова"), "IULIIA<SHCHEGLOVA");
    assert_eq!(ru("Игорь Ильин"), "IGOR<ILIN");
    // Ё is E in Russian, IO in Belarusian; Г is G in Russian, H in Ukrainian/Belarusian/Serbian.
    assert_eq!(icao_cyrillic_char('Ё', Russian, false), Some("E"));
    assert_eq!(icao_cyrillic_char('Ё', Belarusian, false), Some("IO"));
    assert_eq!(icao_cyrillic_char('Г', Russian, false), Some("G"));
    assert_eq!(icao_cyrillic_char('Г', Ukrainian, false), Some("H"));
    assert_eq!(icao_cyrillic_char('Г', Serbian, false), Some("H"));
    assert_eq!(icao_cyrillic_char('Г', Bulgarian, false), Some("G"));
    // Ukrainian word-initial Y- forms.
    assert_eq!(icao_cyrillic_char('Є', Ukrainian, true), Some("YE"));
    assert_eq!(icao_cyrillic_char('Є', Ukrainian, false), Some("IE"));
    assert_eq!(icao_cyrillic_char('Ї', Ukrainian, true), Some("YI"));
    assert_eq!(icao_cyrillic_char('Ї', Ukrainian, false), Some("I"));
    assert_eq!(icao_cyrillic_char('Й', Ukrainian, true), Some("Y"));
    assert_eq!(icao_cyrillic_char('Ю', Ukrainian, true), Some("YU"));
    assert_eq!(icao_cyrillic_char('Я', Ukrainian, true), Some("YA"));
    assert_eq!(icao_cyrillic_char('И', Ukrainian, false), Some("Y"));
    let ua = TransliterationOptions {
        cyrillic: Ukrainian,
        ..Default::default()
    };
    assert_eq!(sanitize("Євген", &ua), "YEVHEN");
    assert_eq!(sanitize("Юрій", &ua), "YURII");
    // Serbian drops the digraphs; Bulgarian uses SHT for Щ.
    let sr = TransliterationOptions {
        cyrillic: Serbian,
        ..Default::default()
    };
    assert_eq!(sanitize("Живков", &sr), "ZIVKOV");
    assert_eq!(icao_cyrillic_char('Щ', Bulgarian, false), Some("SHT"));
    assert_eq!(icao_cyrillic_char('Ќ', Macedonian, false), Some("KJ"));
    assert_eq!(icao_cyrillic_char('Џ', Macedonian, false), Some("DJ"));
    // Soft sign is dropped.
    assert_eq!(icao_cyrillic_char('Ь', Russian, false), Some(""));
}

#[test]
fn pinyin_options_for_chinese_names() {
    assert_eq!(pinyin_surname('张'), Some("ZHANG"));
    assert_eq!(pinyin_surname('单'), Some("SHAN"));
    assert_eq!(pinyin_surname('解'), Some("XIE"));
    assert_eq!(pinyin_surname('曾'), Some("ZENG"));
    assert_eq!(pinyin_surname('区'), Some("OU"));
    assert_eq!(pinyin_surname('伟'), None);

    // Without the pinyin option a CJK character is flagged and replaced by '<'.
    let (out, warnings) = sanitize_mrz_field("张伟");
    assert_eq!(out, "<<");
    assert_eq!(warnings.len(), 2);
    assert!(warnings[0].contains("pinyin"));

    let with_pinyin = TransliterationOptions {
        pinyin: true,
        ..Default::default()
    };
    let (out, warnings) = sanitize_mrz_field_with("张", &with_pinyin);
    assert_eq!(out, "ZHANG");
    assert_eq!(warnings.len(), 1, "the built-in pinyin table warns once");
    assert!(warnings[0].contains("verify polyphonic"));

    // Explicit Latin names override the national spelling completely.
    let built = build(&json!({
        "format": "TD3",
        "surname": "张",
        "givenNames": "伟",
        "surnameLatin": "ZHANG",
        "givenNamesLatin": "WEI",
        "issuingState": "CHN",
        "nationality": "CHN",
        "documentNumber": "E12345678",
        "birthDate": "800101",
        "sex": "M",
        "expiryDate": "330101"
    }))
    .expect("build with pinyin");
    let line1 = built["lines"][0].as_str().unwrap();
    assert!(line1.starts_with("P<CHNZHANG<<WEI"), "line1: {line1}");
    assert_eq!(line1.chars().count(), 44);
    assert!(built["warnings"].as_array().unwrap().is_empty());

    // nameTransliteration "pinyin" uses the built-in surname table; given names still need
    // the Latin override for characters outside the table.
    let built = build(&json!({
        "format": "TD3",
        "surname": "张",
        "givenNames": "伟",
        "givenNamesLatin": "WEI",
        "nameTransliteration": "pinyin",
        "issuingState": "CHN",
        "documentNumber": "E12345678",
        "birthDate": "800101",
        "sex": "M",
        "expiryDate": "330101"
    }))
    .expect("build with pinyin option");
    let line1 = built["lines"][0].as_str().unwrap();
    assert!(line1.starts_with("P<CHNZHANG<<WEI"), "line1: {line1}");
    assert_eq!(built["warnings"].as_array().unwrap().len(), 1);
}

#[test]
fn build_uses_transliteration_options() {
    let base = |extra: serde_json::Value| {
        let mut fields = json!({
            "format": "TD3",
            "issuingState": "D",
            "documentNumber": "C01X00T47",
            "birthDate": "740812",
            "sex": "M",
            "expiryDate": "120415"
        });
        for (k, v) in extra.as_object().unwrap() {
            fields[k] = v.clone();
        }
        fields
    };
    let built = build(&base(json!({"surname": "Müller", "givenNames": "Jürgen"}))).unwrap();
    let line1 = built["lines"][0].as_str().unwrap();
    assert!(line1.contains("MUELLER<<JUERGEN"), "line1: {line1}");
    assert!(built["warnings"].as_array().unwrap().is_empty());

    let built = build(&base(json!({
        "surname": "Müller", "givenNames": "Jürgen", "transliterationStyle": "simple"
    })))
    .unwrap();
    let line1 = built["lines"][0].as_str().unwrap();
    assert!(line1.contains("MULLER<<JURGEN"), "line1: {line1}");

    let built = build(&base(json!({"surname": "Иванов", "givenNames": "Иван"}))).unwrap();
    let line1 = built["lines"][0].as_str().unwrap();
    assert!(line1.contains("IVANOV<<IVAN"), "line1: {line1}");
    assert!(built["warnings"].as_array().unwrap().is_empty());

    let built = build(&base(json!({
        "surname": "Євген", "givenNames": "Юрій", "cyrillicLanguage": "ukrainian"
    })))
    .unwrap();
    let line1 = built["lines"][0].as_str().unwrap();
    assert!(line1.contains("YEVHEN<<YURII"), "line1: {line1}");

    // Unknown options fall back to the defaults with a warning.
    let built = build(&base(json!({
        "surname": "Müller", "givenNames": "Jürgen",
        "transliterationStyle": "fancy", "cyrillicLanguage": "klingon"
    })))
    .unwrap();
    let warnings = built["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 2, "warnings: {warnings:?}");
    assert!(built["lines"][0]
        .as_str()
        .unwrap()
        .contains("MUELLER<<JUERGEN"));

    // An unmapped script (Greek is not in the ICAO tables) produces a warning and '<'.
    let built = build(&base(
        json!({"surname": "Παπαδόπουλος", "givenNames": "Νίκος"}),
    ))
    .unwrap();
    let warnings = built["warnings"].as_array().unwrap();
    assert!(!warnings.is_empty());
    let line1 = built["lines"][0].as_str().unwrap();
    assert!(
        line1.contains('<') && !line1.contains('Π'),
        "line1: {line1}"
    );
}
