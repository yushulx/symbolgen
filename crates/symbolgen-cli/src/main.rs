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
    /// List supported symbology names.
    Symbologies,
    /// List supported structured payload profiles.
    Profiles,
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
            let ids = [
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
                "code32",
                "postnet",
                "planet",
                "onecode",
                "kix",
                "auspost",
                "patch",
            ];
            for id in ids {
                println!("{id}");
            }
            Ok(())
        }
        Commands::Profiles => {
            println!("{}", symbolgen::payload::list_profiles());
            Ok(())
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
