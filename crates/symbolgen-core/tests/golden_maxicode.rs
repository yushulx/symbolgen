//! Differential tests comparing MaxiCode high-level, ECC and hex module placement against golden vectors.

use serde_json::Value;
use symbolgen_core::{encoders::maxicode::encode_maxicode_debug, EncodeOptions};

#[test]
fn maxicode_matches_golden() {
    let raw = include_str!("fixtures/maxi_golden.json");
    let cases: Vec<Value> = serde_json::from_str(raw).expect("valid golden JSON");

    let mut checked = 0usize;
    let mut counts = [0usize; 5]; // encmsg, pri, sec, codewords, pixs
    let mut errs: Vec<Vec<String>> = vec![Vec::new(); 5];

    for (idx, case) in cases.iter().enumerate() {
        if !case["ok"].as_bool().unwrap_or(false) {
            continue;
        }
        checked += 1;
        let input = &case["input"];
        let text = input["text"].as_str().unwrap_or("");
        let opts: EncodeOptions = serde_json::from_value(input.clone()).unwrap_or_default();

        let (symbol, dbg) = match encode_maxicode_debug(text, &opts) {
            Ok(v) => v,
            Err(e) => {
                for el in &mut errs {
                    el.push(format!("#{idx} {text:?} returned error: {e}"));
                }
                continue;
            }
        };
        let _ = symbol;

        let exp_enc: Vec<i32> = case["pre"]["encmsg"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap() as i32)
            .collect();
        if dbg.encmsg == exp_enc {
            counts[0] += 1;
        } else if errs[0].len() < 6 {
            errs[0].push(format!(
                "#{idx} text={text:?} encmsg len {}/{} ours={:?} exp={:?}",
                dbg.encmsg.len(),
                exp_enc.len(),
                &dbg.encmsg[..dbg.encmsg.len().min(24)],
                &exp_enc[..exp_enc.len().min(24)]
            ));
        }

        let exp_pri: Vec<u8> = case["mid"]["pri"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u8)
            .collect();
        if dbg.pri == exp_pri && dbg.mode == case["mid"]["mode"].as_i64().unwrap() as i32 {
            counts[1] += 1;
        } else if errs[1].len() < 6 {
            errs[1].push(format!(
                "#{idx} pri/mode mismatch (mode {} vs {:?}): ours={:?} exp={:?}",
                dbg.mode, case["mid"]["mode"], dbg.pri, exp_pri
            ));
        }

        let exp_sec: Vec<u8> = case["mid"]["sec"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u8)
            .collect();
        if dbg.sec == exp_sec {
            counts[2] += 1;
        } else if errs[2].len() < 6 {
            errs[2].push(format!(
                "#{idx} sec mismatch len {}/{}",
                dbg.sec.len(),
                exp_sec.len()
            ));
        }

        let exp_cw: Vec<u8> = case["mid"]["codewords"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u8)
            .collect();
        if dbg.codewords == exp_cw {
            counts[3] += 1;
        } else if errs[3].len() < 6 {
            let fd = dbg
                .codewords
                .iter()
                .zip(exp_cw.iter())
                .position(|(a, b)| a != b)
                .unwrap_or(0);
            errs[3].push(format!(
                "#{idx} codewords mismatch at {fd}: ours={:?} exp={:?}",
                &dbg.codewords[fd..(fd + 8).min(144)],
                &exp_cw[fd..(fd + 8).min(144)]
            ));
        }

        let exp_pix: Vec<u16> = case["fin"]["pixs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u16)
            .collect();
        if dbg.pix_indices == exp_pix {
            counts[4] += 1;
        } else if errs[4].len() < 6 {
            errs[4].push(format!(
                "#{idx} pixs mismatch len {}/{}",
                dbg.pix_indices.len(),
                exp_pix.len()
            ));
        }
    }

    let names = ["encmsg", "pri/mode", "sec", "codewords", "pixs"];
    for i in 0..5 {
        println!("MaxiCode {}: {}/{}", names[i], counts[i], checked);
        for e in &errs[i] {
            eprintln!("   {e}");
        }
    }
    for i in 0..5 {
        assert_eq!(counts[i], checked, "{} mismatch", names[i]);
    }
}
