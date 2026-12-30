//! Generates a suite of encoded PNG samples for external decoder verification.

use std::fs;
use symbolgen_core::{encode_with_options, EcLevelInput, EncodeOptions, SymbologyId};
use symbolgen_render::{render_png, RenderOptions};

fn main() {
    let out_dir = std::env::args().nth(1).unwrap_or_else(|| {
        let tmp = std::env::temp_dir().join("symbolgen-samples");
        tmp.to_string_lossy().to_string()
    });
    fs::create_dir_all(&out_dir).unwrap();

    let mut cases: Vec<(SymbologyId, String, EncodeOptions)> = Vec::new();
    let opts_ec = |lvl: &str| EncodeOptions {
        ec_level: Some(EcLevelInput::Letter(lvl.to_string())),
        ..Default::default()
    };

    for lvl in ["L", "M", "Q", "H"] {
        cases.push((
            SymbologyId::QrCode,
            "HELLO WORLD 12345".into(),
            opts_ec(lvl),
        ));
        cases.push((
            SymbologyId::QrCode,
            "https://example.com/test?id=1234567890&x=hello".into(),
            opts_ec(lvl),
        ));
        cases.push((
            SymbologyId::QrCode,
            "12345678901234567890123456789012345678901234567890".into(),
            opts_ec(lvl),
        ));
        cases.push((
            SymbologyId::QrCode,
            "Dynamsoft测试二维码😀".into(),
            opts_ec(lvl),
        ));
    }
    for v in [1, 2, 5, 7, 10, 20, 35] {
        cases.push((
            SymbologyId::QrCode,
            format!("V{}-DATA-{}", v, "AB12".repeat((v as usize).min(30))),
            EncodeOptions {
                version: Some(v.to_string()),
                ..Default::default()
            },
        ));
    }
    for m in 0..8u8 {
        cases.push((
            SymbologyId::QrCode,
            "Mask forced test".into(),
            EncodeOptions {
                mask: Some(m),
                ..Default::default()
            },
        ));
    }

    // PDF417
    for lvl in [0u8, 2, 5, 8] {
        let o = EncodeOptions {
            ec_level: Some(EcLevelInput::Number(lvl)),
            ..Default::default()
        };
        cases.push((
            SymbologyId::Pdf417,
            "HELLO PDF417 1234567890".into(),
            o.clone(),
        ));
        cases.push((
            SymbologyId::Pdf417,
            "ABC123DEF456GHI789012345678901234567890".into(),
            o.clone(),
        ));
    }
    // AAMVA-like payload with separators
    let aamva = "@\n\x1e\rANSI 636014080002DL00410278ZN03190019DLDAQT12345678\nDCSLASTNAME\nDACGIVEN\nDBB19900101\nDBD20240101\nDBA12\r".to_string();
    cases.push((
        SymbologyId::Pdf417,
        aamva,
        EncodeOptions {
            ec_level: Some(EcLevelInput::Number(5)),
            row_mult: Some(3),
            ..Default::default()
        },
    ));

    // Data Matrix & GS1 Data Matrix
    for text in [
        "HELLO DM 123",
        "01234567890123456789",
        "https://dynamsoft.com/codepool/test?a=1",
        "MixedCase 12345 !@#",
    ] {
        cases.push((
            SymbologyId::DataMatrix,
            text.into(),
            EncodeOptions::default(),
        ));
    }
    for text in [
        "(01)09506000134352(10)ABC",
        "(01)09506000134352(17)281130(10)L2601A(21)S00000001",
        "(00)09506000134352123456",
    ] {
        cases.push((
            SymbologyId::Gs1DataMatrix,
            text.into(),
            EncodeOptions::default(),
        ));
    }

    // Aztec
    for text in [
        "HELLO AZTEC",
        "M1DOE/JOHN MR           E5ABC123 LHRJFK BA 0123 123Y020A0001 100 100^",
        &"X".repeat(250),
    ] {
        cases.push((
            SymbologyId::Aztec,
            text.to_string(),
            EncodeOptions::default(),
        ));
    }

    // GS1 QR
    for text in [
        "(01)09506000134352(10)ABC",
        "(01)09506000134352(17)281130(10)L2601A(21)S00000001",
        "(00)09506000134352123456",
    ] {
        cases.push((
            SymbologyId::Gs1QrCode,
            text.into(),
            EncodeOptions::default(),
        ));
    }

    // Linear 1D codes
    cases.push((
        SymbologyId::Ean13,
        "123456789012".into(),
        EncodeOptions::default(),
    ));
    cases.push((
        SymbologyId::Ean13,
        "095060001343".into(),
        EncodeOptions::default(),
    ));
    cases.push((
        SymbologyId::Ean8,
        "1234567".into(),
        EncodeOptions::default(),
    ));
    cases.push((
        SymbologyId::UpcA,
        "01234567890".into(),
        EncodeOptions::default(),
    ));
    cases.push((
        SymbologyId::UpcE,
        "0123456".into(),
        EncodeOptions::default(),
    ));
    cases.push((
        SymbologyId::Code128,
        "HELLO CODE 128".into(),
        EncodeOptions::default(),
    ));
    cases.push((
        SymbologyId::Code128,
        "12345678901234567890".into(),
        EncodeOptions::default(),
    ));
    cases.push((
        SymbologyId::Code128,
        "AbC123xyz456789012345".into(),
        EncodeOptions::default(),
    ));
    cases.push((
        SymbologyId::Code128,
        "Order-ABC/123:ok".into(),
        EncodeOptions::default(),
    ));
    cases.push((
        SymbologyId::Gs1_128,
        "(00)09506000134352123456".into(),
        EncodeOptions::default(),
    ));
    cases.push((
        SymbologyId::Gs1_128,
        "(01)09506000134352(10)L2601A(21)SN12345".into(),
        EncodeOptions::default(),
    ));
    cases.push((
        SymbologyId::Gs1_128,
        "(01)09506000134352(17)281130(10)L2601A(21)S00000001".into(),
        EncodeOptions::default(),
    ));
    cases.push((
        SymbologyId::Code39,
        "HELLO39".into(),
        EncodeOptions::default(),
    ));
    cases.push((
        SymbologyId::Code39,
        "CODE-39 TEST 123".into(),
        EncodeOptions::default(),
    ));
    cases.push((
        SymbologyId::Interleaved2Of5,
        "12345678".into(),
        EncodeOptions::default(),
    ));
    cases.push((
        SymbologyId::Interleaved2Of5,
        "12345".into(),
        EncodeOptions::default(),
    ));
    cases.push((
        SymbologyId::Itf14,
        "09506000134352".into(),
        EncodeOptions::default(),
    ));
    cases.push((
        SymbologyId::Itf14,
        "1234567890123".into(),
        EncodeOptions::default(),
    ));
    cases.push((
        SymbologyId::Codabar,
        "A1234567890B".into(),
        EncodeOptions::default(),
    ));
    cases.push((
        SymbologyId::Codabar,
        "C123-$/.:D".into(),
        EncodeOptions::default(),
    ));

    let mut manifest = Vec::new();
    let mut errors = Vec::new();
    for (idx, (sym, text, eopts)) in cases.into_iter().enumerate() {
        match encode_with_options(sym, &text, &eopts) {
            Ok(symb) => {
                let ropts = RenderOptions {
                    scale: Some(if sym.is_linear() { 3.0 } else { 5.0 }),
                    height: if sym.is_linear() { Some(15.0) } else { None },
                    row_mult: Some(3),
                    ..Default::default()
                };
                let png = render_png(&symb, &ropts).unwrap();
                let fname = format!("sample_{:03}_{}.png", idx, sym.name().replace('-', "_"));
                fs::write(format!("{}/{}", out_dir, fname), png).unwrap();
                manifest.push(serde_json::json!({
                    "file": fname,
                    "symbology": sym.name(),
                    "symDebug": format!("{:?}", sym),
                    "expectedText": text,
                }));
            }
            Err(e) => {
                errors.push(format!("{:?} {:?}: {}", sym, text, e));
            }
        }
    }
    fs::write(
        format!("{}/manifest.json", out_dir),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    println!(
        "Generated {} PNG samples, {} encode errors",
        manifest.len(),
        errors.len()
    );
    for e in &errors {
        println!("  ERR {}", e);
    }
}
