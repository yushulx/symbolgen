//! Core data model: symbology identifiers, structure-annotated `Symbol` IR and encode options.

use serde::{Deserialize, Serialize};

/// Supported machine-readable symbol families and variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum SymbologyId {
    /// QR Code Model 2 (ISO/IEC 18004).
    #[serde(rename = "qrcode")]
    QrCode,
    /// GS1 QR Code with FNC1 in first position.
    #[serde(rename = "gs1qrcode")]
    Gs1QrCode,
    /// GS1 Digital Link carried in QR Code.
    #[serde(rename = "gs1dlqrcode")]
    Gs1QrDigitalLink,
    /// Micro QR Code.
    #[serde(rename = "microqrcode")]
    MicroQrCode,
    /// Data Matrix ECC200 (ISO/IEC 16022).
    #[serde(rename = "datamatrix")]
    DataMatrix,
    /// GS1 Data Matrix (ECC200 with FNC1).
    #[serde(rename = "gs1datamatrix")]
    Gs1DataMatrix,
    /// GS1 Digital Link carried in Data Matrix.
    #[serde(rename = "gs1dldatamatrix")]
    Gs1DmDigitalLink,
    /// PDF417 (ISO/IEC 15438).
    #[serde(rename = "pdf417")]
    Pdf417,
    /// Aztec Code (ISO/IEC 24778).
    #[serde(rename = "azteccode")]
    Aztec,
    /// MaxiCode (ISO/IEC 16023).
    #[serde(rename = "maxicode")]
    MaxiCode,
    /// DotCode (AIM ITS/97 / ISO/IEC 24724-related AIM specification).
    #[serde(rename = "dotcode")]
    DotCode,
    /// GS1 DotCode.
    #[serde(rename = "gs1dotcode")]
    Gs1DotCode,
    /// EAN-13 (ISO/IEC 15420).
    #[serde(rename = "ean13")]
    Ean13,
    /// EAN-8.
    #[serde(rename = "ean8")]
    Ean8,
    /// UPC-A.
    #[serde(rename = "upca")]
    UpcA,
    /// UPC-E.
    #[serde(rename = "upce")]
    UpcE,
    /// Code 128 (auto subset A/B/C selection).
    #[serde(rename = "code128")]
    Code128,
    /// Code 128 subset A forced start.
    #[serde(rename = "code128a")]
    Code128A,
    /// Code 128 subset B forced start.
    #[serde(rename = "code128b")]
    Code128B,
    /// Code 128 subset C forced start.
    #[serde(rename = "code128c")]
    Code128C,
    /// GS1-128 (UCC/EAN-128) carrying AI element strings.
    #[serde(rename = "gs1-128")]
    Gs1_128,
    /// Code 39 (ISO/IEC 16388).
    #[serde(rename = "code39")]
    Code39,
    /// Code 93 (ISO/IEC 16390-related AIM spec).
    #[serde(rename = "code93")]
    Code93,
    /// Rationalized Codabar (NW-7).
    #[serde(rename = "rationalizedcodabar")]
    Codabar,
    /// Interleaved 2 of 5 (ITF).
    #[serde(rename = "interleaved2of5")]
    Interleaved2Of5,
    /// ITF-14 (GS1 GTIN in Interleaved 2 of 5).
    #[serde(rename = "itf14")]
    Itf14,
    /// MSI Plessey.
    #[serde(rename = "msi")]
    Msi,
    /// Pharmacode (single-track pharmaceutical binary code).
    #[serde(rename = "pharmacode")]
    Pharmacode,
    /// GS1 DataBar Omnidirectional (RSS-14).
    #[serde(rename = "databaromni")]
    DataBarOmni,
    /// GS1 DataBar Truncated.
    #[serde(rename = "databartruncated")]
    DataBarTruncated,
    /// GS1 DataBar Stacked.
    #[serde(rename = "databarstacked")]
    DataBarStacked,
    /// GS1 DataBar Stacked Omnidirectional.
    #[serde(rename = "databarstackedomni")]
    DataBarStackedOmni,
    /// GS1 DataBar Limited.
    #[serde(rename = "databarlimited")]
    DataBarLimited,
    /// GS1 DataBar Expanded.
    #[serde(rename = "databarexpanded")]
    DataBarExpanded,
    /// GS1 DataBar Expanded Stacked.
    #[serde(rename = "databarexpandedstacked")]
    DataBarExpandedStacked,
    /// Royal Mail RM4SCC 4-state postal barcode.
    #[serde(rename = "royalmail")]
    RoyalMail,
    /// MicroPDF417 compact 2D stacked barcode (ISO/IEC 24728).
    #[serde(rename = "micropdf417")]
    MicroPdf417,
    /// Data Matrix rectangular ECC200 / DMRE (ISO/IEC 16022 rectangular sizes).
    #[serde(rename = "datamatrixrectangular")]
    DataMatrixRectangular,
    /// Code 11 (USD-8).
    #[serde(rename = "code11")]
    Code11,
    /// Industrial (Standard) Code 2 of 5.
    #[serde(rename = "industrial2of5")]
    Industrial2Of5,
    /// Matrix 2 of 5.
    #[serde(rename = "matrix2of5")]
    Matrix2Of5,
    /// IATA 2 of 5 (digits encoded like Industrial 2 of 5 with IATA start/stop patterns).
    #[serde(rename = "iata2of5")]
    Iata2Of5,
    /// Italian Code 32 (pharmacode).
    #[serde(rename = "code32")]
    Code32,
    /// USPS POSTNET.
    #[serde(rename = "postnet")]
    Postnet,
    /// USPS PLANET.
    #[serde(rename = "planet")]
    Planet,
    /// USPS Intelligent Mail barcode (OneCode).
    #[serde(rename = "onecode")]
    OneCode,
    /// Royal Mail KIX (Customer Barcode).
    #[serde(rename = "kix")]
    Kix,
    /// Australia Post 4-State barcode.
    #[serde(rename = "auspost")]
    AusPost,
    /// GS1-128 Composite symbol (linear GS1-128 + 2D composite component).
    #[serde(rename = "gs1-128composite")]
    Gs1_128Composite,
    /// Generic GS1 Composite symbol: any supported linear component (GS1-128, EAN/UPC, DataBar) plus CC-A/B/C.
    #[serde(rename = "gs1composite")]
    Gs1Composite,
    /// TWAIN / Kodak PATCH code document separator (Patch 1, 2, 3, 4, 6 or T).
    #[serde(rename = "patch")]
    Patch,
    /// Rectangular Micro QR Code (ISO/IEC 23941:2022).
    #[serde(rename = "rmqr")]
    Rmqr,
    /// Han Xin Code (GB/T 21049 / ISO/IEC 20830).
    #[serde(rename = "hanxin")]
    HanXin,
    /// Grid Matrix (GB/T 27766).
    #[serde(rename = "gridmatrix")]
    GridMatrix,
    /// Royal Mail Mailmark 2D (CMDM, Data Matrix based).
    #[serde(rename = "mailmark")]
    Mailmark,
    /// Japan Post 4-state customer barcode (Kasutama).
    #[serde(rename = "japanpost")]
    JapanPost,
    /// USPS Facing Identification Mark (FIM A-E).
    #[serde(rename = "fim")]
    Fim,
    /// Telepen (full ASCII or compressed numeric mode).
    #[serde(rename = "telepen")]
    Telepen,
    /// Pharmacode Two-Track.
    #[serde(rename = "pharmacode2")]
    PharmacodeTwoTrack,
    /// EAN-2 supplemental add-on.
    #[serde(rename = "ean2")]
    Ean2,
    /// EAN-5 supplemental add-on.
    #[serde(rename = "ean5")]
    Ean5,
}

