use std::path::PathBuf;

/// Canonical symbology identifiers exposed as `SYMBOLGEN_SYMBOLOGY_*` macros.
const SYMBOLOGY_IDS: [&str; 61] = [
    "qrcode",
    "gs1qrcode",
    "gs1dlqrcode",
    "microqrcode",
    "datamatrix",
    "gs1datamatrix",
    "gs1dldatamatrix",
    "datamatrixrectangular",
    "pdf417",
    "micropdf417",
    "azteccode",
    "maxicode",
    "dotcode",
    "gs1dotcode",
    "ean13",
    "ean8",
    "upca",
    "upce",
    "code128",
    "code128a",
    "code128b",
    "code128c",
    "gs1-128",
    "gs1-128composite",
    "gs1composite",
    "code39",
    "code93",
    "rationalizedCodabar",
    "interleaved2of5",
    "itf14",
    "msi",
    "pharmacode",
    "databaromni",
    "databartruncated",
    "databarstacked",
    "databarstackedomni",
    "databarlimited",
    "databarexpanded",
    "databarexpandedstacked",
    "royalmail",
    "code11",
    "industrial2of5",
    "matrix2of5",
    "iata2of5",
    "code32",
    "postnet",
    "planet",
    "onecode",
    "kix",
    "auspost",
    "patch",
    "rmqr",
    "hanxin",
    "gridmatrix",
    "mailmark",
    "japanpost",
    "fim",
    "telepen",
    "pharmacode2",
    "ean2",
    "ean5",
];

fn macro_name(id: &str) -> String {
    let mut out = String::from("SYMBOLGEN_SYMBOLOGY_");
    for ch in id.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_uppercase());
        } else {
            out.push('_');
        }
    }
    out
}

fn main() {
    println!("cargo:rerun-if-changed=src/lib.rs");
    println!("cargo:rerun-if-changed=build.rs");
    let crate_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let include_dir = crate_dir.join("include");
    let _ = std::fs::create_dir_all(&include_dir);
    let header_path = include_dir.join("symbolgen.h");
    match cbindgen::Builder::new()
        .with_crate(&crate_dir)
        .with_language(cbindgen::Language::C)
        .with_include_guard("SYMBOLGEN_H")
        .with_documentation(true)
        .generate()
    {
        Ok(bindings) => {
            bindings.write_to_file(&header_path);
            let header = std::fs::read_to_string(&header_path).unwrap_or_default();
            let marker = "/* Canonical symbology identifiers";
            if !header.contains(marker) {
                let mut block = String::new();
                block.push_str(
                    "\n/* Canonical symbology identifiers accepted by the `symbology` field. */\n",
                );
                for id in SYMBOLOGY_IDS {
                    block.push_str(&format!("#define {} \"{}\"\n", macro_name(id), id));
                }
                block.push_str(&format!(
                    "#define SYMBOLGEN_SYMBOLOGY_COUNT {}\n",
                    SYMBOLOGY_IDS.len()
                ));
                if let Some(pos) = header.rfind("#endif") {
                    let mut updated = String::new();
                    updated.push_str(&header[..pos]);
                    updated.push_str(&block);
                    updated.push_str(&header[pos..]);
                    let _ = std::fs::write(&header_path, updated);
                }
            }
        }
        Err(e) => {
            println!("cargo:warning=cbindgen failed to generate symbolgen.h: {e}");
        }
    }
}
