//! Golden comparison of the MicroPDF417 encoder against golden module matrices.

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
fn golden_micropdf417_fixture() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("fixtures/micropdf417_golden.json"))
        .expect("fixture json");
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
        let result = encode_with_options(SymbologyId::MicroPdf417, text, &opts);
        if case["ok"].as_bool().unwrap_or(false) {
            let exp_w = case["pixx"].as_u64().unwrap() as usize;
            let exp_h = case["pixy"].as_u64().unwrap() as usize;
            let logical: Vec<u8> = case["pixs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap() as u8)
                .collect();
            // Golden raw data stores the logical module rows; rowmult is applied by the renderer.
            let rowmult = opts.row_mult.map(|v| v as usize).unwrap_or(2);
            let mut exp: Vec<u8> = Vec::with_capacity(exp_w * exp_h);
            for lr in 0..(exp_h / rowmult) {
                for _ in 0..rowmult {
                    exp.extend_from_slice(&logical[lr * exp_w..(lr + 1) * exp_w]);
                }
            }
            match result {
                Ok(s) => {
                    let (w, h, dark) = matrix_of(&s);
                    if w != exp_w || h != exp_h {
                        failures.push(format!("#{idx} {text:?}: size {w}x{h} != {exp_w}x{exp_h}"));
                        continue;
                    }
                    if dark.len() != exp.len() {
                        failures.push(format!(
                            "#{idx} {text:?}: dark len {} != {}",
                            dark.len(),
                            exp.len()
                        ));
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
            .take(25)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n  ");
        panic!(
            "micropdf417: {} failures (of {}):\n  {}",
            failures.len(),
            cases.len(),
            shown
        );
    }
    println!("micropdf417: {checked} matrices match, {expected_err} expected errors");
}