/// Canonical names of every supported symbology (matches [`SymbologyId::name`]).
pub const SYMBOLOGY_NAMES: [&str; 61] = [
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

impl SymbologyId {
    /// Resolves a symbology name (case-insensitive, tolerant of `_`, `-` and spaces).
    pub fn from_name(name: &str) -> Option<Self> {
        let key = name.trim().to_ascii_lowercase().replace('_', "-");
        let compact: String = key.chars().filter(|c| *c != '-' && *c != ' ').collect();
        Some(match compact.as_str() {
            "qrcode" | "qr" => Self::QrCode,
            "gs1qrcode" | "gs1qr" => Self::Gs1QrCode,
            "gs1dlqrcode" | "gs1qrdigitallink" => Self::Gs1QrDigitalLink,
            "microqrcode" | "microqr" => Self::MicroQrCode,
            "datamatrix" | "dm" | "ecc200" => Self::DataMatrix,
            "gs1datamatrix" | "gs1dm" => Self::Gs1DataMatrix,
            "gs1dldatamatrix" | "gs1dmdigitallink" => Self::Gs1DmDigitalLink,
            "pdf417" => Self::Pdf417,
            "azteccode" | "aztec" => Self::Aztec,
            "maxicode" | "maxi" => Self::MaxiCode,
            "dotcode" => Self::DotCode,
            "gs1dotcode" => Self::Gs1DotCode,
            "ean13" => Self::Ean13,
            "ean8" => Self::Ean8,
            "upca" => Self::UpcA,
            "upce" => Self::UpcE,
            "code128" => Self::Code128,
            "code128a" => Self::Code128A,
            "code128b" => Self::Code128B,
            "code128c" => Self::Code128C,
            "gs1-128" | "gs1128" => Self::Gs1_128,
            "code39" => Self::Code39,
            "code93" => Self::Code93,
            "rationalizedcodabar" | "codabar" | "nw7" => Self::Codabar,
            "interleaved2of5" | "itf" => Self::Interleaved2Of5,
            "itf14" => Self::Itf14,
            "msi" => Self::Msi,
            "pharmacode" => Self::Pharmacode,
            "databaromni" => Self::DataBarOmni,
            "databartruncated" => Self::DataBarTruncated,
            "databarstacked" => Self::DataBarStacked,
            "databarstackedomni" => Self::DataBarStackedOmni,
            "databarlimited" => Self::DataBarLimited,
            "databarexpanded" => Self::DataBarExpanded,
            "databarexpandedstacked" => Self::DataBarExpandedStacked,
            "royalmail" | "rm4scc" => Self::RoyalMail,
            "micropdf417" => Self::MicroPdf417,
            "datamatrixrectangular" | "dmre" => Self::DataMatrixRectangular,
            "code11" => Self::Code11,
            "industrial2of5" => Self::Industrial2Of5,
            "matrix2of5" => Self::Matrix2Of5,
            "iata2of5" | "iata" => Self::Iata2Of5,
            "code32" => Self::Code32,
            "postnet" => Self::Postnet,
            "planet" => Self::Planet,
            "onecode" | "intelligentmail" => Self::OneCode,
            "kix" => Self::Kix,
            "auspost" => Self::AusPost,
            "gs1-128composite" | "gs1128composite" => Self::Gs1_128Composite,
            "gs1composite" | "gs1-composite" => Self::Gs1Composite,
            "patch" | "patchcode" => Self::Patch,
            "rmqr" | "rectangularmicroqrcode" | "rectangularmicroqr" => Self::Rmqr,
            "hanxin" | "hanxincode" => Self::HanXin,
            "gridmatrix" | "gridmtx" | "gm" => Self::GridMatrix,
            "mailmark" | "royalmailmailmark" => Self::Mailmark,
            "japanpost" | "japanpostal" | "japanpost4state" | "kasutama" => Self::JapanPost,
            "fim" => Self::Fim,
            "telepen" => Self::Telepen,
            "pharmacode2" | "pharmacodetwotrack" => Self::PharmacodeTwoTrack,
            "ean2" | "eansupplement2" => Self::Ean2,
            "ean5" | "eansupplement5" => Self::Ean5,
            _ => return None,
        })
    }

    /// Canonical name for this symbology.
    pub fn name(self) -> &'static str {
        match self {
            Self::QrCode => "qrcode",
            Self::Gs1QrCode => "gs1qrcode",
            Self::Gs1QrDigitalLink => "gs1dlqrcode",
            Self::MicroQrCode => "microqrcode",
            Self::DataMatrix => "datamatrix",
            Self::Gs1DataMatrix => "gs1datamatrix",
            Self::Gs1DmDigitalLink => "gs1dldatamatrix",
            Self::Pdf417 => "pdf417",
            Self::Aztec => "azteccode",
            Self::MaxiCode => "maxicode",
            Self::DotCode => "dotcode",
            Self::Gs1DotCode => "gs1dotcode",
            Self::Ean13 => "ean13",
            Self::Ean8 => "ean8",
            Self::UpcA => "upca",
            Self::UpcE => "upce",
            Self::Code128 => "code128",
            Self::Code128A => "code128a",
            Self::Code128B => "code128b",
            Self::Code128C => "code128c",
            Self::Gs1_128 => "gs1-128",
            Self::Code39 => "code39",
            Self::Code93 => "code93",
            Self::Codabar => "rationalizedcodabar",
            Self::Interleaved2Of5 => "interleaved2of5",
            Self::Itf14 => "itf14",
            Self::Msi => "msi",
            Self::Pharmacode => "pharmacode",
            Self::DataBarOmni => "databaromni",
            Self::DataBarTruncated => "databartruncated",
            Self::DataBarStacked => "databarstacked",
            Self::DataBarStackedOmni => "databarstackedomni",
            Self::DataBarLimited => "databarlimited",
            Self::DataBarExpanded => "databarexpanded",
            Self::DataBarExpandedStacked => "databarexpandedstacked",
            Self::RoyalMail => "royalmail",
            Self::MicroPdf417 => "micropdf417",
            Self::DataMatrixRectangular => "datamatrixrectangular",
            Self::Code11 => "code11",
            Self::Industrial2Of5 => "industrial2of5",
            Self::Matrix2Of5 => "matrix2of5",
            Self::Iata2Of5 => "iata2of5",
            Self::Code32 => "code32",
            Self::Postnet => "postnet",
            Self::Planet => "planet",
            Self::OneCode => "onecode",
            Self::Kix => "kix",
            Self::AusPost => "auspost",
            Self::Gs1_128Composite => "gs1-128composite",
            Self::Gs1Composite => "gs1composite",
            Self::Patch => "patch",
            Self::Rmqr => "rmqr",
            Self::HanXin => "hanxin",
            Self::GridMatrix => "gridmatrix",
            Self::Mailmark => "mailmark",
            Self::JapanPost => "japanpost",
            Self::Fim => "fim",
            Self::Telepen => "telepen",
            Self::PharmacodeTwoTrack => "pharmacode2",
            Self::Ean2 => "ean2",
            Self::Ean5 => "ean5",
        }
    }

    /// Whether this symbology is a 1D linear barcode (as opposed to 2D or stacked-2D).
    pub fn is_linear(self) -> bool {
        matches!(
            self,
            Self::Ean13
                | Self::Ean8
                | Self::UpcA
                | Self::UpcE
                | Self::Code128
                | Self::Code128A
                | Self::Code128B
                | Self::Code128C
                | Self::Gs1_128
                | Self::Code39
                | Self::Code93
                | Self::Codabar
                | Self::Interleaved2Of5
                | Self::Itf14
                | Self::Msi
                | Self::Pharmacode
                | Self::DataBarOmni
                | Self::DataBarTruncated
                | Self::DataBarLimited
                | Self::DataBarExpanded
                | Self::RoyalMail
                | Self::Code11
                | Self::Industrial2Of5
                | Self::Matrix2Of5
                | Self::Iata2Of5
                | Self::Code32
                | Self::Postnet
                | Self::Planet
                | Self::OneCode
                | Self::Kix
                | Self::AusPost
                | Self::Patch
                | Self::JapanPost
                | Self::Fim
                | Self::Telepen
                | Self::Ean2
                | Self::Ean5
        )
    }

    /// GS1 symbology flag (FNC1 required at start and GS1 AI semantics).
    pub fn is_gs1(self) -> bool {
        matches!(
            self,
            Self::Gs1QrCode
                | Self::Gs1QrDigitalLink
                | Self::Gs1DataMatrix
                | Self::Gs1DmDigitalLink
                | Self::Gs1_128
                | Self::Gs1DotCode
                | Self::DataBarOmni
                | Self::DataBarTruncated
                | Self::DataBarStacked
                | Self::DataBarStackedOmni
                | Self::DataBarLimited
                | Self::DataBarExpanded
                | Self::DataBarExpandedStacked
        )
    }

    /// Default AIM symbology identifier (ISO/IEC 15424) reported by conformant scanners.
    pub fn symbology_identifier(self) -> &'static str {
        match self {
            Self::QrCode => "]Q1",
            Self::Gs1QrCode | Self::Gs1QrDigitalLink => "]Q3",
            Self::MicroQrCode => "]Q1",
            Self::DataMatrix | Self::Gs1DmDigitalLink => "]d1",
            Self::Gs1DataMatrix => "]d2",
            Self::Pdf417 => "]L0",
            Self::Aztec => "]z0",
            Self::MaxiCode => "]U0",
            Self::DotCode => "]J0",
            Self::Gs1DotCode => "]J1",
            Self::Ean13 | Self::Ean8 | Self::UpcA | Self::UpcE => "]E0",
            Self::Code128 | Self::Code128A | Self::Code128B | Self::Code128C => "]C0",
            Self::Gs1_128 => "]C1",
            Self::Code39 => "]A0",
            Self::Code93 => "]G0",
            Self::Codabar => "]F0",
            Self::Interleaved2Of5 | Self::Itf14 => "]I0",
            Self::Msi => "]M0",
            Self::Pharmacode => "]p0",
            Self::DataBarOmni
            | Self::DataBarTruncated
            | Self::DataBarStacked
            | Self::DataBarStackedOmni
            | Self::DataBarLimited
            | Self::DataBarExpanded
            | Self::DataBarExpandedStacked => "]e0",
            // Postal and additional linear identifiers handled above where exact mappings apply.
            Self::RoyalMail | Self::Kix | Self::AusPost => "]X0",
            Self::MicroPdf417 => "]L4",
            Self::DataMatrixRectangular => "]d1",
            Self::Code11 => "]H0",
            Self::Industrial2Of5 | Self::Matrix2Of5 | Self::Iata2Of5 => "]I0",
            Self::Code32 => "]A0",
            Self::Postnet | Self::Planet | Self::OneCode => "]X0",
            Self::Gs1_128Composite => "]C1",
            Self::Gs1Composite => "]C1",
            Self::Patch => "",
            Self::Rmqr => "]Q1",
            Self::HanXin => "]X0",
            Self::GridMatrix => "]X0",
            Self::Mailmark => "]d1",
            Self::JapanPost => "]X0",
            Self::Fim => "]X0",
            Self::Telepen => "]B0",
            Self::PharmacodeTwoTrack => "]p0",
            Self::Ean2 | Self::Ean5 => "]E0",
        }
    }

    /// Default quiet zone in modules recommended for clean digital rendering.
    pub fn default_quiet_zone(self) -> u32 {
        match self {
            Self::QrCode | Self::Gs1QrCode | Self::Gs1QrDigitalLink => 4,
            Self::MicroQrCode => 2,
            Self::DataMatrix | Self::Gs1DataMatrix | Self::Gs1DmDigitalLink => 4,
            Self::DataMatrixRectangular => 4,
            Self::Pdf417 | Self::MicroPdf417 => 2,
            Self::Gs1_128Composite => 0,
            Self::Gs1Composite => 0,
            Self::Aztec => 2,
            Self::DotCode | Self::Gs1DotCode => 4,
            Self::MaxiCode => 4,
            Self::Ean13 | Self::UpcA => 11,
            Self::Ean8 | Self::UpcE => 7,
            Self::DataBarOmni | Self::DataBarTruncated | Self::DataBarLimited => 10,
            Self::Patch => 20,
            Self::Rmqr => 2,
            Self::HanXin => 4,
            Self::GridMatrix => 2,
            Self::Mailmark => 4,
            Self::Ean2 | Self::Ean5 => 7,
            _ => 10,
        }
    }
}

