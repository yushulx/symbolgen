//! Barcode stress-test dataset generator.
//!
//! Composes one or more encoded symbols onto a synthetic background, applies a
//! configurable set of capture degradations, and records the computed
//! ground-truth corners for every symbol in the `barcode-benchmark/1.0` schema.

use crate::geom::{
    affine_inverse, apply_h, bounding_box, clip_to_rect, mat_identity, multiply_h, polygon_area,
    preserves_shape, rectangle, rotated_extent, rotation_about, solve_quad, Pt,
};
use crate::image::{
    add_noise, blit_transformed, blur_rgb, contrast, dark_bounds, decode_background, draw_rotated,
    encode_png, fill_rect, glare, lighting, motion_blur, scale as scale_image, solid,
    warp_perspective,
};
use crate::rng::{hash_seed, pad_number, sample_seed, Rng};
use crate::zip::{build_zip, ZipEntry};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use symbolgen_core::{encode_with_options, EncodeOptions, SymbologyId};
use symbolgen_render::{render_rgba, RenderOptions, RgbaImage};

pub const MAX_SAMPLES: u32 = 60;
pub const MAX_SYMBOLS: u32 = 16;
const MAX_PAGE_SIDE: f64 = 2200.0;
const MIN_FRAME: f64 = 1.05;
const QUIET_ZONE_MODULES: u32 = 4;
const PAGE_MARGIN_MODULES: f64 = 8.0;
const BAR_HEIGHT_MODULES: f64 = 40.0;
const BAR_HEIGHT_MM: f64 = BAR_HEIGHT_MODULES * 25.4 / 72.0;

pub const SYMBOLOGY_IDS: [&str; 13] = [
    "qrcode",
    "pdf417",
    "datamatrix",
    "azteccode",
    "maxicode",
    "dotcode",
    "ean13",
    "code128",
    "code39",
    "interleaved2of5",
    "msi",
    "pharmacode",
    "rationalizedCodabar",
];

pub const BACKGROUND_NAMES: [&str; 36] = [
    "amber-poly-bag",
    "blue-plastic-wrap",
    "blue-tray-zip-pouch",
    "bottle-on-stone",
    "brushed-metal",
    "clear-clamshell",
    "concrete",
    "coral-carton",
    "corrugated-carton",
    "crumpled-receipt",
    "glossy-package",
    "gray-rubber-bin",
    "green-bag-terrazzo",
    "kraft-mailing-tube",
    "laptop-and-walnut",
    "luggage-fabric",
    "luggage-zipper",
    "maroon-cardboard",
    "mint-dispatch-tray",
    "mustard-envelope",
    "olive-canvas",
    "open-paper-bag",
    "overlapping-paper",
    "paper-on-ceramic",
    "parcel-conveyor",
    "parcel-on-blue-steel",
    "pharmacy-blister-packs",
    "pink-bubble-mailer",
    "polyethylene-film",
    "red-retail-box",
    "sage-tissue",
    "silver-mailer",
    "taped-carton",
    "teal-plastic-tub",
    "warehouse-shelf",
    "white-storage-tote",
];

const PAPER_COLORS: [&str; 5] = ["ffffff", "f3ebdb", "efeee8", "e6eced", "f5edd5"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Worse {
    High,
    Low,
    Symmetric,
}

struct DegradationDef {
    id: &'static str,
    min: f64,
    max: f64,
    integer: bool,
    worse: Worse,
    symbol_scope: bool,
}

const DEGRADATIONS: [DegradationDef; 14] = [
    DegradationDef {
        id: "module",
        min: 2.0,
        max: 6.0,
        integer: true,
        worse: Worse::High,
        symbol_scope: false,
    },
    DegradationDef {
        id: "frame",
        min: 1.2,
        max: 4.0,
        integer: false,
        worse: Worse::High,
        symbol_scope: false,
    },
    DegradationDef {
        id: "rotate",
        min: -25.0,
        max: 25.0,
        integer: false,
        worse: Worse::Symmetric,
        symbol_scope: false,
    },
    DegradationDef {
        id: "tilt",
        min: -180.0,
        max: 180.0,
        integer: false,
        worse: Worse::Symmetric,
        symbol_scope: true,
    },
    DegradationDef {
        id: "persp",
        min: 0.0,
        max: 0.18,
        integer: false,
        worse: Worse::Low,
        symbol_scope: false,
    },
    DegradationDef {
        id: "crop",
        min: 0.4,
        max: 1.0,
        integer: false,
        worse: Worse::High,
        symbol_scope: false,
    },
    DegradationDef {
        id: "blur",
        min: 0.0,
        max: 3.0,
        integer: false,
        worse: Worse::Low,
        symbol_scope: false,
    },
    DegradationDef {
        id: "motion",
        min: 0.0,
        max: 12.0,
        integer: false,
        worse: Worse::Low,
        symbol_scope: false,
    },
    DegradationDef {
        id: "contrast",
        min: 0.48,
        max: 1.0,
        integer: false,
        worse: Worse::High,
        symbol_scope: false,
    },
    DegradationDef {
        id: "noise",
        min: 0.0,
        max: 30.0,
        integer: false,
        worse: Worse::Low,
        symbol_scope: false,
    },
    DegradationDef {
        id: "light",
        min: 0.0,
        max: 0.7,
        integer: false,
        worse: Worse::Low,
        symbol_scope: false,
    },
    DegradationDef {
        id: "glare",
        min: 0.0,
        max: 0.6,
        integer: false,
        worse: Worse::Low,
        symbol_scope: false,
    },
    DegradationDef {
        id: "occlusion",
        min: 0.0,
        max: 0.16,
        integer: false,
        worse: Worse::Low,
        symbol_scope: false,
    },
    DegradationDef {
        id: "scale",
        min: 0.5,
        max: 1.0,
        integer: false,
        worse: Worse::High,
        symbol_scope: false,
    },
];

fn format_for(symbology: &str) -> &'static str {
    match symbology {
        "qrcode" => "QR_CODE",
        "pdf417" => "PDF417",
        "datamatrix" => "DATAMATRIX",
        "azteccode" => "AZTEC",
        "maxicode" => "MAXICODE",
        "dotcode" => "DOTCODE",
        "ean13" => "EAN_13",
        "code128" => "CODE_128",
        "code39" => "CODE_39",
        "interleaved2of5" => "ITF",
        "msi" => "MSI_CODE",
        "pharmacode" => "PHARMACODE_ONE_TRACK",
        "rationalizedCodabar" => "CODABAR",
        _ => "UNKNOWN",
    }
}

fn is_matrix_code(symbology: &str) -> bool {
    matches!(
        symbology,
        "qrcode" | "datamatrix" | "azteccode" | "maxicode" | "dotcode"
    )
}

