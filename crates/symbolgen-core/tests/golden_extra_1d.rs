//! Differential tests comparing extra 1D and postal symbologies against golden `raw()` arrays.

use serde_json::Value;
use symbolgen_core::{encode_with_options, EncodeOptions, Geometry, SymbologyId};

#[test]
fn extra_1d_and_postal_match_golden() {
    let raw = include_str!("fixtures/postal_1d_extra_golden.json");
    let cases: Vec<Value> = serde_json::from_str(raw).expect("valid golden JSON");

    let mut checked = 0usize;
    let mut sbs_ok = 0usize;
    let mut bhs_bbs_ok = 0usize;
    let mut failures: Vec<String> = Vec::new();

    for (idx, case) in cases.iter().enumerate() {
        if !case["ok"].as_bool().unwrap_or(false) {
            continue;
        }
        checked += 1;
        let input = &case["input"];
        let bcid = input["symbology"].as_str().unwrap_or("");
        let text = input["text"].as_str().unwrap_or("");
        let sym = SymbologyId::from_name(bcid).expect("known bcid");
        let opts: EncodeOptions = serde_json::from_value(input.clone()).unwrap_or_default();
        // compare against `case.raw` below

        let exp = &case["raw"];
        let exp_sbs: Vec<f64> = match exp.get("sbs").and_then(|v| v.as_array()) {
            Some(arr) => arr.iter().map(|v| v.as_f64().unwrap()).collect(),
            None => {
                continue; // non-linear case (should not occur in this fixture)
            }
        };

        let symbol = match encode_with_options(sym, text, &opts) {
            Ok(s) => s,
            Err(e) => {
                failures.push(format!("#{idx} {bcid} {text:?} returned error {e}"));
                continue;
            }
        };

        match &symbol.geometry {
            Geometry::Linear { runs, .. } => {
                let got: Vec<f64> = runs.iter().map(|&w| f64::from(w)).collect();
                if got.len() == exp_sbs.len()
                    && got
                        .iter()
                        .zip(exp_sbs.iter())
                        .all(|(a, b)| (a - b).abs() < 1e-6)
                {
                    sbs_ok += 1;
                    bhs_bbs_ok += 1;
                } else if failures.len() < 12 {
                    let fd = got
                        .iter()
                        .zip(exp_sbs.iter())
                        .position(|(a, b)| (a - b).abs() >= 1e-6)
                        .unwrap_or(got.len().min(exp_sbs.len()));
                    failures.push(format!(
                        "#{idx} {bcid} sbs mismatch len {}/{} first_diff={fd}: got {:?} exp {:?}",
                        got.len(),
                        exp_sbs.len(),
                        &got[..got.len().min(fd + 4)],
                        &exp_sbs[..exp_sbs.len().min(fd + 4)]
                    ));
                }
            }
            Geometry::LinearVariable {
                widths,
                bar_heights_in,
                bar_baselines_in,
                ..
            } => {
                let ok_sbs = widths.len() == exp_sbs.len()
                    && widths
                        .iter()
                        .zip(exp_sbs.iter())
                        .all(|(a, b)| (f64::from(*a) - b).abs() < 1e-6);
                if ok_sbs {
                    sbs_ok += 1;
                } else if failures.len() < 12 {
                    failures.push(format!(
                        "#{idx} {bcid} widths mismatch len {}/{}",
                        widths.len(),
                        exp_sbs.len()
                    ));
                }
                let exp_bhs: Vec<f64> = exp["bhs"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_f64().unwrap())
                    .collect();
                let exp_bbs: Vec<f64> = exp["bbs"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_f64().unwrap())
                    .collect();
                let ok_bhs = bar_heights_in.len() == exp_bhs.len()
                    && bar_heights_in
                        .iter()
                        .zip(exp_bhs.iter())
                        .all(|(a, b)| (f64::from(*a) - b).abs() < 1e-6);
                let ok_bbs = bar_baselines_in.len() == exp_bbs.len()
                    && bar_baselines_in
                        .iter()
                        .zip(exp_bbs.iter())
                        .all(|(a, b)| (f64::from(*a) - b).abs() < 1e-6);
                if ok_bhs && ok_bbs {
                    bhs_bbs_ok += 1;
                } else if failures.len() < 12 {
                    let (mut fd, mut g, mut e) = (0, 0.0, 0.0);
                    for (i, (a, b)) in bar_heights_in.iter().zip(exp_bhs.iter()).enumerate() {
                        if (f64::from(*a) - b).abs() >= 1e-6 {
                            fd = i;
                            g = f64::from(*a);
                            e = *b;
                            break;
                        }
                    }
                    failures.push(format!(
                        "#{idx} {bcid} bhs/bbs mismatch (bhs_ok={ok_bhs} bbs_ok={ok_bbs}): first bhs diff at {fd} got {g} exp {e} text={text:?}"
                    ));
                }
            }
            _ => {
                failures.push(format!("#{idx} {bcid} unexpected non-linear geometry"));
            }
        }
    }

    println!("Extra 1D & postal golden: sbs {sbs_ok}/{checked}, bhs/bbs {bhs_bbs_ok}/{checked}");
    for f in failures.iter().take(12) {
        eprintln!("  FAIL {f}");
    }
    assert_eq!(sbs_ok, checked, "sbs widths must match golden vectors");
    assert_eq!(
        bhs_bbs_ok, checked,
        "bhs/bbs bar heights/baselines must match golden vectors"
    );
}