/// Coarse role category used by structure diagram legends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SegmentGroup {
    Function,
    Header,
    Data,
    ErrorCorrection,
}

/// Structural role of a segment of modules or runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SegmentRole {
    QuietZone,
    Start,
    Stop,
    Guard,
    /// One interleaved digit pair (two digits sharing a set of bars and spaces).
    Pair,
    Data,
    CheckDigit,
    Finder,
    Separator,
    Timing,
    Alignment,
    DarkModule,
    FormatInfo,
    VersionInfo,
    RowIndicator,
    PayloadCodeword,
    PadCodeword,
    EcCodeword,
    Custom(String),
}

/// A named region of the symbol carrying a specific structural role.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    /// Stable machine-readable identifier (e.g. `"finder-tl"` or `"cw-12"`).
    pub id: String,
    /// Human-readable short title in English.
    pub label: String,
    /// Semantic role category.
    pub role: SegmentRole,
    /// Coarse grouping for legends.
    pub group: SegmentGroup,
    /// For linear symbols: alternating bar/space run indices covered by this segment.
    /// For matrix symbols: `(row, col)` cell coordinates.
    pub runs: Vec<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<[usize; 2]>,
    /// Character or value carried by this segment when it maps to one symbol character
    /// (for example `"H"` for a Code 128 data character or `"05"` for a digit pair).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// Information about a single Reed-Solomon block before interleaving.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RsBlockInfo {
    /// Zero-based block index.
    pub index: usize,
    /// Number of data codewords in this block.
    pub data_len: usize,
    /// Number of error correction codewords per block.
    pub ec_len: usize,
    /// Zero-based position in the interleaved stream where this block's first data codeword lands.
    pub data_start: usize,
    /// Zero-based position in the interleaved stream where this block's first EC codeword lands.
    pub ec_start: usize,
}

