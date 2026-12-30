//! Golden comparison of the GS1-128 Composite encoder against bwip-js rendered bitmaps.

use serde_json::Value;
use symbolgen_core::encode_with_options;
use symbolgen_core::model::{EncodeOptions, Geometry, SymbologyId};

fn matrix_of(sym: &symbolgen_core::Symbol) -> (usize, usize, Vec<u8>) {
    match &sym.geometry {
        Geometry::Matrix {
            width,
            height,
            dark,
        } => (*width as usize, *height as usize, dark.clone()),
        other => panic!("expected matrix geometry, got {:?}", other),
    }
}

#[test]
fn golden_gs1_128_composite_fixture() {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("fixtures/gs1comp_golden.json")).expect("fixture json");
    let mut failures: Vec<String> = Vec::new();
    let mut checked = 0usize;
    let mut expected_err = 0usize;
    for (idx, case) in cases.iter().enumerate() {
        let input = &case["input"];
        let text = input["text"].as_str().unwrap_or("");
        let opts: EncodeOptions = match serde_json::from_value(input.clone()) {
            Ok(o) => o,
            Err(e) => {
                failures.push(format!("#{idx} opts deserialize failed: {e}"));
                continue;
            }
        };
        let result = encode_with_options(SymbologyId::Gs1_128Composite, text, &opts);
        if case["ok"].as_bool().unwrap_or(false) {
            let exp_w = case["width"].as_u64().unwrap() as usize;
            let exp_h = case["height"].as_u64().unwrap() as usize;
            let rows = case["rows"].as_array().unwrap();
            let mut exp: Vec<u8> = Vec::with_capacity(exp_w * exp_h);
            for row in rows {
                let s = row.as_str().unwrap();
                assert_eq!(s.len(), exp_w);
                exp.extend(s.bytes().map(|b| if b == b'1' { 1u8 } else { 0u8 }));
            }
            match result {
                Ok(s) => {
                    let (w, h, dark) = matrix_of(&s);
                    if w != exp_w || h != exp_h {
                        failures.push(format!("#{idx} {text:?}: size {w}x{h} != {exp_w}x{exp_h}"));
                        continue;
                    }
                    if let Some(pos) = (0..dark.len()).find(|&p| (dark[p] != 0) != (exp[p] != 0)) {
                        let (r, c) = (pos / exp_w, pos % exp_w);
                        failures.push(format!(
                            "#{idx} {text:?}: pixel mismatch at r{r} c{c}: ours={} exp={}",
                            dark[pos], exp[pos]
                        ));
                        continue;
                    }
                    checked += 1;
                }
                Err(e) => failures.push(format!(
                    "#{idx} {text:?}: expected ok {exp_w}x{exp_h}, got error {e}"
                )),
            }
        } else {
            expected_err += 1;
            if let Ok(s) = result {
                let (w, h, _) = matrix_of(&s);
                failures.push(format!(
                    "#{idx} {text:?}: expected error, got {w}x{h} symbol"
                ));
            }
        }
    }
    if !failures.is_empty() {
        let shown = failures
            .iter()
            .take(30)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n  ");
        panic!(
            "gs1-128composite: {} failures (of {}):\n  {}",
            failures.len(),
            cases.len(),
            shown
        );
    }
    println!("gs1-128composite: {checked} matrices match, {expected_err} expected errors");
}
