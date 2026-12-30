//! MRZ stress-test dataset engine (ICAO Doc 9303 identities and geometry).
//!
//! The engine generates unique synthetic identities, builds valid MRZ lines
//! through `symbolgen-payload`, and applies the capture pipeline to a document
//! page supplied by the caller. Two phases keep the document face a
//! presentation concern while identity generation, degradation, geometry,
//! ground truth and ZIP export stay pure Rust:
//!
//! 1. [`MrzDataset::plan_json`] returns the identity, MRZ text, page size and
//!    degradation values for sample `index`.
//! 2. The host renders that identity onto a `pageW x pageH` RGBA page and
//!    calls [`MrzDataset::render_sample`] with the pixels and the rectangle the
//!    MRZ band occupies. The engine warps, degrades, encodes PNG and records
//!    the computed quads in the `mrz-benchmark/1.0` schema.

use crate::geom::{
    affine_inverse, apply_h, bounding_box, mat_identity, multiply_h, rectangle, rotation_about,
    solve_quad, Pt,
};
use crate::image::{
    add_noise, blur_rgb, contrast, encode_png, glare, invert, lighting, motion_blur,
    scale as scale_image, warp_perspective, RgbaImage,
};
use crate::rng::{hash_seed, pad_number, sample_seed, Rng};
use crate::zip::{build_zip, ZipEntry};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashSet};

pub const MAX_SAMPLES: u32 = 100;
pub const PAGE_W: f64 = 900.0;
pub const MRZ_MARGIN: f64 = 8.0;
const NEUTRAL_TOLERANCE: f64 = 0.02;