/// Reed-Solomon codeword and block metadata exposed for diagnostics and visualizers.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodewordInfo {
    /// Interleaved codeword values as carried by the symbol.
    pub codewords: Vec<u16>,
    /// Number of data codewords (including length header and padding).
    pub data_codewords: usize,
    /// Number of payload codewords before padding.
    pub payload_codewords: usize,
    /// Number of padding codewords.
    pub pad_codewords: usize,
    /// Total error correction codewords.
    pub ec_codewords: usize,
    /// Index in `codewords` where the EC region begins (when contiguous).
    pub parity_start: usize,
    /// Number of RS blocks (1 if not block-interleaved).
    pub num_blocks: usize,
    /// Per-block layout details.
    pub blocks: Vec<RsBlockInfo>,
    /// For matrix codes, flat row-major index of the codeword stored in each cell
    /// (`None` for function patterns and remainder cells). Empty when not applicable.
    pub placement: Vec<Option<usize>>,
    /// Maximum number of codeword errors recoverable by pure error correction (`floor(k/2)`).
    pub repair_budget: usize,
}

/// Core geometric representation of a symbol before quiet zones and scaling.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Geometry {
    /// 1D linear symbol as alternating bar (`true`) / space (`false`) runs in module units.
    Linear {
        /// Alternating run widths starting with a bar run. Empty runs are omitted.
        runs: Vec<u16>,
        /// Optional per-bar heights in relative units (parallel to bar runs, or empty for uniform height).
        bar_heights: Vec<f32>,
    },
    /// Variable-width / variable-height postal barcode geometry in physical units.
    LinearVariable {
        /// Alternating bar and space widths (even indices are bars).
        widths: Vec<f32>,
        /// Bar heights in inches (one per bar, indexed by `i / 2`).
        bar_heights_in: Vec<f32>,
        /// Bar baseline offsets from the bottom of the bar band in inches (one per bar).
        bar_baselines_in: Vec<f32>,
        /// Reference symbol height in inches used to scale bar heights proportionally.
        height_in: f32,
    },
    /// Square or rectangular module matrix (2D symbols, stacked PDF417/DotCode core rows, stacked DataBar).
    Matrix {
        width: u32,
        height: u32,
        /// Row-major dark flags (`1` = dark module, `0` = light).
        dark: Vec<u8>,
    },
    /// Hexagonal module grid used by MaxiCode, expressed in hex-lattice coordinates
    /// (`x` in hex pitch units, `y` in row pitch units), plus bullseye centre rings.
    HexGrid {
        /// Dark hex centres `(col, row)` on the hex lattice.
        cells: Vec<[u16; 2]>,
        /// Bullseye rings as `(center_x, center_y, outer_radius)` in hex module pitch units.
        rings: Vec<(f32, f32, f32)>,
        /// Total lattice width in hex column units.
        cols: u32,
        /// Total lattice height in rows.
        rows: u32,
    },
}

