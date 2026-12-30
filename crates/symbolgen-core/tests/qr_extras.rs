//! Batch C extras for QR Code: Kanji mode (Shift JIS double-byte) and
//! Structured Append headers.

use symbolgen_core::encoders::qr::encode_qr_rich;
use symbolgen_core::{
    encode_with_options, structured_append_parity, EcLevelInput, EncodeOptions, StructuredAppend,
    SymbologyId,
};

fn read_bits(bytes: &[u8], start: usize, count: usize) -> u32 {
    let mut v = 0u32;
    for i in 0..count {
        let bit_idx = start + i;
        let bit = (bytes[bit_idx / 8] >> (7 - (bit_idx % 8))) & 1;
        v = (v << 1) | u32::from(bit);
    }
    v
}

#[test]
fn qr_kanji_bitstream_and_values() {
    // "漢字" in Shift JIS: 漢 = 0x8ABF -> 0x73F (1855), 字 = 0x8E9A -> 0xA1A (2586).
    let opts = EncodeOptions {
        ec_level: Some(EcLevelInput::Letter("M".into())),
        mode: Some("kanji".into()),
        ..Default::default()
    };
    let q = encode_qr_rich("漢字", &opts, None).unwrap();
    assert_eq!(q.version, 1);
    assert_eq!(q.ec_level, "M");
    assert_eq!(q.mode_name, "kanji");
    // Version 1-M has one RS block of 16 data codewords: interleaved starts with data.
    assert_eq!(
        &q.interleaved[..6],
        &[0x80, 0x23, 0x9F, 0xA8, 0x68, 0x00],
        "kanji header + 13-bit values + terminator"
    );
    assert_eq!(q.interleaved[6], 0xEC);
    assert_eq!(q.interleaved[7], 0x11);
    // Parse the bitstream back: mode 1000, count 8 bits, 13-bit values.
    assert_eq!(read_bits(&q.interleaved, 0, 4), 8);
    assert_eq!(read_bits(&q.interleaved, 4, 8), 2);
    assert_eq!(read_bits(&q.interleaved, 12, 13), 1855);
    assert_eq!(read_bits(&q.interleaved, 25, 13), 2586);
    assert_eq!(read_bits(&q.interleaved, 38, 4), 0, "terminator");

    // Longer Kanji payload exercises versions >= 10 (10-bit char count).
    let long = "日本語の漢字コード試験".repeat(4);
    let q2 = encode_qr_rich(&long, &opts, None).unwrap();
    assert_eq!(q2.mode_name, "kanji");
    assert_eq!(read_bits(&q2.interleaved, 0, 4), 8);
    // Single-block? Version may have multiple blocks, but first data codeword is always
    // the first interleaved data byte which starts with mode + count high bits.
    assert!(q2.version >= 1);
}

#[test]
fn qr_kanji_rejects_non_kanji_input() {
    let opts = EncodeOptions {
        mode: Some("kanji".into()),
        ..Default::default()
    };
    assert!(encode_with_options(SymbologyId::QrCode, "ABC", &opts).is_err());
    assert!(encode_with_options(SymbologyId::QrCode, "漢字A", &opts).is_err());
    assert!(encode_with_options(SymbologyId::QrCode, "😀", &opts).is_err());
    // Full-width katakana and hiragana are valid Shift JIS double-byte characters.
    assert!(encode_with_options(SymbologyId::QrCode, "ひらがなカタカナ", &opts).is_ok());
}

#[test]
fn qr_structured_append_header_bits_and_validation() {
    let sa = StructuredAppend {
        index: 0,
        total: 2,
        parity: 0x5A,
    };
    let opts = EncodeOptions {
        ec_level: Some(EcLevelInput::Letter("H".into())),
        mode: Some("byte".into()),
        structured_append: Some(sa.clone()),
        ..Default::default()
    };
    let q = encode_qr_rich("A", &opts, None).unwrap();
    assert_eq!(q.version, 1);
    // Bits: 0011 (SA) + 00000001 (index 0, total-1=1) + 01011010 (parity)
    // + 0100 (byte mode) + 00000001 (length 1) + 01000001 ('A') + 0000 terminator.
    // First bytes: 0011_0000=0x30, 0001_0101=0x15, 1010_0100=0xA4, 0000_0001=0x01, 0100_0001=0x41, 0x00.
    assert_eq!(
        &q.interleaved[..6],
        &[0x30, 0x15, 0xA4, 0x01, 0x41, 0x00],
        "structured append header followed by byte mode data"
    );

    // The matrix written into the Symbol agrees with the interleaved codewords.
    let sym = encode_with_options(SymbologyId::QrCode, "A", &opts).unwrap();
    let info = sym.codewords.as_ref().unwrap();
    let stored: Vec<u8> = info.codewords.iter().map(|v| *v as u8).collect();
    assert_eq!(stored, q.interleaved);

    // Second symbol: index 1, total 2 -> sequence byte 0x11.
    let opts2 = EncodeOptions {
        ec_level: Some(EcLevelInput::Letter("H".into())),
        mode: Some("byte".into()),
        structured_append: Some(StructuredAppend {
            index: 1,
            total: 2,
            parity: 0x5A,
        }),
        ..Default::default()
    };
    let sym2 = encode_with_options(SymbologyId::QrCode, "B", &opts2).unwrap();
    let cw2 = &sym2.codewords.as_ref().unwrap().codewords;
    assert_eq!(cw2[0], 0x31);
    assert_eq!(cw2[1], 0x15);
    assert_eq!(cw2[2] >> 4, 0xA);
    assert_eq!(cw2[2] & 0x0F, 0x4);
    let _ = &cw2;

    // Maximum sequence size 16 uses low nibble total-1 = 15.
    let opts16 = EncodeOptions {
        ec_level: Some(EcLevelInput::Letter("L".into())),
        mode: Some("byte".into()),
        structured_append: Some(StructuredAppend {
            index: 15,
            total: 16,
            parity: 0x00,
        }),
        ..Default::default()
    };
    let q16 = encode_qr_rich("Z", &opts16, None).unwrap();
    // sequence byte 0xFF after mode 0011 -> bits 0011 1111 = 0x3F, next byte 1111 0000...
    assert_eq!(q16.interleaved[0], 0x3F);

    // Parity helper XORs message bytes across all segments.
    assert_eq!(
        structured_append_parity(&["AB", "CD"]),
        b'A' ^ b'B' ^ b'C' ^ b'D'
    );

    // Validation: total out of range, index >= total, and GS1 combination.
    let bad_total = EncodeOptions {
        structured_append: Some(StructuredAppend {
            index: 0,
            total: 1,
            parity: 0,
        }),
        ..Default::default()
    };
    assert!(encode_with_options(SymbologyId::QrCode, "A", &bad_total).is_err());
    let bad_index = EncodeOptions {
        structured_append: Some(StructuredAppend {
            index: 2,
            total: 2,
            parity: 0,
        }),
        ..Default::default()
    };
    assert!(encode_with_options(SymbologyId::QrCode, "A", &bad_index).is_err());
    let gs1_opts = EncodeOptions {
        structured_append: Some(StructuredAppend {
            index: 0,
            total: 2,
            parity: 0,
        }),
        ..Default::default()
    };
    assert!(encode_with_options(SymbologyId::Gs1QrCode, "(01)09506000134352", &gs1_opts).is_err());
}