const COUNTRIES: [&str; 24] = [
    "USA", "CAN", "GBR", "AUS", "FRA", "CHN", "IND", "BRA", "JPN", "ZAF", "RUS", "MEX", "ITA",
    "ESP", "NLD", "SWE", "ARG", "BEL", "CHE", "DEU", "NOR", "FIN", "POL", "KOR",
];
const SURNAMES: [&str; 40] = [
    "SMITH", "JOHNSON", "BROWN", "MILLER", "DAVIS", "GARCIA", "WILSON", "ANDERSON", "THOMAS",
    "TAYLOR", "MOORE", "MARTIN", "LEE", "WALKER", "HALL", "YOUNG", "KING", "WRIGHT", "SCOTT",
    "GREEN", "BAKER", "ADAMS", "NELSON", "CARTER", "MITCHELL", "PEREZ", "ROBERTS", "TURNER",
    "PHILLIPS", "CAMPBELL", "PARKER", "EVANS", "EDWARDS", "COLLINS", "STEWART", "MORRIS", "MURPHY",
    "RIVERA", "COOK", "ROGERS",
];
const GIVEN_M: [&str; 24] = [
    "JAMES", "JOHN", "ROBERT", "MICHAEL", "WILLIAM", "DAVID", "RICHARD", "JOSEPH", "THOMAS",
    "CHARLES", "DANIEL", "MATTHEW", "ANTHONY", "MARK", "DONALD", "STEVEN", "PAUL", "ANDREW",
    "KEVIN", "BRIAN", "GEORGE", "TIMOTHY", "EDWARD", "JASON",
];
const GIVEN_F: [&str; 24] = [
    "MARY",
    "PATRICIA",
    "JENNIFER",
    "LINDA",
    "ELIZABETH",
    "BARBARA",
    "SUSAN",
    "JESSICA",
    "SARAH",
    "KAREN",
    "NANCY",
    "LISA",
    "MARGARET",
    "BETTY",
    "SANDRA",
    "ASHLEY",
    "DOROTHY",
    "KIMBERLY",
    "MICHELLE",
    "EMILY",
    "AMANDA",
    "MELISSA",
    "DEBORAH",
    "ANNA",
];
const DOC_KINDS: [&str; 3] = ["passport", "idcard", "visa"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Worse {
    High,
    Low,
    Symmetric,
}

struct Def {
    id: &'static str,
    min: f64,
    max: f64,
    worse: Worse,
}

const DEGRADATIONS: [Def; 11] = [
    Def {
        id: "rotate",
        min: -15.0,
        max: 15.0,
        worse: Worse::Symmetric,
    },
    Def {
        id: "persp",
        min: 0.0,
        max: 0.3,
        worse: Worse::Low,
    },
    Def {
        id: "crop",
        min: 0.4,
        max: 1.0,
        worse: Worse::High,
    },
    Def {
        id: "blur",
        min: 0.0,
        max: 3.0,
        worse: Worse::Low,
    },
    Def {
        id: "motion",
        min: 0.0,
        max: 20.0,
        worse: Worse::Low,
    },
    Def {
        id: "contrast",
        min: 0.3,
        max: 1.0,
        worse: Worse::High,
    },
    Def {
        id: "noise",
        min: 0.0,
        max: 28.0,
        worse: Worse::Low,
    },
    Def {
        id: "light",
        min: 0.0,
        max: 0.6,
        worse: Worse::Low,
    },
    Def {
        id: "glare",
        min: 0.0,
        max: 0.4,
        worse: Worse::Low,
    },
    Def {
        id: "invert",
        min: 0.0,
        max: 0.5,
        worse: Worse::Low,
    },
    Def {
        id: "scale",
        min: 0.4,
        max: 1.0,
        worse: Worse::High,
    },
];

fn page_height(doc_kind: &str) -> f64 {
    match doc_kind {
        "passport" => 640.0,
        _ => 580.0,
    }
}

fn normalize_country(code: &str) -> String {
    symbolgen_payload::mrz::normalize_country(code)
}

fn neutral_value(def: &Def, range: &[f64; 2]) -> f64 {
    match def.worse {
        Worse::High => range[1],
        Worse::Symmetric => 0.0f64.clamp(range[0].min(range[1]), range[0].max(range[1])),
        Worse::Low => range[0],
    }
}

fn severity_of(def: &Def, range: Option<&[f64; 2]>, value: f64) -> f64 {
    let Some(range) = range else { return 0.0 };
    let neutral = neutral_value(def, range);
    let denom = (range[0] - neutral).abs().max((range[1] - neutral).abs());
    if denom <= 0.0 {
        0.0
    } else {
        (value - neutral).abs() / denom
    }
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn num_json(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 1e9 {
        json!(v as i64)
    } else {
        json!(v)
    }
}

fn random_date(rng: &mut Rng, min_year: i32, max_year: i32) -> String {
    let year = rng.int(min_year, max_year);
    let month = rng.int(1, 12);
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days = if [4, 6, 9, 11].contains(&month) {
        30
    } else if month == 2 {
        if leap {
            29
        } else {
            28
        }
    } else {
        31
    };
    let day = rng.int(1, days);
    format!(
        "{}{}{}",
        pad_number((year % 100) as u32, 2),
        pad_number(month as u32, 2),
        pad_number(day as u32, 2)
    )
}

fn random_document_number(rng: &mut Rng, used: &mut HashSet<String>) -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    loop {
        let mut number = String::with_capacity(9);
        for _ in 0..9 {
            let idx = (rng.next_f64() * CHARS.len() as f64).floor() as usize % CHARS.len();
            number.push(CHARS[idx] as char);
        }
        if !used.contains(&number) {
            used.insert(number.clone());
            return number;
        }
    }
}

#[derive(Debug, Clone)]
struct Record {
    doc_kind: String,
    document_type: String,
    country_code: String,
    surname: String,
    given_names: String,
    document_number: String,
    nationality: String,
    birth_date: String,
    sex: String,
    expiry_date: String,
    optional_data: String,
    visa_format: Option<String>,
}

fn random_record(rng: &mut Rng, doc_kind: &str, used: &mut HashSet<String>, year: i32) -> Record {
    let sex = if rng.next_f64() < 0.5 { "M" } else { "F" }.to_string();
    let given_list: &[&str] = if sex == "M" { &GIVEN_M } else { &GIVEN_F };
    let first = *rng.pick(given_list);
    let mut given = first.to_string();
    if rng.next_f64() < 0.25 {
        let second = *rng.pick(given_list);
        given.push(' ');
        given.push_str(second);
    }
    let country_code = rng.pick(&COUNTRIES).to_string();
    let surname = rng.pick(&SURNAMES).to_string();
    let document_number = random_document_number(rng, used);
    let nationality = rng.pick(&COUNTRIES).to_string();
    let birth_date = random_date(rng, year - 80, year - 18);
    let sex_str = if sex == "M" { "M" } else { "F" }.to_string();
    let expiry_date = random_date(rng, year - 1, year + 10);
    let document_type = match doc_kind {
        "visa" => "V",
        "passport" => "P",
        _ => "ID",
    };
    Record {
        doc_kind: doc_kind.to_string(),
        document_type: document_type.to_string(),
        country_code,
        surname,
        given_names: given,
        document_number,
        nationality,
        birth_date,
        sex: sex_str,
        expiry_date,
        optional_data: String::new(),
        visa_format: None,
    }
}

fn pad_field(value: &str, width: usize) -> String {
    let mut s: String = value.chars().take(width).collect();
    while s.chars().count() < width {
        s.push('<');
    }
    s
}

/// Ground-truth MRZ data for one generated identity.
#[derive(Debug, Clone)]
struct BuiltMrz {
    format_name: String,
    text: String,
    lines: Vec<String>,
    fields: Value,
    check_digits: Value,
    issuing_state: String,
}

fn build_mrz(record: &Record) -> Result<BuiltMrz, String> {
    let (format, format_name) = match record.doc_kind.as_str() {
        "passport" => ("td3", "TD3"),
        "idcard" => ("td2", "TD2"),
        _ => match record.visa_format.as_deref().unwrap_or("MRVA") {
            "MRVB" => ("mrvb", "MRVB"),
            _ => ("mrva", "MRVA"),
        },
    };
    let fields = json!({
        "format": format,
        "documentType": record.document_type,
        "issuingState": record.country_code,
        "surname": record.surname,
        "givenNames": record.given_names,
        "documentNumber": record.document_number,
        "nationality": record.nationality,
        "birthDate": record.birth_date,
        "sex": record.sex,
        "expiryDate": record.expiry_date,
        "optionalData": record.optional_data,
    });
    let built = symbolgen_payload::mrz::build(&fields)?;
    let lines: Vec<String> = built["lines"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let text = built["text"].as_str().unwrap_or("").to_string();

    let doc_field = pad_field(&record.document_number, 9);
    let birth_field = pad_field(&record.birth_date, 6);
    let expiry_field = pad_field(&record.expiry_date, 6);
    let doc_chk = symbolgen_payload::mrz::check_digit(&doc_field).to_string();
    let birth_chk = symbolgen_payload::mrz::check_digit(&birth_field).to_string();
    let expiry_chk = symbolgen_payload::mrz::check_digit(&expiry_field).to_string();
    let composite = if record.doc_kind == "passport" {
        let optional = pad_field(&record.optional_data, 16);
        let data = format!(
            "{doc_field}{doc_chk}{birth_field}{birth_chk}{expiry_field}{expiry_chk}{optional}"
        );
        Value::String(symbolgen_payload::mrz::check_digit(&data).to_string())
    } else {
        Value::Null
    };
    let check_digits = json!({
        "documentNumber": doc_chk,
        "birthDate": birth_chk,
        "expiryDate": expiry_chk,
        "composite": composite,
    });
    let gt_fields = json!({
        "documentNumber": record.document_number,
        "surname": record.surname,
        "givenNames": record.given_names,
        "nationality": normalize_country(&record.nationality),
        "birthDate": record.birth_date,
        "sex": record.sex,
        "expiryDate": record.expiry_date,
    });
    Ok(BuiltMrz {
        format_name: format_name.to_string(),
        text,
        lines,
        fields: gt_fields,
        check_digits,
        issuing_state: normalize_country(&record.country_code),
    })
}

/// MRZ dataset request. Field names match the browser engine's normalized spec.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MrzSpec {
    pub seed: String,
    pub samples: u32,
    pub doc_type: String,
    pub difficulty: bool,
    pub degradations: BTreeMap<String, [f64; 2]>,
    pub year: Option<i32>,
    pub generated: Option<String>,
}

impl Default for MrzSpec {
    fn default() -> Self {
        Self {
            seed: "codepool".into(),
            samples: 1,
            doc_type: "mixed".into(),
            difficulty: false,
            degradations: BTreeMap::new(),
            year: None,
            generated: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
struct MrzRect {
    #[serde(alias = "x")]
    text_x: f64,
    #[serde(alias = "y")]
    text_y: f64,
    #[serde(alias = "w")]
    text_w: f64,
    #[serde(alias = "h")]
    text_h: f64,
}

impl Default for MrzRect {
    fn default() -> Self {
        Self {
            text_x: 0.0,
            text_y: 0.0,
            text_w: 0.0,
            text_h: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
struct MrzRegion {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl MrzRegion {
    fn corners(&self) -> [Pt; 4] {
        [
            [self.x, self.y],
            [self.x + self.w, self.y],
            [self.x + self.w, self.y + self.h],
            [self.x, self.y + self.h],
        ]
    }
}

fn mrz_region(doc_kind: &str, line_count: usize, drawn: Option<MrzRect>) -> MrzRegion {
    let page_h = page_height(doc_kind);
    if let Some(d) = drawn {
        if d.text_w > 0.0 && d.text_h > 0.0 {
            return MrzRegion {
                x: d.text_x,
                y: d.text_y,
                w: d.text_w,
                h: d.text_h,
            };
        }
    }
    let margin = 40.0;
    let x = margin + 50.0;
    let h = line_count as f64 * 30.0 + 50.0;
    let y = page_h - margin - h;
    MrzRegion {
        x,
        y: y + 5.0,
        w: PAGE_W - x * 2.0,
        h: h - 15.0,
    }
}

fn draw_values(
    ranges: &BTreeMap<String, [f64; 2]>,
    rng: &mut Rng,
    use_difficulty: bool,
) -> (BTreeMap<String, Option<f64>>, f64) {
    let difficulty = if use_difficulty { rng.next_f64() } else { 1.0 };
    let mut applied = BTreeMap::new();
    for def in &DEGRADATIONS {
        if !ranges.contains_key(def.id) {
            applied.insert(def.id.to_string(), None);
            continue;
        }
        let range = ranges[def.id];
        let draw = rng.range(range[0], range[1]);
        let neutral = neutral_value(def, &range);
        let value = neutral + (draw - neutral) * difficulty;
        applied.insert(def.id.to_string(), Some(value.clamp(def.min, def.max)));
    }
    (applied, difficulty)
}

fn span_for(values: &BTreeMap<String, Option<f64>>, id: &str, fallback: f64) -> f64 {
    values.get(id).and_then(|v| *v).unwrap_or(fallback)
}

fn pick_window_origin(
    rng: &mut Rng,
    content_min: f64,
    content_len: f64,
    frame_min: f64,
    frame_len: f64,
    window: f64,
) -> f64 {
    let mut lo = frame_min.max(content_min + content_len + MRZ_MARGIN - window);
    let mut hi = (frame_min + frame_len - window).min(content_min - MRZ_MARGIN);
    if lo > hi {
        lo = content_min + content_len + MRZ_MARGIN - window;
        hi = content_min - MRZ_MARGIN;
        if lo > hi {
            return content_min + content_len / 2.0 - window / 2.0;
        }
    }
    lo + rng.next_f64() * (hi - lo)
}

#[derive(Debug, Clone)]
struct MrzPlan {
    index: u32,
    record: Record,
    mrz: BuiltMrz,
    values: BTreeMap<String, Option<f64>>,
    difficulty: f64,
    rng_state: Rng,
    crop_requested: f64,
    name: String,
}

#[derive(Debug, Clone)]
struct MrzRendered {
    name: String,
    png: Vec<u8>,
    entry: Value,
}

/// Deterministic MRZ stress dataset session.
pub struct MrzDataset {
    spec: MrzSpec,
    base_seed: u32,
    used: HashSet<String>,
    plans: Vec<Option<MrzPlan>>,
    rendered: Vec<Option<MrzRendered>>,
}

impl MrzDataset {
    pub fn from_json(spec_json: &str) -> Result<Self, String> {
        let spec: MrzSpec =
            serde_json::from_str(spec_json).map_err(|e| format!("invalid MRZ spec: {e}"))?;
        Ok(Self::new(spec))
    }

    pub fn new(mut spec: MrzSpec) -> Self {
        spec.seed = if spec.seed.is_empty() {
            "codepool".into()
        } else {
            spec.seed
        };
        spec.samples = spec.samples.clamp(1, MAX_SAMPLES);
        spec.doc_type = if spec.doc_type.trim().is_empty() {
            "mixed".into()
        } else {
            spec.doc_type.clone()
        };
        let base_seed = hash_seed(&spec.seed);
        let count = spec.samples as usize;
        Self {
            spec,
            base_seed,
            used: HashSet::new(),
            plans: vec![None; count],
            rendered: vec![None; count],
        }
    }

    pub fn base_seed(&self) -> u32 {
        self.base_seed
    }

    pub fn sample_count(&self) -> usize {
        self.spec.samples as usize
    }

    fn file_name(&self, index: u32) -> String {
        format!(
            "mrz-stress-{:x}-{}.png",
            self.base_seed,
            pad_number(index + 1, 3)
        )
    }

    fn ensure_plan(&mut self, index: usize) -> Result<(), String> {
        if index >= self.plans.len() {
            return Err(format!("sample index {index} out of range"));
        }
        if self.plans[index].is_some() {
            return Ok(());
        }
        let mut rng = Rng::new(sample_seed(self.base_seed, index as u32));
        let (values, difficulty) =
            draw_values(&self.spec.degradations, &mut rng, self.spec.difficulty);
        let doc_kind = if self.spec.doc_type == "mixed" {
            rng.pick(&DOC_KINDS).to_string()
        } else {
            self.spec.doc_type.clone()
        };
        let year = self.spec.year.unwrap_or(2026);
        let mut record = random_record(&mut rng, &doc_kind, &mut self.used, year);
        if doc_kind == "visa" {
            record.visa_format = Some(if rng.next_f64() < 0.5 { "MRVA" } else { "MRVB" }.into());
        }
        let mrz = build_mrz(&record)?;
        let crop_requested = span_for(&values, "crop", 1.0);
        self.plans[index] = Some(MrzPlan {
            index: index as u32,
            record,
            mrz,
            values,
            difficulty,
            rng_state: rng,
            crop_requested,
            name: self.file_name(index as u32),
        });
        Ok(())
    }

    /// Returns the identity, MRZ text, page size and rendering instructions
    /// for sample `index`. The host draws the document face and passes the
    /// pixels to [`Self::render_sample`].
    pub fn plan_json(&mut self, index: usize) -> Result<String, String> {
        self.ensure_plan(index)?;
        let plan = self.plans[index].as_ref().unwrap();
        let doc_label = match plan.record.doc_kind.as_str() {
            "passport" => "Passport(TD3)",
            "idcard" => "ID Card(TD2)",
            _ => "Visa(A)",
        };
        let page_w = PAGE_W as u32;
        let page_h = page_height(&plan.record.doc_kind) as u32;
        let value = json!({
            "index": plan.index,
            "name": plan.name,
            "pageW": page_w,
            "pageH": page_h,
            "docKind": plan.record.doc_kind,
            "docTypeLabel": doc_label,
            "record": {
                "docType": doc_label,
                "countryCode": plan.record.country_code,
                "surname": plan.record.surname,
                "givenNames": plan.record.given_names,
                "docNumber": plan.record.document_number,
                "birthDate": plan.record.birth_date,
                "expiryDate": plan.record.expiry_date,
                "sex": plan.record.sex,
                "nationality": plan.record.nationality,
                "mrzText": plan.mrz.text,
            },
            "formatName": plan.mrz.format_name,
            "mrz": {
                "format": plan.mrz.format_name,
                "issuingState": plan.mrz.issuing_state,
                "text": plan.mrz.text,
                "fields": plan.mrz.fields,
                "checkDigits": plan.mrz.check_digits,
            }
        });
        serde_json::to_string(&value).map_err(|e| e.to_string())
    }

    /// Applies the capture pipeline to a rendered page and records the sample.
    pub fn render_sample(
        &mut self,
        index: usize,
        rgba: &[u8],
        width: u32,
        height: u32,
        mrz_rect_json: &str,
    ) -> Result<String, String> {
        self.ensure_plan(index)?;
        let plan = self.plans[index].clone().unwrap();
        let expected_len = (width as usize) * (height as usize) * 4;
        if rgba.len() != expected_len {
            return Err(format!(
                "RGBA buffer length {} does not match {}x{}x4",
                rgba.len(),
                width,
                height
            ));
        }
        let rect: MrzRect = if mrz_rect_json.trim().is_empty() {
            MrzRect::default()
        } else {
            serde_json::from_str(mrz_rect_json)
                .map_err(|e| format!("invalid MRZ rectangle: {e}"))?
        };
        let mut rng = plan.rng_state;
        let mut values = plan.values.clone();
        let mut scene = RgbaImage {
            width,
            height,
            data: rgba.to_vec(),
        };

        let page_h = page_height(&plan.record.doc_kind);
        let page_w = PAGE_W;

        // Optical stage.
        let inverted = match values.get("invert").and_then(|v| *v) {
            Some(rate) => {
                if rng.next_f64() < rate {
                    invert(&mut scene);
                    true
                } else {
                    false
                }
            }
            None => false,
        };
        lighting(&mut scene, span_for(&values, "light", 0.0), &mut rng);
        glare(&mut scene, span_for(&values, "glare", 0.0), &mut rng);
        contrast(&mut scene, span_for(&values, "contrast", 1.0));

        // Geometry stage.
        let rotate_deg = span_for(&values, "rotate", 0.0);
        let persp = span_for(&values, "persp", 0.0);
        let crop = span_for(&values, "crop", 1.0);
        let crop_requested = plan.crop_requested;
        let radians = rotate_deg.to_radians();

        let amp = persp * 0.15 * page_w.min(page_h);
        let corners = rectangle(0.0, 0.0, page_w, page_h);
        let distorted: [Pt; 4] = corners.map(|c| {
            [
                c[0] + (rng.next_f64() * 2.0 - 1.0) * amp,
                c[1] + (rng.next_f64() * 2.0 - 1.0) * amp,
            ]
        });
        let perspective = if persp > 0.0 {
            solve_quad(&corners, &distorted).unwrap_or_else(mat_identity)
        } else {
            mat_identity()
        };
        let rotated_w = (page_w * radians.cos()).abs() + (page_h * radians.sin()).abs();
        let rotated_h = (page_w * radians.sin()).abs() + (page_h * radians.cos()).abs();
        let mut crop_w = 64.0f64.max((rotated_w * crop).round());
        let mut crop_h = 64.0f64.max((rotated_h * crop).round());

        let pivot = [page_w / 2.0, page_h / 2.0];
        let spun = multiply_h(
            &rotation_about(radians, pivot[0], pivot[1], 0.0, 0.0),
            &perspective,
        );
        let region = mrz_region(&plan.record.doc_kind, plan.mrz.lines.len(), Some(rect));
        let mrz_corners = region.corners();
        let mrz_spun: Vec<Pt> = mrz_corners
            .iter()
            .map(|p| apply_h(&spun, p[0], p[1]))
            .collect();
        let mrz_box = bounding_box(&mrz_spun);
        if crop_w < mrz_box.w + MRZ_MARGIN * 2.0 || crop_h < mrz_box.h + MRZ_MARGIN * 2.0 {
            crop_w = crop_w
                .max(mrz_box.w.ceil() + MRZ_MARGIN * 2.0)
                .min(rotated_w.round());
            crop_h = crop_h
                .max(mrz_box.h.ceil() + MRZ_MARGIN * 2.0)
                .min(rotated_h.round());
            values.insert(
                "crop".into(),
                Some(round3((crop_w / rotated_w).min(crop_h / rotated_h))),
            );
        }
        let frame_corners: Vec<Pt> = corners.iter().map(|p| apply_h(&spun, p[0], p[1])).collect();
        let frame_box = bounding_box(&frame_corners);
        let origin_x = pick_window_origin(
            &mut rng,
            mrz_box.x,
            mrz_box.w,
            frame_box.x,
            frame_box.w,
            crop_w,
        );
        let origin_y = pick_window_origin(
            &mut rng,
            mrz_box.y,
            mrz_box.h,
            frame_box.y,
            frame_box.h,
            crop_h,
        );
        let affine = multiply_h(
            &[1.0, 0.0, -origin_x, 0.0, 1.0, -origin_y, 0.0, 0.0, 1.0],
            &spun,
        );
        let matrix = multiply_h(&affine, &perspective);
        let inverse_persp = solve_quad(&distorted, &corners).unwrap_or_else(mat_identity);
        let inverse = multiply_h(&inverse_persp, &affine_inverse(&affine));

        let doc_quad: [Pt; 4] = corners.map(|p| apply_h(&matrix, p[0], p[1]));
        let mrz_quad: [Pt; 4] = mrz_corners.map(|p| apply_h(&matrix, p[0], p[1]));

        let out_w = (crop_w.round() as i64).max(1) as u32;
        let out_h = (crop_h.round() as i64).max(1) as u32;
        let mut output = warp_perspective(&scene, out_w, out_h, &inverse);

        // Sensor stage.
        blur_rgb(&mut output, span_for(&values, "blur", 0.0));
        let motion = span_for(&values, "motion", 0.0);
        if motion >= 1.0 {
            let angle = rng.next_f64() * std::f64::consts::TAU;
            output = motion_blur(&output, motion, angle);
        }
        add_noise(&mut output, span_for(&values, "noise", 0.0), &mut rng);
        let final_image = scale_image(&output, span_for(&values, "scale", 1.0));
        let points_scale = final_image.width as f64 / output.width as f64;
        let scaled = |quad: &[Pt; 4]| -> Vec<Vec<f64>> {
            quad.iter()
                .map(|p| vec![round1(p[0] * points_scale), round1(p[1] * points_scale)])
                .collect()
        };

        let mut degradations = Map::new();
        degradations.insert("inverted".into(), json!(inverted));
        let mut entries: Vec<(String, f64, f64)> = Vec::new();
        for def in &DEGRADATIONS {
            let Some(Some(value)) = values.get(def.id).copied() else {
                continue;
            };
            let range = self.spec.degradations.get(def.id);
            let severity = severity_of(def, range, value);
            if range.is_some() && severity <= NEUTRAL_TOLERANCE {
                continue;
            }
            entries.push((def.id.to_string(), round2(value), severity));
        }
        entries.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
        for (id, value, _) in entries {
            degradations.insert(id, num_json(value));
        }
        if crop_requested < span_for(&values, "crop", 1.0) {
            degradations.insert("crop_requested".into(), num_json(round2(crop_requested)));
        }
        if plan.difficulty < 0.999 {
            degradations.insert("difficulty".into(), num_json(round2(plan.difficulty)));
        }

        let entry = json!({
            "file": plan.name,
            "width": final_image.width,
            "height": final_image.height,
            "degradations": degradations,
            "mrz": {
                "format": plan.mrz.format_name,
                "issuingState": plan.mrz.issuing_state,
                "text": plan.mrz.text,
                "fields": plan.mrz.fields,
                "checkDigits": plan.mrz.check_digits,
                "points": scaled(&mrz_quad),
            },
            "document": { "points": scaled(&doc_quad) },
        });
        let png = encode_png(&final_image)?;
        let meta = json!({
            "index": plan.index,
            "name": plan.name,
            "width": final_image.width,
            "height": final_image.height,
            "degradations": degradations,
            "mrz": entry["mrz"],
            "document": entry["document"],
        });
        self.rendered[index] = Some(MrzRendered {
            name: plan.name.clone(),
            png,
            entry,
        });
        serde_json::to_string(&meta).map_err(|e| e.to_string())
    }

    pub fn sample_png(&self, index: usize) -> Result<Vec<u8>, String> {
        self.rendered
            .get(index)
            .and_then(|v| v.as_ref())
            .map(|r| r.png.clone())
            .ok_or_else(|| format!("sample {index} has not been rendered yet"))
    }

    pub fn annotations_value(&self) -> Result<Value, String> {
        let mut images = Vec::with_capacity(self.rendered.len());
        for (i, slot) in self.rendered.iter().enumerate() {
            let sample = slot
                .as_ref()
                .ok_or_else(|| format!("sample {i} has not been rendered yet"))?;
            images.push(sample.entry.clone());
        }
        let notes = format!(
            "Deterministic: the same seed reproduces the same identities, document types and degradation values. Degradation values are per image and list only what was actually applied, most severe first — a value at the undamaged end of its range is omitted rather than written as a zero. mrz.points and document.points are the quads in the exported image, in pixels. Dates are YYMMDD as encoded in the MRZ.{}",
            if self.spec.difficulty {
                " A difficulty factor scales every range from its undamaged end once per image, so the set spans easy to hard."
            } else {
                ""
            }
        );
        Ok(json!({
            "format": "mrz-benchmark/1.0",
            "dataset": "SymbolGen MRZ stress test",
            "generated": self.spec.generated.clone().unwrap_or_default(),
            "total_images": images.len(),
            "generator": {
                "tool": "symbolgen",
                "seed": self.spec.seed,
                "seed_hash": self.base_seed,
                "samples_requested": self.spec.samples,
                "doc_type": self.spec.doc_type,
                "difficulty_factor": self.spec.difficulty,
                "notes": notes,
            },
            "images": images,
        }))
    }

    pub fn annotations_json(&self) -> Result<String, String> {
        let value = self.annotations_value()?;
        serde_json::to_string(&value).map_err(|e| e.to_string())
    }

    pub fn build_zip(&self) -> Result<Vec<u8>, String> {
        let annotation = self.annotations_value()?;
        let annotation_text =
            serde_json::to_string_pretty(&annotation).map_err(|e| e.to_string())?;
        let mut entries = Vec::with_capacity(self.rendered.len() + 1);
        entries.push(ZipEntry {
            name: "annotations.json".into(),
            data: annotation_text.into_bytes(),
        });
        for sample in self.rendered.iter().flatten() {
            entries.push(ZipEntry {
                name: sample.name.clone(),
                data: sample.png.clone(),
            });
        }
        build_zip(&entries)
    }
}

/// Metadata used by hosts that want to render the document face.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MrzPageInfo {
    pub page_w: u32,
    pub page_h: u32,
    pub mrz_margin: f64,
    pub max_samples: u32,
}

pub fn page_info() -> MrzPageInfo {
    MrzPageInfo {
        page_w: PAGE_W as u32,
        page_h: 640,
        mrz_margin: MRZ_MARGIN,
        max_samples: MAX_SAMPLES,
    }
}