/// Encoding metadata attached to every `Symbol`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SymbolMeta {
    pub symbology: SymbologyId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ec_level: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eci: Option<u32>,
    /// AIM symbology identifier string (e.g. `"]Q1"`, `"]C1"`).
    pub symbology_identifier: String,
    /// Human-readable interpretation (HRI) text for this symbol.
    pub hri: String,
    /// Default quiet zone in modules on each side.
    pub quiet_zone: u32,
}

/// A fully encoded symbol with optional structure metadata, ready for rendering.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Symbol {
    pub symbology: SymbologyId,
    pub geometry: Geometry,
    #[serde(default)]
    pub segments: Vec<Segment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codewords: Option<CodewordInfo>,
    pub meta: SymbolMeta,
}

impl Symbol {
    /// Builds the core dark/light module matrix without quiet zones.
    /// Linear symbols return a 1-row matrix; hex grids rasterize hex centres onto lattice cells.
    pub fn core_matrix(&self) -> (u32, u32, Vec<u8>) {
        match &self.geometry {
            Geometry::Linear { runs, .. } => {
                let total: u32 = runs.iter().map(|&w| u32::from(w)).sum();
                let mut row = Vec::with_capacity(total as usize);
                for (i, &w) in runs.iter().enumerate() {
                    let v = if i % 2 == 0 { 1 } else { 0 };
                    row.extend(std::iter::repeat_n(v, w as usize));
                }
                (total, 1, row)
            }
            Geometry::LinearVariable { widths, .. } => {
                let mut row = Vec::new();
                for (i, &w) in widths.iter().enumerate() {
                    let units = (w * 4.0).round().max(0.0) as usize;
                    let v = if i % 2 == 0 { 1 } else { 0 };
                    row.extend(std::iter::repeat_n(v, units));
                }
                (row.len() as u32, 1, row)
            }
            Geometry::Matrix {
                width,
                height,
                dark,
            } => (*width, *height, dark.clone()),
            Geometry::HexGrid {
                cells, cols, rows, ..
            } => {
                let mut dark = vec![0u8; (*cols as usize) * (*rows as usize)];
                for cell in cells {
                    let (c, r) = (cell[0] as usize, cell[1] as usize);
                    if c < *cols as usize && r < *rows as usize {
                        dark[r * (*cols as usize) + c] = 1;
                    }
                }
                (*cols, *rows, dark)
            }
        }
    }
}