fn ean13_check_digit(twelve: &str) -> char {
    let mut sum = 0u32;
    for (i, c) in twelve.chars().take(12).enumerate() {
        let d = c.to_digit(10).unwrap_or(0);
        sum += d * if i % 2 == 0 { 1 } else { 3 };
    }
    char::from_digit((10 - (sum % 10)) % 10, 10).unwrap_or('0')
}

fn msi_check_digit(text: &str) -> char {
    let mut sum = 0u32;
    let mut double = true;
    for c in text.chars().rev() {
        let mut d = c.to_digit(10).unwrap_or(0);
        if double {
            d *= 2;
            if d > 9 {
                d -= 9;
            }
        }
        sum += d;
        double = !double;
    }
    char::from_digit((10 - (sum % 10)) % 10, 10).unwrap_or('0')
}

fn serial_payload(rng: &mut Rng, serial: u32) -> String {
    format!("DS-{}-{}", pad_number(serial, 4), rng.digits(4))
}

fn make_payload(symbology: &str, rng: &mut Rng, serial: u32, used: &HashSet<String>) -> String {
    let mut attempt = 0;
    loop {
        let payload = match symbology {
            "ean13" => rng.digits(12),
            "code39" => format!("DS-{}{}", pad_number(serial, 4), rng.digits(3)),
            "interleaved2of5" => rng.digits(14),
            "msi" => rng.digits(10),
            "pharmacode" => (3 + (rng.next_f64() * 131_068.0).floor() as u32).to_string(),
            "rationalizedCodabar" => format!("A{}B", rng.digits(10)),
            _ => serial_payload(rng, serial),
        };
        attempt += 1;
        if !used.contains(&payload) || attempt >= 30 {
            return payload;
        }
    }
}

fn expected_value(symbology: &str, payload: &str) -> String {
    match symbology {
        "ean13" => {
            if payload.chars().count() == 13 {
                payload.to_string()
            } else {
                format!("{}{}", payload, ean13_check_digit(payload))
            }
        }
        "interleaved2of5" => {
            if payload.chars().count() % 2 == 1 {
                format!("0{payload}")
            } else {
                payload.to_string()
            }
        }
        "msi" => format!("{}{}", payload, msi_check_digit(payload)),
        "rationalizedCodabar" => {
            let chars: Vec<char> = payload.chars().collect();
            if chars.len() >= 2 {
                chars[1..chars.len() - 1].iter().collect()
            } else {
                payload.to_string()
            }
        }
        _ => payload.to_string(),
    }
}

