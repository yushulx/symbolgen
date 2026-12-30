//! Differential tests comparing DotCode and GS1 DotCode codewords, ECC, and module matrices
//! against golden vectors.

use serde_json::Value;
use symbolgen_core::{
    encoders::dotcode::encode_dotcode_debug, EncodeOptions, Geometry, SymbologyId,
};

fn parse_opts(v: &Value) -> EncodeOptions {
    serde_json::from_value(v.clone()).unwrap_or_default()
}

#[test]
fn dotcode_matches_golden() {
    let raw = include_str!("fixtures/dot_golden.json");
    let cases: Vec<Value> = serde_json::from_str(raw).expect("valid golden JSON");

    let mut checked = 0usize;
    let mut counts = [0usize; 5]; // msg, cws, rscws, size, matrix
    let mut errs: Vec<Vec<String>> = vec![Vec::new(); 5];

    for (idx, case) in cases.iter().enumerate() {
        if !case["ok"].as_bool().unwrap_or(false) {
            continue;
        }
        checked += 1;
        let input = &case["input"];
        let bcid = input["symbology"].as_str().unwrap_or("dotcode");
        let text = input["text"].as_str().unwrap_or("");
        let sym = SymbologyId::from_name(bcid).expect("known bcid");
        let opts = parse_opts(input);

        let (symbol, dbg) = match encode_dotcode_debug(sym, text, &opts) {
            Ok(v) => v,
            Err(e) => {
                for e_list in &mut errs {
                    e_list.push(format!("#{idx} {bcid} {text:?} returned error: {e}"));
                }
                continue;
            }
        };

        let stage = &case["stage"];
        let exp_msg: Vec<i64> = stage["msg"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap())
            .collect();
        let exp_cws: Vec<i32> = stage["pre_cws"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap() as i32)
            .collect();

        let msg_match = dbg.msg.iter().map(|&v| i64::from(v)).collect::<Vec<_>>() == exp_msg;
        if msg_match {
            counts[0] += 1;
        } else if errs[0].len() < 6 {
            errs[0].push(format!(
                "#{idx} bcid={bcid} msg mismatch: got len {} {:?} exp len {} {:?}",
                dbg.msg.len(),
                &dbg.msg[..dbg.msg.len().min(16)],
                exp_msg.len(),
                &exp_msg[..exp_msg.len().min(16)]
            ));
        }

        let cws_match = dbg.cws == exp_cws;
        if cws_match {
            counts[1] += 1;
        } else if errs[1].len() < 6 {
            let first_diff = dbg
                .cws
                .iter()
                .zip(exp_cws.iter())
                .position(|(a, b)| a != b)
                .unwrap_or(dbg.cws.len().min(exp_cws.len()));
            errs[1].push(format!(
                "#{idx} bcid={bcid} text={text:?} cws len {}/{} first_diff={} ours={:?} exp={:?} (msg_match={msg_match})",
                dbg.cws.len(),
                exp_cws.len(),
                first_diff,
                &dbg.cws[..dbg.cws.len().min(first_diff + 4)],
                &exp_cws[..exp_cws.len().min(first_diff + 4)]
            ));
        }

        let nd = stage["nd"].as_u64().unwrap() as usize;
        let nc = stage["nc"].as_u64().unwrap() as usize;
        let mut rscws_match = dbg.nd == nd && dbg.nc == nc;
        if rscws_match {
            for (m, r) in case["rscwsByMask"].as_object().unwrap() {
                let mv: Vec<i32> = r
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_i64().unwrap() as i32)
                    .collect();
                let key = m.parse::<u8>().unwrap();
                match dbg.rscws_by_mask.get(&key) {
                    Some(ours) if ours == &mv => {}
                    _ => rscws_match = false,
                }
            }
        }
        if rscws_match {
            counts[2] += 1;
        } else if errs[2].len() < 6 {
            let m0 = case["rscwsByMask"]
                .as_object()
                .unwrap()
                .keys()
                .next()
                .cloned()
                .unwrap_or("0".into());
            let mv: Vec<i32> = case["rscwsByMask"][&m0]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_i64().unwrap() as i32)
                .collect();
            let ours = dbg
                .rscws_by_mask
                .get(&m0.parse::<u8>().unwrap())
                .cloned()
                .unwrap_or_default();
            let first_diff = ours
                .iter()
                .zip(mv.iter())
                .position(|(a, b)| a != b)
                .unwrap_or(ours.len().min(mv.len()));
            errs[2].push(format!(
                "#{idx} rscws mask {m0} (nd {} vs {}, nc {} vs {}, text={text:?}): first_diff={} ours={:?} exp={:?}",
                dbg.nd, nd, dbg.nc, nc, first_diff,
                &ours[..ours.len().min(first_diff + 5)],
                &mv[..mv.len().min(first_diff + 5)]
            ));
        }

        let fin = &case["final"];
        let frows = fin["rows"].as_u64().unwrap();
        let fcols = fin["columns"].as_u64().unwrap();
        let exp_pix: Vec<u8> = fin["pixs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u8)
            .collect();
        if symbol.meta.rows == Some(frows as u32) && symbol.meta.columns == Some(fcols as u32) {
            counts[3] += 1;
        } else if errs[3].len() < 6 {
            errs[3].push(format!(
                "#{idx} size got {:?}x{:?} exp {fcols}x{frows} text={text:?}",
                symbol.meta.columns, symbol.meta.rows
            ));
        }

        if let Geometry::Matrix {
            width,
            height,
            dark,
        } = &symbol.geometry
        {
            let our_pix: Vec<u8> = dark.iter().map(|&b| u8::from(b != 0)).collect();
            if *width as u64 == fcols && *height as u64 == frows && our_pix == exp_pix {
                counts[4] += 1;
            } else if errs[4].len() < 6 {
                let diffs = if our_pix.len() == exp_pix.len() {
                    our_pix
                        .iter()
                        .zip(exp_pix.iter())
                        .filter(|(a, b)| a != b)
                        .count()
                } else {
                    usize::MAX
                };
                errs[4].push(format!(
                    "#{idx} matrix diffs={diffs}/{} ours_mask={:?} bcid={bcid} text={text:?} (rscws_match={rscws_match})",
                    exp_pix.len(), symbol.meta.mask
                ));
            }
        }
    }

    let names = ["msg", "cws", "rscws", "size", "matrix"];
    for i in 0..5 {
        println!(
            "DotCode {name}: {ok}/{checked}",
            name = names[i],
            ok = counts[i]
        );
        for e in &errs[i] {
            eprintln!("   {e}");
        }
    }
    for i in 0..5 {
        assert_eq!(counts[i], checked, "{} stage mismatch", names[i]);
    }
}