/// Error correction level selector supporting both QR letter levels and numeric PDF417 levels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum EcLevelInput {
    Letter(String),
    Number(u8),
}

fn de_opt_string_or_num<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct StrOrNum;
    impl<'de> serde::de::Visitor<'de> for StrOrNum {
        type Value = Option<String>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a string, number, or null")
        }
        fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
            Ok(Some(v.to_string()))
        }
        fn visit_string<E: serde::de::Error>(self, v: String) -> Result<Self::Value, E> {
            Ok(Some(v))
        }
        fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Self::Value, E> {
            Ok(Some(v.to_string()))
        }
        fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Self::Value, E> {
            Ok(Some(v.to_string()))
        }
        fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Self::Value, E> {
            Ok(Some(v.to_string()))
        }
    }
    deserializer.deserialize_any(StrOrNum)
}

/// Encoding options accepted by the SymbolGen facade, CLI, C ABI and WebAssembly layers.
/// Unknown fields in JSON are ignored for forward compatibility.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EncodeOptions {
    /// Error correction level: QR/Micro QR letter (`"L"`, `"M"`, `"Q"`, `"H"`), PDF417 and
    /// MicroPDF417 numeric level `0..8`, Aztec percentage `5..95`. Accepts a string or number.
    pub ec_level: Option<EcLevelInput>,
    /// Forced QR version 1..40 or Data Matrix symbol size in `"RxC"` form (accepts numbers or strings).
    #[serde(default, deserialize_with = "de_opt_string_or_num")]
    pub version: Option<String>,
    /// Forced QR mask 0..7.
    pub mask: Option<u8>,
    /// Data Matrix symbol shape (`"square"` or `"rectangle"`).
    pub format: Option<String>,
    /// Mode selector: QR mode (`auto`, `numeric`, `alphanumeric`, `byte`) or numeric symbology mode
    /// (for example MaxiCode mode `2..6`, passed as a JSON string or number).
    #[serde(default, deserialize_with = "de_opt_string_or_num")]
    pub mode: Option<String>,
    /// Raw byte payload for QR byte mode (JSON array of byte values `0..255`). When non-empty,
    /// the QR encoder emits one byte-mode segment containing these bytes verbatim and ignores
    /// `text` (which may then be omitted or empty). Only `qrcode` supports this option.
    pub bytes: Option<Vec<u8>>,
    /// Maximum version used during automatic QR version selection (defaults to 40).
    pub max_auto_byte_version: Option<u32>,
    /// Requested columns (PDF417, DotCode, DataBar Expanded Stacked segments per row).
    pub columns: Option<u32>,
    /// Requested rows (PDF417, DotCode, Data Bar Expanded Stacked).
    pub rows: Option<u32>,
    /// PDF417 row height multiplier.
    pub row_mult: Option<u32>,
    /// Include a check digit for symbologies where it is optional (MSI, Code 39, Codabar, ITF).
    pub include_check: Option<bool>,
    /// Validate check digits already present in the input.
    pub validate_check: Option<bool>,
    /// MSI check digit type (`mod10`, `mod11`, `ncrmod11`, etc.).
    pub check_type: Option<String>,
    /// DataBar Expanded segment width / stacked columns.
    pub segments_per_row: Option<u32>,
    /// MaxiCode symbol mode (2, 3, 4, 5, 6).
    pub mode_maxi: Option<u8>,
    /// MaxiCode structured append (`NM` encoding Nth of M symbols as integer, e.g. 12..88).
    pub sam: Option<i32>,
    /// Use legacy MaxiCode high-level encoder (unsupported in favour of the DP optimal encoder).
    pub legacyencoder: Option<bool>,
    /// Aspect ratio hint (for example DotCode width/height ratio, default 1.5).
    pub ratio: Option<f64>,
    /// Fast mask selection mode (DotCode; accepts the first passing mask threshold).
    pub fast: Option<bool>,
    /// Enable `^` escape and FNC parsing in input text (DotCode, QR, etc.).
    pub parse: Option<bool>,
    /// Enable `^FNC1`, `^FNC3`, `^ECInnnnnn` parsing without full `^` escape parsing.
    pub parsefnc: Option<bool>,
    /// Draw 2D modules as separated dots (DotCode default style).
    pub dotty: Option<bool>,
    /// Enable Data Matrix DMRE extended rectangular sizes.
    pub dmre: Option<bool>,
    /// Data Matrix symbol size in `"RxC"` form.
    pub version_str: Option<String>,
    /// Aztec additional error correction codewords (default 3).
    pub ecaddchars: Option<i32>,
    /// Aztec reader initialisation flag.
    pub readerinit: Option<bool>,
    /// Aztec forced layer count.
    pub layers: Option<i32>,
    /// Raw bitstring input mode.
    pub raw: Option<bool>,
    /// MicroPDF417 compact-CCA mode (raw codewords without row address patterns).
    pub cca: Option<bool>,
    /// MicroPDF417 compact-CCB mode (PDF417 compact 2D component payload).
    pub ccb: Option<bool>,
    /// GS1 Composite component version (`"a"`, `"b"` or `"c"`).
    pub cc_version: Option<String>,
    /// GS1 Composite component column count.
    pub cc_columns: Option<i32>,
    /// Linear bar height in millimetres for linear and composite symbols.
    pub height: Option<f64>,
    /// EAN/UPC 2- or 5-digit supplemental add-on digits appended to the main symbol.
    pub addon: Option<String>,
    /// PDF417 Compact/Truncated: omit the right row-indicator column and shorten the stop pattern.
    pub truncated: Option<bool>,
    /// Macro PDF417 segment index (0-based).
    pub macro_segment_index: Option<u32>,
    /// Macro PDF417 file ID (1-8 digits, e.g. `"12345"` or `"00001"`).
    pub macro_file_id: Option<String>,
    /// Macro PDF417: marks this symbol as the last segment (emits the EOB control block).
    pub macro_last: Option<bool>,
    /// Macro PDF417 total number of segments (optional header field, 1-99999).
    pub macro_segment_count: Option<u32>,
    /// QR Structured Append header (symbol index, total symbols, parity byte).
    pub structured_append: Option<StructuredAppend>,
    /// MaxiCode / Aztec extended numeric parameters via a free-form JSON object.
    pub extra: Option<serde_json::Map<String, serde_json::Value>>,
}

