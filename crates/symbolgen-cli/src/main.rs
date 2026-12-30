//! SymbolGen command-line interface: encode symbols, render PNG/SVG/raw, and work with payload profiles.

use clap::{Parser, Subcommand, ValueEnum};
use std::fs;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "symbolgen",
    version,
    about = "SymbolGen: barcodes, MRZ and structured payload generator"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum OutputFormat {
    Png,
    Svg,
    Matrix,
    Json,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum DocFormat {
    Png,
    Pdf,
    Json,
}

#[derive(Subcommand)]
enum Commands {
    /// Encode a symbol and render it.
    Encode {
        /// Symbology name (for example qrcode, code128, gs1datamatrix).
        #[arg(short, long)]
        symbology: String,
        /// Text/payload to encode. Use "-" to read from stdin.
        #[arg(short, long)]
        text: String,
        /// Flat JSON options object.
        #[arg(long)]
        options: Option<String>,
        /// Output format.
        #[arg(short, long, value_enum, default_value = "png")]
        format: OutputFormat,
        /// Output file; stdout when omitted (binary formats require a file).
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Validate, build or parse structured payloads.
    Payload {
        #[command(subcommand)]
        action: PayloadAction,
    },
    /// Generate reproducible synthetic datasets (benchmark schemas and ZIP archives).
    Dataset {
        #[command(subcommand)]
        action: DatasetAction,
    },
    /// Render a document template (label, card, boarding pass, MRZ page, ...).
    Template {
        /// Template id (see `symbolgen templates`).
        template: String,
        /// Template request JSON (`fields` plus optional `dpi`); omitting or "-" reads stdin.
        #[arg(short, long)]
        request: Option<String>,
        /// Output format.
        #[arg(short, long, value_enum, default_value = "png")]
        format: DocFormat,
        /// Output file; stdout when omitted (binary formats require a file).
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Render a non-barcode mark (MICR, OMR, calibration chart, receipt, stamp, ...).
    Mark {
        /// Mark kind (see `symbolgen marks`).
        kind: String,
        /// Mark request JSON (`fields` plus optional `dpi`); omitting or "-" reads stdin.
        #[arg(short, long)]
        request: Option<String>,
        /// Output format.
        #[arg(short, long, value_enum, default_value = "png")]
        format: DocFormat,
        /// Output file; stdout when omitted (binary formats require a file).
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Render a stylised art QR code with a scannability report.
    ArtQr {
        /// Art QR request JSON (`text` plus styling options); omitting or "-" reads stdin.
        #[arg(short, long)]
        request: Option<String>,
        /// Output format.
        #[arg(short, long, value_enum, default_value = "png")]
        format: DocFormat,
        /// Output file; stdout when omitted (binary formats require a file).
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// List supported symbology names.
    Symbologies,
    /// List supported structured payload profiles.
    Profiles,
    /// List document template ids and descriptions.
    Templates,
    /// List non-barcode mark kinds and descriptions.
    Marks,
}

#[derive(Subcommand)]
enum DatasetAction {
    /// Build a barcode stress dataset (`barcode-benchmark/1.0`).
    Barcode {
        /// Seed string; the same seed reproduces payloads, placement and effects.
        #[arg(long, default_value = "codepool")]
        seed: String,
        /// Number of images to generate (1..=60).
        #[arg(long, default_value_t = 4)]
        samples: u32,
        /// Symbols per image (default depends on the preset).
        #[arg(long)]
        symbols: Option<u32>,
        /// Symbology name or `mixed`.
        #[arg(long, default_value = "mixed")]
        symbology: String,
        /// Pinned payload applied to every symbol; empty generates unique payloads.
        #[arg(long, default_value = "")]
        payload: String,
        /// Stress preset: clean, easy, medium, hard or mixed.
        #[arg(long, default_value = "mixed")]
        preset: String,
        /// Explicit degradation ranges JSON overriding the preset, for example
        /// `{"module":[3,3],"frame":[1.6,1.6],"crop":[1,1],"contrast":[1,1],"scale":[1,1]}`.
        #[arg(long)]
        degradations: Option<String>,
        /// Directory containing optional background artwork named `<name>.webp` or `<name>.png`.
        #[arg(long)]
        backgrounds: Option<PathBuf>,
        /// Write the STORE-only ZIP (PNG samples plus annotations.json) to this path.
        #[arg(long)]
        zip: Option<PathBuf>,
        /// Write the individual PNG samples and annotations.json into this directory.
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// Optional ISO timestamp stored in the annotation `generated` field.
        #[arg(long)]
        generated: Option<String>,
    },
}

#[derive(Subcommand)]
enum PayloadAction {
    /// Validate profile fields (JSON) and print the ValidationResult.
    Validate {
        #[arg(short, long)]
        profile: String,
        #[arg(short, long)]
        fields: Option<String>,
        #[arg(short, long)]
        input: Option<PathBuf>,
    },
    /// Build the canonical payload string for profile fields.
    Build {
        #[arg(short, long)]
        profile: String,
        #[arg(short, long)]
        fields: Option<String>,
        #[arg(short, long)]
        input: Option<PathBuf>,
    },
    /// Parse raw payload text and print the ParseResult JSON.
    Parse {
        #[arg(short, long)]
        profile: String,
        #[arg(short, long)]
        raw: Option<String>,
        #[arg(short, long)]
        input: Option<PathBuf>,
    },
    /// Apply a fix descriptor (JSON) to fields and print the updated fields JSON.
    Fix {
        #[arg(short, long)]
        fields: String,
        /// Fix descriptor JSON, for example {"action":"setVin","vin":"..."}.
        #[arg(short = 'x', long)]
        fix: String,
    },
}

fn read_stdin() -> Result<String, String> {
    let mut s = String::new();
    io::stdin()
        .read_to_string(&mut s)
        .map_err(|e| e.to_string())?;
    Ok(s)
}

fn read_input(text: Option<String>, file: Option<PathBuf>) -> Result<String, String> {
    if let Some(f) = file {
        return fs::read_to_string(&f).map_err(|e| format!("failed to read {}: {e}", f.display()));
    }
    match text {
        Some(t) if t == "-" => read_stdin(),
        Some(t) if t.starts_with('@') && t.len() > 1 => {
            let path = PathBuf::from(&t[1..]);
            fs::read_to_string(&path).map_err(|e| format!("failed to read {}: {e}", path.display()))
        }
        Some(t) => Ok(t),
        None => read_stdin(),
    }
}

fn build_request(
    symbology: &str,
    text: &str,
    options: Option<&str>,
) -> Result<serde_json::Value, String> {
    let mut obj = match options {
        Some(o) if !o.trim().is_empty() => {
            let v: serde_json::Value =
                serde_json::from_str(o).map_err(|e| format!("invalid --options JSON: {e}"))?;
            match v {
                serde_json::Value::Object(m) => m,
                _ => return Err("--options must be a JSON object".into()),
            }
        }
        _ => serde_json::Map::new(),
    };
    obj.insert(
        "symbology".into(),
        serde_json::Value::String(symbology.to_string()),
    );
    obj.insert("text".into(), serde_json::Value::String(text.to_string()));
    Ok(serde_json::Value::Object(obj))
}

fn write_output(bytes: &[u8], output: &Option<PathBuf>, binary: bool) -> Result<(), String> {
    match output {
        Some(path) => {
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    let _ = fs::create_dir_all(parent);
                }
            }
            fs::write(path, bytes).map_err(|e| format!("failed to write {}: {e}", path.display()))
        }
        None => {
            if binary {
                return Err("binary output requires --output <file>".into());
            }
            let mut out = io::stdout();
            out.write_all(bytes).map_err(|e| e.to_string())?;
            if !bytes.ends_with(b"\n") {
                out.write_all(b"\n").map_err(|e| e.to_string())?;
            }
            Ok(())
        }
    }
}

fn run() -> Result<(), String> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Symbologies => {
            for id in symbolgen::SYMBOLOGY_NAMES {
                println!("{id}");
            }
            Ok(())
        }
        Commands::Profiles => {
            println!("{}", symbolgen::payload::list_profiles());
            Ok(())
        }
        Commands::Templates => {
            let catalog = symbolgen::template_catalog();
            let json = serde_json::to_string_pretty(&catalog).map_err(|e| e.to_string())?;
            write_output(json.as_bytes(), &None, false)
        }
        Commands::Marks => {
            let catalog = symbolgen::mark_catalog();
            let json = serde_json::to_string_pretty(&catalog).map_err(|e| e.to_string())?;
            write_output(json.as_bytes(), &None, false)
        }
        Commands::Template {
            template,
            request,
            format,
            output,
        } => {
            let req = read_input(request, None)?;
            match format {
                DocFormat::Png => {
                    let png = symbolgen::template_png(&template, &req)?;
                    write_output(&png, &output, true)
                }
                DocFormat::Pdf => {
                    let pdf = symbolgen::template_pdf(&template, &req)?;
                    write_output(&pdf, &output, true)
                }
                DocFormat::Json => {
                    let meta = symbolgen::template_meta(&template, &req)?;
                    let json = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
                    write_output(json.as_bytes(), &output, false)
                }
            }
        }
        Commands::Mark {
            kind,
            request,
            format,
            output,
        } => {
            let req = read_input(request, None)?;
            match format {
                DocFormat::Png => {
                    let png = symbolgen::mark_png(&kind, &req)?;
                    write_output(&png, &output, true)
                }
                DocFormat::Pdf => {
                    let pdf = symbolgen::mark_pdf(&kind, &req)?;
                    write_output(&pdf, &output, true)
                }
                DocFormat::Json => {
                    let meta = symbolgen::mark_meta(&kind, &req)?;
                    let json = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
                    write_output(json.as_bytes(), &output, false)
                }
            }
        }
        Commands::ArtQr {
            request,
            format,
            output,
        } => {
            let req = read_input(request, None)?;
            match format {
                DocFormat::Png => {
                    let png = symbolgen::art_qr_png(&req)?;
                    write_output(&png, &output, true)
                }
                DocFormat::Pdf => Err("art QR supports --format png or --format json only".into()),
                DocFormat::Json => {
                    let meta = symbolgen::art_qr_meta(&req)?;
                    let json = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
                    write_output(json.as_bytes(), &output, false)
                }
            }
        }
        Commands::Encode {
            symbology,
            text,
            options,
            format,
            output,
        } => {
            let text = if text == "-" { read_stdin()? } else { text };
            let request = build_request(&symbology, &text, options.as_deref())?;
            let req_json = request.to_string();
            match format {
                OutputFormat::Png => {
                    let png = symbolgen::render_request_png(&req_json)?;
                    write_output(&png, &output, true)
                }
                OutputFormat::Svg => {
                    let svg = symbolgen::render_request_svg(&req_json)?;
                    write_output(svg.as_bytes(), &output, false)
                }
                OutputFormat::Json => {
                    let symbol = symbolgen::encode_request_json(&req_json)?;
                    let json = serde_json::to_string_pretty(&symbol).map_err(|e| e.to_string())?;
                    write_output(json.as_bytes(), &output, false)
                }
                OutputFormat::Matrix => {
                    let matrix = symbolgen::module_matrix_json(&req_json)?;
                    let json = serde_json::json!({
                        "width": matrix.width,
                        "height": matrix.height,
                        "modules": matrix.modules
                    })
                    .to_string();
                    write_output(json.as_bytes(), &output, false)
                }
            }
        }
        Commands::Dataset { action } => match action {
            DatasetAction::Barcode {
                seed,
                samples,
                symbols,
                symbology,
                payload,
                preset,
                degradations,
                backgrounds,
                zip,
                out,
                generated,
            } => {
                let (preset_symbols, difficulty, mut ranges) =
                    symbolgen_synth::barcode::preset_degradations(&preset)
                        .ok_or_else(|| format!("unknown preset: {preset}"))?;
                if let Some(json) = degradations {
                    ranges = serde_json::from_str(&json)
                        .map_err(|e| format!("invalid --degradations JSON: {e}"))?;
                }
                let spec = symbolgen_synth::barcode::BarcodeSpec {
                    seed,
                    samples,
                    symbols: symbols.unwrap_or(preset_symbols),
                    symbology,
                    payload,
                    pool: Vec::new(),
                    symbologies: Vec::new(),
                    difficulty,
                    degradations: ranges,
                    background_names: Vec::new(),
                    generated,
                };
                let mut dataset = symbolgen_synth::barcode::BarcodeDataset::new(spec);
                if let Some(dir) = backgrounds {
                    for name in symbolgen_synth::barcode::BACKGROUND_NAMES {
                        for ext in ["webp", "png"] {
                            let path = dir.join(format!("{name}.{ext}"));
                            if path.is_file() {
                                let bytes = fs::read(&path).map_err(|e| {
                                    format!("failed to read {}: {e}", path.display())
                                })?;
                                dataset.set_background(name, bytes);
                                break;
                            }
                        }
                    }
                }
                let count = dataset.sample_count();
                let has_out = out.is_some();
                if let Some(dir) = out {
                    fs::create_dir_all(&dir)
                        .map_err(|e| format!("failed to create {}: {e}", dir.display()))?;
                    for index in 0..count {
                        let png = dataset.sample_png(index)?;
                        let name = dataset.sample_name(index);
                        fs::write(dir.join(name), png)
                            .map_err(|e| format!("failed to write sample: {e}"))?;
                    }
                    let annotation = dataset.annotations_value()?;
                    let text =
                        serde_json::to_string_pretty(&annotation).map_err(|e| e.to_string())?;
                    fs::write(dir.join("annotations.json"), text)
                        .map_err(|e| format!("failed to write annotations.json: {e}"))?;
                }
                if let Some(zip_path) = zip {
                    let bytes = dataset.build_zip()?;
                    if let Some(parent) = zip_path.parent() {
                        if !parent.as_os_str().is_empty() {
                            let _ = fs::create_dir_all(parent);
                        }
                    }
                    fs::write(&zip_path, bytes)
                        .map_err(|e| format!("failed to write {}: {e}", zip_path.display()))?;
                    println!(
                        "wrote {} ({} images, seed hash 0x{:08x})",
                        zip_path.display(),
                        count,
                        dataset.base_seed()
                    );
                } else if !has_out {
                    let bytes = dataset.build_zip()?;
                    let default_path = PathBuf::from("symbolgen-barcode-dataset.zip");
                    fs::write(&default_path, bytes)
                        .map_err(|e| format!("failed to write dataset ZIP: {e}"))?;
                    println!(
                        "wrote {} ({} images, seed hash 0x{:08x})",
                        default_path.display(),
                        count,
                        dataset.base_seed()
                    );
                } else {
                    println!("wrote {count} images and annotations.json");
                }
                Ok(())
            }
        },
        Commands::Payload { action } => match action {
            PayloadAction::Validate {
                profile,
                fields,
                input,
            } => {
                let raw = read_input(fields, input)?;
                let value: serde_json::Value =
                    serde_json::from_str(&raw).map_err(|e| format!("invalid fields JSON: {e}"))?;
                let result = symbolgen::payload::validate_payload(&profile, &value);
                println!(
                    "{}",
                    serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
                );
                Ok(())
            }
            PayloadAction::Build {
                profile,
                fields,
                input,
            } => {
                let raw = read_input(fields, input)?;
                let value: serde_json::Value =
                    serde_json::from_str(&raw).map_err(|e| format!("invalid fields JSON: {e}"))?;
                let payload = symbolgen::payload::build_payload(&profile, &value)?;
                println!("{payload}");
                Ok(())
            }
            PayloadAction::Parse {
                profile,
                raw,
                input,
            } => {
                let text = read_input(raw, input)?;
                let result = symbolgen::payload::parse_payload(&profile, &text);
                println!(
                    "{}",
                    serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
                );
                Ok(())
            }
            PayloadAction::Fix { fields, fix } => {
                let f: serde_json::Value = serde_json::from_str(&fields)
                    .map_err(|e| format!("invalid fields JSON: {e}"))?;
                let x: serde_json::Value =
                    serde_json::from_str(&fix).map_err(|e| format!("invalid fix JSON: {e}"))?;
                let out = symbolgen::payload::apply_fix(&f, &x);
                println!(
                    "{}",
                    serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?
                );
                Ok(())
            }
        },
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
