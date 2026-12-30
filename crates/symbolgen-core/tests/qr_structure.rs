//! Structural self-verification for the QR encoder:
//! extracts codewords back out of the rendered module matrix via `placement`, verifies RS block
//! syndrome zeros, de-interleaves RS blocks and parses the mode bit stream back into text segments.

use symbolgen_core::common::Gf256Like;
use symbolgen_core::encoders::qr::{encode_qr_rich, QrOutput};
use symbolgen_core::{EcLevelInput, EncodeOptions};

fn is_mask(mask: u8, r: usize, c: usize) -> bool {
    match mask {
        0 => (r + c) % 2 == 0,
        1 => r % 2 == 0,
        2 => c % 3 == 0,
        3 => (r + c) % 3 == 0,
        4 => (r / 2 + c / 3) % 2 == 0,
        5 => (r * c) % 2 + (r * c) % 3 == 0,
        6 => ((r * c) % 2 + (r * c) % 3) % 2 == 0,
        7 => ((r + c) % 2 + (r * c) % 3) % 2 == 0,
        _ => false,
    }
}

fn read_cw_from_matrix(q: &QrOutput) -> Vec<u8> {
    let mut bits = Vec::new();
    let mut right: isize = q.size as isize - 1;
    while right >= 1 {
        if right == 6 {
            right = 5;
        }
        let upward = ((right + 1) & 2) == 0;
        for vert in 0..q.size {
            for col in 0..2isize {
                let c = (right - col) as usize;
                let r = if upward { q.size - 1 - vert } else { vert };
                if q.placement[r * q.size + c].is_some() {
                    let raw_bit =
                        q.matrix[r * q.size + c] ^ (if is_mask(q.mask, r, c) { 1 } else { 0 });
                    bits.push(raw_bit);
                }
            }
        }
        right -= 2;
    }
    let mut cw = vec![0u8; q.interleaved.len()];
    for (i, b) in cw.iter_mut().enumerate() {
        let mut v = 0u8;
        for k in 0..8 {
            v = (v << 1) | bits[i * 8 + k];
        }
        *b = v;
    }
    cw
}

#[test]
fn gs1_multi_ai_qr_roundtrip_structure_and_rs() {
    let text = "(01)09506000134352(17)281130(10)L2601A(21)S00000001";
    let opts = EncodeOptions {
        ec_level: Some(EcLevelInput::Letter("M".into())),
        ..Default::default()
    };
    let q = encode_qr_rich(text, &opts, Some(true)).expect("GS1 QR encode");

    let cw = read_cw_from_matrix(&q);
    assert_eq!(
        cw, q.interleaved,
        "matrix placement roundtrip to interleaved codewords failed"
    );

    // Verify Reed-Solomon syndromes are zero for every RS block after de-interleaving parity.
    let gf = Gf256Like::new(8, 0x11d);
    let v = q.version as usize;
    let ec_index = 1; // M
    let ec_per_block = symbolgen_core::model::SymbolMeta {
        symbology: symbolgen_core::SymbologyId::QrCode,
        version: None,
        ec_level: None,
        mask: None,
        rows: None,
        columns: None,
        eci: None,
        symbology_identifier: String::new(),
        hri: String::new(),
        quiet_zone: 4,
    };
    let _ = ec_per_block;
    let ec_per_block_arr: usize = match ec_index {
        1 => 16, // placeholder; compute below from structure via block sizes
        _ => 0,
    };
    let _ = ec_per_block_arr;
    // Derive block count from number of data+ec blocks in q.blocks_json
    let blocks = q.blocks_json.as_array().unwrap();
    let num_blocks = blocks.len() / 2;
    // Block data lengths from JSON
    let data_counts: Vec<usize> = (0..num_blocks)
        .map(|b| blocks[b * 2]["dataCodewords"].as_u64().unwrap() as usize)
        .collect();
    let ec_len = blocks[1]["ecCodewords"].as_u64().unwrap() as usize;
    let mut data_blocks = vec![Vec::<u8>::new(); num_blocks];
    let mut ec_blocks = vec![Vec::<u8>::new(); num_blocks];
    let mut idx = 0usize;
    for i in 0..data_counts.iter().max().copied().unwrap() {
        for b in 0..num_blocks {
            if i < data_counts[b] {
                data_blocks[b].push(cw[idx]);
                idx += 1;
            }
        }
    }
    for _i in 0..ec_len {
        for b in 0..num_blocks {
            ec_blocks[b].push(cw[idx]);
            idx += 1;
        }
    }
    for b in 0..num_blocks {
        let mut full = data_blocks[b].clone();
        full.extend_from_slice(&ec_blocks[b]);
        let synd = gf.syndromes(&full, ec_len);
        assert!(
            synd.iter().all(|&s| s == 0),
            "block {} syndrome nonzero: {:?}",
            b,
            synd
        );
    }

    // Reassemble original data codewords in non-interleaved order and parse mode bit stream.
    let mut data_cw = Vec::new();
    for b in 0..num_blocks {
        data_cw.extend_from_slice(&data_blocks[b]);
    }
    let mut bitpos = 0usize;
    let read_bits = |bits_pos: &mut usize, n: usize| -> u32 {
        let mut v = 0u32;
        for _ in 0..n {
            let byte = data_cw[*bits_pos / 8];
            let bit = (byte >> (7 - (*bits_pos % 8))) & 1;
            v = (v << 1) | u32::from(bit);
            *bits_pos += 1;
        }
        v
    };
    let size_bits = data_cw.len() * 8;
    let mut modes_seen = Vec::new();
    while bitpos + 4 <= size_bits {
        let mode = read_bits(&mut bitpos, 4);
        if mode == 0 {
            break; // terminator
        }
        if mode == 5 || mode == 9 {
            modes_seen.push(format!("FNC1(mode={})", mode));
            continue;
        }
        let cc_bits = if v <= 9 {
            match mode {
                1 => 10,
                2 => 9,
                4 => 8,
                _ => panic!("unexpected mode {mode} at bit {bitpos}"),
            }
        } else {
            match mode {
                1 => 12,
                2 => 11,
                4 => 16,
                _ => panic!("unexpected mode {mode} at bit {bitpos}"),
            }
        };
        let count = read_bits(&mut bitpos, cc_bits) as usize;
        let skip = match mode {
            1 => {
                (count / 3) * 10
                    + match count % 3 {
                        2 => 7,
                        1 => 4,
                        _ => 0,
                    }
            }
            2 => (count / 2) * 11 + (count % 2) * 6,
            4 => count * 8,
            _ => unreachable!(),
        };
        assert!(
            bitpos + skip <= size_bits,
            "segment bits overflow data region"
        );
        bitpos += skip;
        modes_seen.push(format!("data(mode={},count={})", mode, count));
    }
    println!(
        "QR version={} mask={} modes parsed: {:?}",
        q.version, q.mask, modes_seen
    );
    assert_eq!(
        modes_seen[0], "FNC1(mode=5)",
        "first mode must be FNC1 first position"
    );
}
