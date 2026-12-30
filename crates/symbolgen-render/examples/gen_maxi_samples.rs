//! Renders MaxiCode sample PNGs for decoder round-trip verification.

use std::fs;
use std::io::Write;
use symbolgen_core::{encoders::maxicode::encode_maxicode_symbol, EncodeOptions};
use symbolgen_render::{render_png, RenderOptions};

fn main() {
    let dir = std::env::args().nth(1).expect("output directory argument");
    fs::create_dir_all(&dir).unwrap();
    let cases = [
        ("maxi_plain_1", "POOL-0001", None),
        ("maxi_plain_2", "Dynamsoft-123456789012", None),
        ("maxi_plain_3", "SN34RD1A", None),
        ("maxi_plain_4", "HELLO MAXICODE 12345", None),
        ("maxi_plain_5", "Lowercase and 123456789 digits test", None),
        ("maxi_mode4", "Mode four test payload", Some(4)),
        ("maxi_mode5", "Mode five enhanced ECC", Some(5)),
        (
            "maxi_mode2",
            "90210\x1d840\x1d001\x1dUPS TEST PACKAGE 123",
            Some(2),
        ),
        (
            "maxi_mode3",
            "SW8RD\x1d826\x1d001\x1dROYAL MAIL TEST",
            Some(3),
        ),
    ];
    let mut manifest = String::from("[\n");
    let mut first = true;
    for (name, text, mode) in cases {
        for scale in [2.0, 3.0, 5.0] {
            for rot in ["N", "R", "L", "I"] {
                let sym = encode_maxicode_symbol(
                    text,
                    &EncodeOptions {
                        mode_maxi: mode,
                        ..Default::default()
                    },
                )
                .unwrap();
                let png = render_png(
                    &sym,
                    &RenderOptions {
                        scale: Some(scale),
                        rotate: Some(rot.to_string()),
                        ..Default::default()
                    },
                )
                .unwrap();
                let path = format!("{dir}/{name}_{}_{}.png", (scale as u32), rot);
                fs::write(&path, &png).unwrap();
                if !first {
                    manifest.push_str(",\n");
                }
                first = false;
                manifest.push_str(&format!(
                    "  {{\"file\":\"{}\",\"text\":\"{}\"}}",
                    path.replace('\\', "\\\\"),
                    text.replace('\\', "\\\\").replace('\x1d', "\\u001d")
                ));
                std::io::stdout().flush().ok();
            }
        }
    }
    manifest.push_str("\n]\n");
    fs::write(format!("{dir}/manifest.json"), manifest).unwrap();
}