/// Encodes and renders one stress-test symbol, matching the page's render options.
fn encode_symbol(
    symbology: &str,
    text: &str,
    scale: f64,
    paper: Option<&str>,
) -> Result<RgbaImage, String> {
    let id = SymbologyId::from_name(symbology)
        .ok_or_else(|| format!("unknown symbology: {symbology}"))?;
    let mut enc = EncodeOptions::default();
    if symbology == "msi" {
        enc.include_check = Some(true);
    }
    let symbol =
        encode_with_options(id, text, &enc).map_err(|e| format!("encode {symbology}: {e}"))?;
    let matrix = is_matrix_code(symbology);
    let mut opts = RenderOptions::default();
    opts.scale = Some(if matrix { scale * 2.0 } else { scale });
    opts.paddingwidth = Some(if matrix {
        QUIET_ZONE_MODULES as f64 / 2.0
    } else {
        QUIET_ZONE_MODULES as f64
    });
    opts.paddingheight = opts.paddingwidth;
    opts.backgroundcolor = Some(paper.unwrap_or("ffffff").to_string());
    if !matrix {
        opts.height = Some(BAR_HEIGHT_MM);
    }
    Ok(render_rgba(&symbol, &opts))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BarcodeSpec {
    pub seed: String,
    pub samples: u32,
    pub symbols: u32,
    pub symbology: String,
    pub payload: String,
    pub pool: Vec<String>,
    pub symbologies: Vec<String>,
    pub difficulty: bool,
    pub degradations: BTreeMap<String, [f64; 2]>,
    #[serde(default)]
    pub background_names: Vec<String>,
    pub generated: Option<String>,
}

impl Default for BarcodeSpec {
    fn default() -> Self {
        Self {
            seed: "codepool".into(),
            samples: 1,
            symbols: 1,
            symbology: "mixed".into(),
            payload: String::new(),
            pool: Vec::new(),
            symbologies: Vec::new(),
            difficulty: false,
            degradations: BTreeMap::new(),
            background_names: Vec::new(),
            generated: None,
        }
    }
}

struct NormalizedSpec {
    seed: String,
    samples: u32,
    symbols: u32,
    symbology: String,
    payload: String,
    pool: Vec<String>,
    difficulty: bool,
    degradations: BTreeMap<String, [f64; 2]>,
    background_names: Vec<String>,
    generated: Option<String>,
}

impl BarcodeSpec {
    fn normalize(&self) -> NormalizedSpec {
        let payload = self.payload.trim().to_string();
        let symbology = if self.symbology.trim().is_empty() {
            "mixed".to_string()
        } else {
            self.symbology.clone()
        };
        let mut pool: Vec<String> = if symbology == "mixed" {
            SYMBOLOGY_IDS.iter().map(|s| s.to_string()).collect()
        } else {
            vec![symbology.clone()]
        };
        let narrowed = if !self.symbologies.is_empty() {
            Some(&self.symbologies)
        } else if !self.pool.is_empty() {
            Some(&self.pool)
        } else {
            None
        };
        if !payload.is_empty() {
            if let Some(list) = narrowed {
                let allowed: Vec<String> = SYMBOLOGY_IDS
                    .iter()
                    .filter(|id| list.iter().any(|x| x == *id))
                    .map(|s| s.to_string())
                    .collect();
                if !allowed.is_empty() {
                    pool = allowed;
                }
            }
        }
        let background_names = if self.background_names.is_empty() {
            BACKGROUND_NAMES.iter().map(|s| s.to_string()).collect()
        } else {
            self.background_names.clone()
        };
        NormalizedSpec {
            seed: self.seed.clone(),
            samples: self.samples.clamp(1, MAX_SAMPLES),
            symbols: self.symbols.clamp(1, MAX_SYMBOLS),
            symbology,
            payload,
            pool,
            difficulty: self.difficulty,
            degradations: self.degradations.clone(),
            background_names,
            generated: self.generated.clone(),
        }
    }
}

/// One generated barcode-stress sample.
#[derive(Debug, Clone)]
pub struct BarcodeSample {
    pub index: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub png: Vec<u8>,
    pub background: String,
    pub degradations: Map<String, Value>,
    pub barcodes: Vec<Value>,
    pub applied: BTreeMap<String, Option<f64>>,
    pub crop_requested: f64,
    pub frame_clamped: bool,
    pub frame_requested: f64,
    pub module_reduced: bool,
    pub module_requested: f64,
    pub pixels_per_module: f64,
}

fn neutral_value(def: &DegradationDef, range: &[f64; 2]) -> f64 {
    match def.worse {
        Worse::High => range[1],
        Worse::Symmetric => 0.0f64.clamp(range[0].min(range[1]), range[0].max(range[1])),
        Worse::Low => range[0],
    }
}

fn severity_of(def: &DegradationDef, range: Option<&[f64; 2]>, value: f64) -> f64 {
    let Some(range) = range else { return 0.0 };
    let neutral = neutral_value(def, range);
    let denom = (range[0] - neutral).abs().max((range[1] - neutral).abs());
    if denom <= 0.0 {
        0.0
    } else {
        (value - neutral).abs() / denom
    }
}

fn draw_values(
    ranges: &BTreeMap<String, [f64; 2]>,
    rng: &mut Rng,
    use_difficulty: bool,
    strength: f64,
) -> (BTreeMap<String, Option<f64>>, f64) {
    let difficulty = (if use_difficulty { rng.next_f64() } else { 1.0 }) * strength;
    let mut applied: BTreeMap<String, Option<f64>> = BTreeMap::new();
    for def in &DEGRADATIONS {
        if def.symbol_scope || !ranges.contains_key(def.id) {
            applied.insert(def.id.to_string(), None);
            continue;
        }
        let range = ranges[def.id];
        let draw = rng.range(range[0], range[1]);
        let neutral = neutral_value(def, &range);
        let mut value = neutral + (draw - neutral) * difficulty;
        if def.integer {
            value = value.round();
        }
        applied.insert(
            def.id.to_string(),
            Some(value.clamp(def.min.min(def.max), def.min.max(def.max))),
        );
    }
    applied.insert("difficulty".into(), Some(difficulty));
    (applied, difficulty)
}

fn num_json(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 1e9 {
        json!(v as i64)
    } else {
        json!(v)
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn value_of(applied: &BTreeMap<String, Option<f64>>, id: &str, fallback: f64) -> f64 {
    applied.get(id).and_then(|v| *v).unwrap_or(fallback)
}

fn draw_perspective(corners: &[Pt; 4], strength: f64, rng: &mut Rng) -> ([Pt; 4], f64) {
    let bounds = bounding_box(corners);
    let mut offsets = [[0.0; 2]; 4];
    for off in &mut offsets {
        off[0] = rng.range(-bounds.w, bounds.w);
        off[1] = rng.range(-bounds.h, bounds.h);
    }
    let mut amount = strength;
    while amount > 0.005 {
        let quad = [
            [
                corners[0][0] + offsets[0][0] * amount,
                corners[0][1] + offsets[0][1] * amount,
            ],
            [
                corners[1][0] + offsets[1][0] * amount,
                corners[1][1] + offsets[1][1] * amount,
            ],
            [
                corners[2][0] + offsets[2][0] * amount,
                corners[2][1] + offsets[2][1] * amount,
            ],
            [
                corners[3][0] + offsets[3][0] * amount,
                corners[3][1] + offsets[3][1] * amount,
            ],
        ];
        if preserves_shape(&quad) {
            return (quad, amount);
        }
        amount *= 0.65;
    }
    (*corners, 0.0)
}

struct MeasuredSymbol {
    symbology: String,
    payload: String,
    expected: String,
    tilt: f64,
    paper: String,
    unit_width: f64,
    unit_height: f64,
}

struct DrawnSymbol {
    symbology: String,
    payload: String,
    expected: String,
    tilt: f64,
    width: u32,
    height: u32,
    image: RgbaImage,
    ink: (u32, u32, u32, u32), // x, y, w, h in pixels
    pitch_px: f64,
    matrix_code: bool,
}

struct PlacedSymbol {
    symbology: String,
    payload: String,
    expected: String,
    width: f64,
    height: f64,
    cx: f64,
    cy: f64,
    angle: f64,
    ink_quad: [Pt; 4],
    label_pts: [Pt; 4],
    pitch: f64,
    matrix_code: bool,
    occluded_fraction: f64,
}

impl PlacedSymbol {
    fn on_scene(&self, point: Pt) -> Pt {
        let u = point[0] - self.width / 2.0;
        let v = point[1] - self.height / 2.0;
        let cos = self.angle.cos();
        let sin = self.angle.sin();
        [u * cos - v * sin + self.cx, u * sin + v * cos + self.cy]
    }
}

/// Deterministic barcode stress dataset session.
pub struct BarcodeDataset {
    spec: NormalizedSpec,
    base_seed: u32,
    used: HashSet<String>,
    backgrounds: HashMap<String, Vec<u8>>,
    samples: Vec<Option<BarcodeSample>>,
}

impl BarcodeDataset {
    pub fn from_json(spec_json: &str) -> Result<Self, String> {
        let spec: BarcodeSpec =
            serde_json::from_str(spec_json).map_err(|e| format!("invalid barcode spec: {e}"))?;
        Ok(Self::new(spec))
    }

    pub fn new(spec: BarcodeSpec) -> Self {
        let normalized = spec.normalize();
        let base_seed = hash_seed(&normalized.seed);
        let count = normalized.samples as usize;
        Self {
            spec: normalized,
            base_seed,
            used: HashSet::new(),
            backgrounds: HashMap::new(),
            samples: vec![None; count],
        }
    }

    pub fn base_seed(&self) -> u32 {
        self.base_seed
    }

    pub fn sample_count(&self) -> usize {
        self.spec.samples as usize
    }

    pub fn set_background(&mut self, name: &str, bytes: Vec<u8>) {
        self.backgrounds.insert(name.to_string(), bytes);
    }

    pub fn sample_name(&self, index: usize) -> String {
        self.file_name(index as u32)
    }

    pub fn spec_json(&self) -> Value {
        json!({
            "seed": self.spec.seed,
            "seedHash": self.base_seed,
            "samples": self.spec.samples,
            "symbols": self.spec.symbols,
            "symbology": self.spec.symbology,
            "payload": self.spec.payload,
            "pool": self.spec.pool,
            "difficulty": self.spec.difficulty,
            "degradations": self.spec.degradations,
        })
    }

    fn file_name(&self, index: u32) -> String {
        format!(
            "barcode-stress-{:x}-{}.png",
            self.base_seed,
            pad_number(index + 1, 3)
        )
    }

    fn ensure_sample(&mut self, index: usize) -> Result<(), String> {
        if index >= self.samples.len() {
            return Err(format!("sample index {index} out of range"));
        }
        if self.samples[index].is_some() {
            return Ok(());
        }
        let mut used = self.used.clone();
        let mut generated: Option<BarcodeSample> = None;
        for strength in [1.0, 0.7, 0.45, 0.2, 0.0] {
            if let Some(sample) = self.render_candidate(index as u32, strength, &mut used)? {
                generated = Some(sample);
                break;
            }
        }
        let sample = generated
            .ok_or_else(|| format!("could not fit readable symbols in image {}", index + 1))?;
        for barcode in &sample.barcodes {
            if let Some(payload) = barcode.get("payload").and_then(|v| v.as_str()) {
                self.used.insert(payload.to_string());
            }
        }
        self.used = used;
        self.samples[index] = Some(sample);
        Ok(())
    }

    /// Imports a sample generated elsewhere (for example inside a Web Worker
    /// session) so `annotations_json` and `build_zip` reuse it without
    /// regenerating the image. `meta_json` must be the output of
    /// [`BarcodeDataset::sample_meta_json`] for the same index.
    pub fn import_sample(
        &mut self,
        index: usize,
        meta_json: &str,
        png: Vec<u8>,
    ) -> Result<(), String> {
        if index >= self.samples.len() {
            return Err(format!("sample index {index} out of range"));
        }
        let meta: Value = serde_json::from_str(meta_json)
            .map_err(|e| format!("invalid sample meta JSON: {e}"))?;
        let number = |key: &str| -> Result<f64, String> {
            meta.get(key)
                .and_then(Value::as_f64)
                .ok_or_else(|| format!("sample meta is missing numeric `{key}`"))
        };
        let name = meta
            .get("name")
            .and_then(Value::as_str)
            .ok_or("sample meta is missing `name`")?
            .to_string();
        let background = meta
            .get("background")
            .and_then(Value::as_str)
            .ok_or("sample meta is missing `background`")?
            .to_string();
        let degradations = meta
            .get("degradations")
            .and_then(Value::as_object)
            .cloned()
            .ok_or("sample meta is missing `degradations`")?;
        let barcodes = meta
            .get("barcodes")
            .and_then(Value::as_array)
            .cloned()
            .ok_or("sample meta is missing `barcodes`")?;
        let applied_map = meta
            .get("applied")
            .and_then(Value::as_object)
            .ok_or("sample meta is missing `applied`")?;
        let mut applied: BTreeMap<String, Option<f64>> = BTreeMap::new();
        for (key, value) in applied_map {
            applied.insert(key.clone(), value.as_f64());
        }
        let sample = BarcodeSample {
            index: index as u32,
            name,
            width: number("width")? as u32,
            height: number("height")? as u32,
            png,
            background,
            degradations,
            barcodes,
            applied,
            crop_requested: number("cropRequested")?,
            frame_clamped: meta
                .get("frameClamped")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            frame_requested: number("frameRequested")?,
            module_reduced: meta
                .get("moduleReduced")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            module_requested: number("moduleRequested")?,
            pixels_per_module: number("pixelsPerModule")?,
        };
        for barcode in &sample.barcodes {
            if let Some(payload) = barcode.get("payload").and_then(|v| v.as_str()) {
                self.used.insert(payload.to_string());
            }
        }
        self.samples[index] = Some(sample);
        Ok(())
    }

    /// Generates (or returns the cached) sample metadata as JSON.
    pub fn sample_meta_json(&mut self, index: usize) -> Result<String, String> {
        self.ensure_sample(index)?;
        let sample = self.samples[index].as_ref().unwrap();
        let mut applied = Map::new();
        for def in &DEGRADATIONS {
            match sample.applied.get(def.id).copied().flatten() {
                Some(v) => {
                    applied.insert(def.id.to_string(), num_json(v));
                }
                None => {
                    applied.insert(def.id.to_string(), Value::Null);
                }
            }
        }
        if let Some(Some(v)) = sample.applied.get("difficulty").copied() {
            applied.insert("difficulty".into(), num_json(v));
        }
        let meta = json!({
            "index": sample.index,
            "name": sample.name,
            "width": sample.width,
            "height": sample.height,
            "background": sample.background,
            "degradations": self.describe_applied(sample),
            "applied": applied,
            "barcodes": sample.barcodes,
            "pixelsPerModule": sample.pixels_per_module,
            "moduleSize": sample.applied.get("module").and_then(|v| *v).unwrap_or(0.0),
            "moduleRequested": sample.module_requested,
            "moduleReduced": sample.module_reduced,
            "frameClamped": sample.frame_clamped,
            "frameRequested": sample.frame_requested,
            "cropRequested": sample.crop_requested,
        });
        serde_json::to_string(&meta).map_err(|e| e.to_string())
    }

    /// PNG bytes of one generated sample.
    pub fn sample_png(&mut self, index: usize) -> Result<Vec<u8>, String> {
        self.ensure_sample(index)?;
        Ok(self.samples[index].as_ref().unwrap().png.clone())
    }

    /// Generates all samples and returns the `barcode-benchmark/1.0` annotation object.
    pub fn annotations_value(&mut self) -> Result<Value, String> {
        for i in 0..self.samples.len() {
            self.ensure_sample(i)?;
        }
        let mut images = Vec::with_capacity(self.samples.len());
        let mut total_barcodes = 0usize;
        for sample in self.samples.iter().flatten() {
            total_barcodes += sample.barcodes.len();
            let degradations = self.describe_applied(sample);
            images.push(json!({
                "file": sample.name,
                "width": sample.width,
                "height": sample.height,
                "background": sample.background,
                "degradations": degradations,
                "barcodes": sample.barcodes,
            }));
        }
        Ok(json!({
            "format": "barcode-benchmark/1.0",
            "dataset": "SymbolGen barcode stress test",
            "generated": self.spec.generated.clone().unwrap_or_default(),
            "total_images": images.len(),
            "total_barcodes": total_barcodes,
            "generator": {
                "tool": "symbolgen",
                "seed": self.spec.seed,
                "seed_hash": self.base_seed,
                "samples_requested": self.spec.samples,
                "symbols_per_image": self.spec.symbols,
                "symbology": self.spec.symbology,
                "payload": if self.spec.payload.is_empty() { Value::Null } else { json!(self.spec.payload) },
                "difficulty_factor": self.spec.difficulty,
                "notes": "The seed and settings reproduce the payloads, backgrounds, placements and effects. Degradation values describe the exported image. Symbol corners are in image pixels."
            },
            "images": images,
        }))
    }

    pub fn annotations_json(&mut self) -> Result<String, String> {
        let value = self.annotations_value()?;
        serde_json::to_string(&value).map_err(|e| e.to_string())
    }

    /// Builds a STORE-only ZIP containing all PNG samples and `annotations.json`.
    pub fn build_zip(&mut self) -> Result<Vec<u8>, String> {
        for i in 0..self.samples.len() {
            self.ensure_sample(i)?;
        }
        let annotation = self.annotations_value()?;
        let annotation_text =
            serde_json::to_string_pretty(&annotation).map_err(|e| e.to_string())?;
        let mut entries = Vec::with_capacity(self.samples.len() + 1);
        entries.push(ZipEntry {
            name: "annotations.json".into(),
            data: annotation_text.into_bytes(),
        });
        for sample in self.samples.iter().flatten() {
            entries.push(ZipEntry {
                name: sample.name.clone(),
                data: sample.png.clone(),
            });
        }
        build_zip(&entries)
    }

    fn describe_applied(&self, sample: &BarcodeSample) -> Map<String, Value> {
        let mut entries: Vec<(String, f64, f64)> = Vec::new();
        for def in &DEGRADATIONS {
            let Some(Some(value)) = sample.applied.get(def.id) else {
                continue;
            };
            let value = *value;
            let range = self.spec.degradations.get(def.id);
            let neutral = match def.id {
                "crop" | "contrast" | "scale" => 1.0,
                _ => 0.0,
            };
            if round2(value) == neutral {
                continue;
            }
            entries.push((
                def.id.to_string(),
                round2(value),
                severity_of(def, range, value),
            ));
        }
        entries.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
        let mut out = Map::new();
        for (id, value, _) in entries {
            out.insert(id, num_json(value));
        }
        if sample.crop_requested < value_of(&sample.applied, "crop", 1.0) {
            out.insert(
                "crop_requested".into(),
                num_json(round2(sample.crop_requested)),
            );
        }
        if sample.frame_clamped {
            out.insert(
                "frame_requested".into(),
                num_json(round2(sample.frame_requested)),
            );
        }
        if sample.module_reduced {
            out.insert(
                "module_requested".into(),
                num_json(round2(sample.module_requested)),
            );
        }
        let difficulty = value_of(&sample.applied, "difficulty", 1.0);
        if difficulty < 0.999 {
            out.insert("difficulty".into(), num_json(round2(difficulty)));
        }
        out
    }

    fn render_candidate(
        &self,
        index: u32,
        strength: f64,
        used: &mut HashSet<String>,
    ) -> Result<Option<BarcodeSample>, String> {
        let spec = &self.spec;
        let mut rng = Rng::new(sample_seed(self.base_seed, index));
        let (mut values, difficulty) =
            draw_values(&spec.degradations, &mut rng, spec.difficulty, strength);

        // Choose symbols and payloads.
        let mut symbols: Vec<(String, u32, String, String)> = Vec::new();
        for k in 0..spec.symbols {
            let symbology = if spec.pool.len() == 1 {
                spec.pool[0].clone()
            } else {
                spec.pool[rng.pick_index(spec.pool.len())].clone()
            };
            let serial = index * MAX_SYMBOLS + k + 1;
            symbols.push((symbology, serial, String::new(), String::new()));
        }
        for (symbology, serial, payload, expected) in &mut symbols {
            let text = if spec.payload.is_empty() {
                make_payload(symbology, &mut rng, *serial, used)
            } else {
                spec.payload.clone()
            };
            used.insert(text.clone());
            *expected = expected_value(symbology, &text);
            *payload = text;
        }

        // Per-symbol tilt.
        let mut widest_tilt = 0.0f64;
        let mut tilts = Vec::with_capacity(symbols.len());
        if let Some(range) = spec.degradations.get("tilt") {
            for _ in &symbols {
                let drawn = rng.range(range[0], range[1]) * difficulty;
                let tilt = (drawn.clamp(-180.0, 180.0) * 10.0).round() / 10.0;
                widest_tilt = widest_tilt.max(tilt.abs());
                tilts.push(tilt);
            }
            values.insert("tilt".into(), Some(widest_tilt));
        } else {
            tilts = vec![0.0; symbols.len()];
            values.insert("tilt".into(), None);
        }

        let module = value_of(&values, "module", 3.0).max(2.0);
        let frame = value_of(&values, "frame", 1.6);

        // Measure each symbol at scale 1.
        let mut measured: Vec<MeasuredSymbol> = Vec::with_capacity(symbols.len());
        for (i, (symbology, _, payload, expected)) in symbols.iter().enumerate() {
            let paper = PAPER_COLORS[rng.pick_index(PAPER_COLORS.len())].to_string();
            let probe = encode_symbol(symbology, payload, 1.0, None)?;
            let (rw, rh) = rotated_extent(probe.width as f64, probe.height as f64, tilts[i]);
            measured.push(MeasuredSymbol {
                symbology: symbology.clone(),
                payload: payload.clone(),
                expected: expected.clone(),
                tilt: tilts[i],
                paper,
                unit_width: rw,
                unit_height: rh,
            });
        }
        let unit_w = measured.iter().map(|m| m.unit_width).fold(0.0f64, f64::max);
        let unit_h = measured
            .iter()
            .map(|m| m.unit_height)
            .fold(0.0f64, f64::max);
        let n = measured.len();
        let mut cols = 1usize;
        for candidate in 2..=n {
            let cand_side =
                (candidate as f64 * unit_w).max(((n + candidate - 1) / candidate) as f64 * unit_h);
            let cur_side = (cols as f64 * unit_w).max(((n + cols - 1) / cols) as f64 * unit_h);
            if cand_side < cur_side {
                cols = candidate;
            }
        }
        let rows = (n + cols - 1) / cols;

        let extent = |m: f64, f: f64| {
            let cell_w = unit_w * m * f;
            let cell_h = unit_h * m * f;
            let margin = m * PAGE_MARGIN_MODULES;
            (
                cell_w,
                cell_h,
                margin,
                cols as f64 * unit_w * m * f + margin * 2.0,
                rows as f64 * unit_h * m * f + margin * 2.0,
            )
        };
        let over_cap = |m: f64, f: f64| {
            let (_, _, _, w, h) = extent(m, f);
            w.max(h) > MAX_PAGE_SIDE
        };
        let max_frame_for = |m: f64| -> f64 {
            let widest = (cols as f64 * unit_w * m).max(rows as f64 * unit_h * m);
            if widest <= 0.0 {
                f64::INFINITY
            } else {
                (MAX_PAGE_SIDE - m * PAGE_MARGIN_MODULES * 2.0) / widest
            }
        };

        let mut used_module = module;
        let mut used_frame = frame;
        let mut module_reduced = false;
        let mut frame_clamped = false;
        if over_cap(used_module, used_frame) {
            let max_frame = max_frame_for(used_module);
            if max_frame < used_frame {
                used_frame = MIN_FRAME.max(max_frame);
                frame_clamped = true;
            }
        }
        if over_cap(used_module, used_frame) {
            let per_module = (cols as f64 * unit_w * used_frame + PAGE_MARGIN_MODULES * 2.0)
                .max(rows as f64 * unit_h * used_frame + PAGE_MARGIN_MODULES * 2.0);
            used_module = 2.0f64.max(module.min((MAX_PAGE_SIDE / per_module).floor()));
            module_reduced = used_module < module;
            if module_reduced {
                used_frame = MIN_FRAME.max(frame.min(max_frame_for(used_module)));
                frame_clamped = used_frame < frame;
            }
        }
        if over_cap(used_module, used_frame) {
            return Ok(None);
        }
        let (cell_w, cell_h, margin, layout_w, layout_h) = extent(used_module, used_frame);
        let page_w = layout_w.round().max(1.0) as u32;
        let page_h = layout_h.round().max(1.0) as u32;

        // Render at the chosen module size.
        let mut drawn: Vec<DrawnSymbol> = Vec::with_capacity(n);
        for m in &measured {
            let image = encode_symbol(&m.symbology, &m.payload, used_module, Some(&m.paper))?;
            let bounds = dark_bounds(&image)
                .ok_or_else(|| format!("symbol {} rendered no dark modules", m.symbology))?;
            let (x, y, x_end, y_end) = bounds;
            let matrix_code = is_matrix_code(&m.symbology);
            let pitch_px = if m.symbology == "maxicode" {
                (x_end - x) as f64 / 30.0
            } else if matrix_code {
                used_module * 2.0
            } else {
                used_module
            };
            drawn.push(DrawnSymbol {
                symbology: m.symbology.clone(),
                payload: m.payload.clone(),
                expected: m.expected.clone(),
                tilt: m.tilt,
                width: image.width,
                height: image.height,
                image,
                ink: (x, y, x_end - x, y_end - y),
                pitch_px,
                matrix_code,
            });
        }
        values.insert("module".into(), Some(used_module));
        values.insert("frame".into(), Some(used_frame));

        // Compose the scene.
        let mut scene = solid(page_w, page_h, [255, 255, 255, 255]);
        let bg_name = spec.background_names[rng.pick_index(spec.background_names.len())].clone();
        self.paint_background(&mut scene, &bg_name, &mut rng)?;

        let mut placed: Vec<PlacedSymbol> = Vec::with_capacity(n);
        let occlusion_value = value_of(&values, "occlusion", 0.0) * strength;
        let occluded_index = rng.pick_index(drawn.len());
        let mut applied_occlusion = 0.0f64;
        for (i, symbol) in drawn.iter_mut().enumerate() {
            let col = i % cols;
            let row = i / cols;
            let cell_x = margin + col as f64 * cell_w;
            let cell_y = margin + row as f64 * cell_h;
            let (box_w, box_h) =
                rotated_extent(symbol.width as f64, symbol.height as f64, symbol.tilt);
            let jitter_x =
                (rng.next_f64() * 2.0 - 1.0) * (cell_w * 0.11).min((cell_w - box_w) / 2.0).max(0.0);
            let jitter_y =
                (rng.next_f64() * 2.0 - 1.0) * (cell_h * 0.11).min((cell_h - box_h) / 2.0).max(0.0);
            let mut x = (cell_x + (cell_w - box_w) / 2.0 + jitter_x).round();
            let mut y = (cell_y + (cell_h - box_h) / 2.0 + jitter_y).round();
            x = x.clamp(0.0, (page_w as f64 - box_w).max(0.0));
            y = y.clamp(0.0, (page_h as f64 - box_h).max(0.0));
            let cx = x + box_w / 2.0;
            let cy = y + box_h / 2.0;
            let angle = symbol.tilt.to_radians();

            let mut occluded_fraction = 0.0f64;
            if i == occluded_index && occlusion_value >= 0.01 {
                let (ix, iy, iw, ih) = symbol.ink;
                let x0 = ix as f64;
                let y0 = iy as f64;
                let w = iw as f64;
                let h = ih as f64;
                let inset = if symbol.symbology == "qrcode" {
                    symbol.pitch_px * 8.0
                } else {
                    h * 0.16
                };
                let patch_h = (h * (occlusion_value.sqrt())).min(h - 2.0 * inset).max(0.0);
                if patch_h >= 1.0 {
                    let patch_w = w * occlusion_value.sqrt();
                    let left = x0 + rng.range(0.1, 0.9) * (w - patch_w);
                    let top = y0 + inset + rng.next_f64() * (h - 2.0 * inset - patch_h);
                    let color = if rng.next_f64() < 0.5 {
                        [0xd5, 0xd0, 0xc3, 255]
                    } else {
                        [0x93, 0x97, 0x98, 255]
                    };
                    fill_rect(&mut symbol.image, left, top, patch_w, patch_h, color);
                    let ink_w = w;
                    let ink_h = h;
                    occluded_fraction = (patch_w * patch_h) / (ink_w * ink_h);
                    applied_occlusion = occluded_fraction;
                }
            }
            draw_rotated(&mut scene, &symbol.image, cx, cy, angle);
            let (ix, iy, iw, ih) = symbol.ink;
            let ink_src = [
                [ix as f64, iy as f64],
                [(ix + iw) as f64, iy as f64],
                [(ix + iw) as f64, (iy + ih) as f64],
                [ix as f64, (iy + ih) as f64],
            ];
            let label_src = rectangle(0.0, 0.0, symbol.width as f64, symbol.height as f64);
            let place = |point: Pt| -> Pt {
                let u = point[0] - symbol.width as f64 / 2.0;
                let v = point[1] - symbol.height as f64 / 2.0;
                let cos = angle.cos();
                let sin = angle.sin();
                [u * cos - v * sin + cx, u * sin + v * cos + cy]
            };
            placed.push(PlacedSymbol {
                symbology: symbol.symbology.clone(),
                payload: symbol.payload.clone(),
                expected: symbol.expected.clone(),
                width: symbol.width as f64,
                height: symbol.height as f64,
                cx,
                cy,
                angle,
                ink_quad: ink_src.map(place),
                label_pts: label_src.map(place),
                pitch: symbol.pitch_x(),
                matrix_code: symbol.matrix_code,
                occluded_fraction,
            });
        }

        // Soften even fixed ranges when a candidate loses its edges.
        for id in [
            "rotate", "persp", "blur", "motion", "noise", "light", "glare",
        ] {
            if let Some(Some(v)) = values.get_mut(id) {
                *v *= strength;
            }
        }
        for id in ["crop", "contrast", "scale"] {
            if let Some(Some(v)) = values.get_mut(id) {
                *v = 1.0 - (1.0 - *v) * strength;
            }
        }
        if let Some(Some(_)) = values.get("occlusion") {
            values.insert("occlusion".into(), Some(applied_occlusion));
        }
        lighting(&mut scene, value_of(&values, "light", 0.0), &mut rng);
        glare(&mut scene, value_of(&values, "glare", 0.0), &mut rng);
        contrast(&mut scene, value_of(&values, "contrast", 1.0));

        // Geometry.
        let rotate_deg = value_of(&values, "rotate", 0.0);
        let persp = value_of(&values, "persp", 0.0);
        let crop_original = value_of(&values, "crop", 1.0);
        let radians = rotate_deg.to_radians();
        let corners = rectangle(0.0, 0.0, page_w as f64, page_h as f64);
        let (distorted, amount) = draw_perspective(&corners, persp, &mut rng);
        if let Some(Some(v)) = values.get_mut("persp") {
            *v = amount;
        }
        if !preserves_shape(&corners) {
            return Ok(None);
        }
        let perspective = match solve_quad(&corners, &distorted) {
            Some(m) => m,
            None => return Ok(None),
        };
        let turn = rotation_about(
            radians,
            page_w as f64 / 2.0,
            page_h as f64 / 2.0,
            page_w as f64 / 2.0,
            page_h as f64 / 2.0,
        );
        let spun = multiply_h(&turn, &perspective);
        let frame_corners: Vec<Pt> = corners.iter().map(|p| apply_h(&spun, p[0], p[1])).collect();
        let frame_bounds = bounding_box(&frame_corners);
        let content_pts: Vec<Pt> = placed
            .iter()
            .flat_map(|s| s.label_pts.iter().map(|p| apply_h(&spun, p[0], p[1])))
            .collect();
        let content = bounding_box(&content_pts);
        let crop_w = 64.0f64
            .max((frame_bounds.w * crop_original).ceil())
            .max(content.w.ceil() + 16.0);
        let crop_h = 64.0f64
            .max((frame_bounds.h * crop_original).ceil())
            .max(content.h.ceil() + 16.0);
        if let Some(Some(v)) = values.get_mut("crop") {
            *v = (crop_w / frame_bounds.w)
                .max(crop_h / frame_bounds.h)
                .min(1.0);
        }
        let offset_x = (rng.next_f64() * 2.0 - 1.0)
            * 0.0f64.max(((frame_bounds.w - crop_w) / 2.0).min((crop_w - content.w) / 2.0 - 8.0));
        let offset_y = (rng.next_f64() * 2.0 - 1.0)
            * 0.0f64.max(((frame_bounds.h - crop_h) / 2.0).min((crop_h - content.h) / 2.0 - 8.0));
        let shift = [
            1.0,
            0.0,
            (crop_w - content.w) / 2.0 - content.x + offset_x,
            0.0,
            1.0,
            (crop_h - content.h) / 2.0 - content.y + offset_y,
            0.0,
            0.0,
            1.0,
        ];
        let affine = multiply_h(&shift, &turn);
        let matrix = multiply_h(&affine, &perspective);
        let inverse_persp = match solve_quad(&distorted, &corners) {
            Some(m) => m,
            None => return Ok(None),
        };
        let inverse = multiply_h(&inverse_persp, &affine_inverse(&affine));

        let project = |symbol: &PlacedSymbol, local: Pt| -> Pt {
            let scene_point = symbol.on_scene(local);
            apply_h(&matrix, scene_point[0], scene_point[1])
        };
        let mut pitch = f64::INFINITY;
        for symbol in &placed {
            let projected_quad = symbol.ink_quad.map(|p| project(symbol, p));
            if !preserves_shape(&projected_quad) {
                return Ok(None);
            }
            let mut min_pitch = f64::INFINITY;
            for &point in &symbol.ink_quad {
                let start = project(symbol, point);
                let right = project(symbol, [point[0] + symbol.pitch, point[1]]);
                min_pitch = min_pitch
                    .min(((right[0] - start[0]).powi(2) + (right[1] - start[1]).powi(2)).sqrt());
                if symbol.matrix_code {
                    let down = project(symbol, [point[0], point[1] + symbol.pitch]);
                    min_pitch = min_pitch
                        .min(((down[0] - start[0]).powi(2) + (down[1] - start[1]).powi(2)).sqrt());
                }
            }
            pitch = pitch.min(min_pitch);
        }
        if !pitch.is_finite() || pitch < 1.25 {
            return Ok(None);
        }
        let out_w = (crop_w.round() as i64).max(1) as u32;
        let out_h = (crop_h.round() as i64).max(1) as u32;
        let warped = warp_perspective(&scene, out_w, out_h, &inverse);

        let mut image = warped;
        if let Some(Some(blur)) = values.get("blur") {
            let blur_v = blur.min(pitch * 0.48);
            values.insert("blur".into(), Some(blur_v));
            blur_rgb(&mut image, blur_v);
        }
        let motion_v = value_of(&values, "motion", 0.0);
        if motion_v >= 1.0 {
            let m = motion_v.min(pitch * 2.0);
            values.insert("motion".into(), Some(m));
            image = motion_blur(&image, m, rng.next_f64() * std::f64::consts::TAU);
        }
        add_noise(&mut image, value_of(&values, "noise", 0.0), &mut rng);
        if let Some(Some(sc)) = values.get_mut("scale") {
            *sc = (*sc).min(1.0).max(1.25 / pitch);
        }
        let final_image = scale_image(&image, value_of(&values, "scale", 1.0));
        let scale_x = final_image.width as f64 / image.width as f64;
        let scale_y = final_image.height as f64 / image.height as f64;
        let final_point = |symbol: &PlacedSymbol, point: Pt| -> Pt {
            let p = project(symbol, point);
            [p[0] * scale_x, p[1] * scale_y]
        };
        let mut barcodes = Vec::with_capacity(placed.len());
        for symbol in &placed {
            let points: Vec<Vec<f64>> = symbol
                .ink_quad
                .iter()
                .map(|&p| {
                    let q = final_point(symbol, p);
                    vec![round1(q[0]), round1(q[1])]
                })
                .collect();
            barcodes.push(json!({
                "text": symbol.expected,
                "payload": symbol.payload,
                "format": format_for(&symbol.symbology),
                "symbology": symbol.symbology,
                "visible": 1.0 - symbol.occluded_fraction,
                "points": points,
            }));
        }

        let png = encode_png(&final_image)?;
        let mut degradations = Map::new();
        for def in &DEGRADATIONS {
            if let Some(Some(v)) = values.get(def.id) {
                degradations.insert(def.id.to_string(), json!(v));
            } else {
                degradations.insert(def.id.to_string(), Value::Null);
            }
        }
        degradations.insert("difficulty".into(), json!(difficulty));
        Ok(Some(BarcodeSample {
            index,
            name: self.file_name(index),
            width: final_image.width,
            height: final_image.height,
            png,
            background: bg_name,
            degradations,
            barcodes,
            applied: values,
            crop_requested: crop_original,
            frame_clamped,
            frame_requested: frame,
            module_reduced,
            module_requested: module,
            pixels_per_module: pitch * scale_x.min(scale_y),
        }))
    }

    fn paint_background(
        &self,
        canvas: &mut RgbaImage,
        name: &str,
        rng: &mut Rng,
    ) -> Result<(), String> {
        let scale_factor_extra = rng.range(1.0, 1.3);
        let x_frac = rng.next_f64();
        let y_frac = rng.next_f64();
        let flip = rng.next_f64() < 0.5;
        if let Some(bytes) = self.backgrounds.get(name) {
            if let Ok(image) = decode_background(bytes) {
                let scale = (canvas.width as f64 / image.width as f64)
                    .max(canvas.height as f64 / image.height as f64)
                    * scale_factor_extra;
                let width = image.width as f64 * scale;
                let height = image.height as f64 * scale;
                let x = -(width - canvas.width as f64) * x_frac;
                let y = -(height - canvas.height as f64) * y_frac;
                blit_transformed(canvas, &image, x, y, width, height, flip);
                return Ok(());
            }
        }
        // Procedural fallback so the engine works without bundled artwork.
        let mut paper_rng = Rng::from_text(name);
        let base = 225.0 + paper_rng.next_f64() * 25.0;
        let tint = paper_rng.next_f64() * 10.0;
        let w = canvas.width as f64;
        let h = canvas.height as f64;
        for py in 0..canvas.height as i64 {
            for px in 0..canvas.width as i64 {
                let nx = px as f64 / w;
                let ny = py as f64 / h;
                let m = 1.0 - 0.08 * (nx * (if flip { -1.0 } else { 1.0 }) + ny * 0.6).sin();
                let o = ((py as usize) * (canvas.width as usize) + px as usize) * 4;
                canvas.data[o] = (base * m).clamp(0.0, 255.0) as u8;
                canvas.data[o + 1] = ((base - tint) * m).clamp(0.0, 255.0) as u8;
                canvas.data[o + 2] = ((base - tint * 2.0) * m).clamp(0.0, 255.0) as u8;
                canvas.data[o + 3] = 255;
            }
        }
        Ok(())
    }
}

impl DrawnSymbol {
    fn pitch_x(&self) -> f64 {
        self.pitch_px
    }
}

/// Clips a quad to the image bounds and returns the visible area (helper for
/// callers that want to report how much of a symbol survived the crop).
pub fn visible_quad_fraction(quad: &[Pt; 4], width: f64, height: f64) -> f64 {
    let total = polygon_area(quad);
    if total <= 0.0 {
        return 0.0;
    }
    polygon_area(&clip_to_rect(quad, width, height)) / total
}

/// Returns the identity matrix (used in tests and degenerate geometry).
pub fn identity_matrix() -> [f64; 9] {
    mat_identity()
}

/// Serializes a single generated sample including pixel dimensions and barcodes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SampleSummary {
    pub index: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
}

/// Named stress presets mirroring the browser engine range table.
/// Returns `(symbols_per_image, uses_difficulty_factor, ranges)`.
pub fn preset_degradations(name: &str) -> Option<(u32, bool, BTreeMap<String, [f64; 2]>)> {
    let mut r = BTreeMap::new();
    let mut put = |id: &str, a: f64, b: f64| {
        r.insert(id.to_string(), [a, b]);
    };
    let (symbols, difficulty) = match name {
        "clean" => {
            put("module", 3.0, 3.0);
            put("frame", 1.6, 1.6);
            put("contrast", 1.0, 1.0);
            put("crop", 1.0, 1.0);
            put("scale", 1.0, 1.0);
            (1, false)
        }
        "easy" => {
            put("module", 3.0, 4.0);
            put("frame", 1.4, 2.2);
            put("rotate", -6.0, 6.0);
            put("tilt", -10.0, 10.0);
            put("persp", 0.0, 0.06);
            put("crop", 0.9, 1.0);
            put("blur", 0.0, 0.8);
            put("motion", 0.0, 6.0);
            put("contrast", 0.8, 1.0);
            put("noise", 0.0, 6.0);
            put("light", 0.0, 0.15);
            put("scale", 1.0, 1.0);
            (2, true)
        }
        "medium" => {
            put("module", 2.0, 3.0);
            put("frame", 1.4, 2.8);
            put("rotate", -14.0, 14.0);
            put("tilt", -35.0, 35.0);
            put("persp", 0.0, 0.16);
            put("crop", 0.8, 1.0);
            put("blur", 0.0, 1.6);
            put("motion", 0.0, 12.0);
            put("contrast", 0.6, 0.9);
            put("noise", 0.0, 14.0);
            put("light", 0.0, 0.3);
            put("glare", 0.0, 0.15);
            put("occlusion", 0.0, 0.06);
            put("scale", 0.6, 1.0);
            (4, true)
        }
        "hard" => {
            put("module", 2.0, 3.0);
            put("frame", 1.3, 3.5);
            put("rotate", -25.0, 25.0);
            put("tilt", -90.0, 90.0);
            put("persp", 0.04, 0.18);
            put("crop", 0.6, 0.95);
            put("blur", 0.4, 2.6);
            put("motion", 2.0, 10.0);
            put("contrast", 0.48, 0.8);
            put("noise", 6.0, 26.0);
            put("light", 0.1, 0.6);
            put("glare", 0.0, 0.35);
            put("occlusion", 0.0, 0.14);
            put("scale", 0.55, 0.95);
            (6, true)
        }
        "mixed" => {
            put("module", 2.0, 5.0);
            put("frame", 1.2, 4.0);
            put("rotate", -25.0, 25.0);
            put("tilt", -90.0, 90.0);
            put("persp", 0.0, 0.18);
            put("crop", 0.5, 1.0);
            put("blur", 0.0, 2.6);
            put("motion", 0.0, 10.0);
            put("contrast", 0.48, 1.0);
            put("noise", 0.0, 26.0);
            put("light", 0.0, 0.6);
            put("glare", 0.0, 0.35);
            put("occlusion", 0.0, 0.14);
            put("scale", 0.55, 1.0);
            (4, true)
        }
        _ => return None,
    };
    Some((symbols, difficulty, r))
}