/// QR Structured Append descriptor (ISO/IEC 18004 §8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StructuredAppend {
    /// Zero-based position of this symbol in the sequence (0..total-1).
    pub index: u8,
    /// Total number of symbols in the sequence (2..16).
    pub total: u8,
    /// XOR parity byte computed over all message bytes of the sequence.
    pub parity: u8,
}

/// Computes the QR Structured Append XOR parity byte over the supplied segments.
pub fn structured_append_parity(parts: &[&str]) -> u8 {
    let mut parity = 0u8;
    for part in parts {
        for b in part.as_bytes() {
            parity ^= *b;
        }
    }
    parity
}

impl EncodeOptions {
    /// Returns the QR letter EC level (`L`, `M`, `Q` or `H`).
    pub fn qr_ec_level_str(&self) -> String {
        if let Some(v) = &self.ec_level {
            let s = match v {
                EcLevelInput::Letter(s) => s.to_uppercase(),
                EcLevelInput::Number(n) => match n {
                    0 => "L".into(),
                    1 => "M".into(),
                    2 => "Q".into(),
                    _ => "H".into(),
                },
            };
            if matches!(s.as_str(), "L" | "M" | "Q" | "H") {
                return s;
            }
        }
        "M".to_string()
    }

    /// Returns the numeric EC level (PDF417 and MicroPDF417).
    pub fn numeric_ec_level(&self, default: u8) -> u8 {
        match &self.ec_level {
            Some(EcLevelInput::Number(n)) => *n,
            Some(EcLevelInput::Letter(s)) => s.trim().parse::<u8>().unwrap_or(default),
            None => default,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbology_names_round_trip() {
        assert_eq!(SYMBOLOGY_NAMES.len(), 61);
        for name in SYMBOLOGY_NAMES {
            let id = SymbologyId::from_name(name)
                .unwrap_or_else(|| panic!("{name} does not resolve to a symbology"));
            assert!(
                id.name().eq_ignore_ascii_case(name),
                "{name} does not match canonical name {}",
                id.name()
            );
        }
    }
}
