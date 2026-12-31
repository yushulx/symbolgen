//! `symbolgen-core` — pure-Rust symbology encoders and structure-annotated symbol model.
//!
//! Every encoder produces a [`Symbol`] value carrying geometric primitives plus structural
//! segment labels (finder patterns, guards, data and Reed-Solomon codewords). This design lets the
//! same encoding core drive bitmap/SVG renderers, structure diagrams and error-correction labs.

pub(crate) mod cjk;
pub mod common;
pub mod encoders;
pub mod error;
pub mod gs1;
pub mod model;
pub(crate) mod tables;

pub use error::{EncodeError, EncodeResult};
pub use model::{
    structured_append_parity, CodewordInfo, EcLevelInput, EncodeOptions, Geometry, RsBlockInfo,
    Segment, SegmentGroup, SegmentRole, StructuredAppend, Symbol, SymbolMeta, SymbologyId,
    SYMBOLOGY_NAMES,
};

/// Encodes text in the requested symbology with default options.
pub fn encode(symbology: SymbologyId, text: &str) -> EncodeResult<Symbol> {
    encode_with_options(symbology, text, &EncodeOptions::default())
}

/// Encodes text in the requested symbology with explicit encoding options.
pub fn encode_with_options(
    symbology: SymbologyId,
    text: &str,
    opts: &EncodeOptions,
) -> EncodeResult<Symbol> {
    use encoders::{aztec, datamatrix, linear, pdf417, qr};
    if opts.bytes.as_ref().is_some_and(|b| !b.is_empty())
        && (symbology != SymbologyId::QrCode || opts.format.as_deref() == Some("micro"))
    {
        return Err(EncodeError::param(
            "bytes",
            symbology.name().to_string(),
            "the bytes option is only supported for qrcode",
        ));
    }
    match symbology {
        SymbologyId::MicroQrCode => encoders::microqr::encode_microqr_symbol(symbology, text, opts),
        SymbologyId::QrCode | SymbologyId::Gs1QrCode | SymbologyId::Gs1QrDigitalLink => {
            if symbology == SymbologyId::QrCode && opts.format.as_deref() == Some("micro") {
                encoders::microqr::encode_microqr_symbol(SymbologyId::MicroQrCode, text, opts)
            } else {
                qr::encode_qr_symbol(symbology, text, opts)
            }
        }
        SymbologyId::Pdf417 => pdf417::encode_pdf417_symbol(symbology, text, opts),
        SymbologyId::MicroPdf417 => encoders::micropdf417::encode_micropdf417_symbol(text, opts),
        SymbologyId::Gs1_128Composite => {
            encoders::gs1composite::encode_gs1_128_composite(text, opts)
        }
        SymbologyId::Gs1Composite => encoders::gs1composite::encode_gs1_composite(text, opts),
        SymbologyId::Patch => encoders::patch::encode_patch_code(text, opts),
        SymbologyId::DataMatrix
        | SymbologyId::Gs1DataMatrix
        | SymbologyId::Gs1DmDigitalLink
        | SymbologyId::DataMatrixRectangular => {
            datamatrix::encode_datamatrix_symbol(symbology, text, opts)
        }
        SymbologyId::Aztec => aztec::encode_aztec_symbol(text, opts),
        SymbologyId::MaxiCode => encoders::maxicode::encode_maxicode_symbol(text, opts),
        SymbologyId::DotCode | SymbologyId::Gs1DotCode => {
            encoders::dotcode::encode_dotcode_symbol(symbology, text, opts)
        }
        SymbologyId::Ean13
        | SymbologyId::Ean8
        | SymbologyId::UpcA
        | SymbologyId::UpcE
        | SymbologyId::Ean2
        | SymbologyId::Ean5 => linear::encode_ean_upc(symbology, text, opts),
        SymbologyId::Code128
        | SymbologyId::Code128A
        | SymbologyId::Code128B
        | SymbologyId::Code128C
        | SymbologyId::Gs1_128 => linear::encode_code128(symbology, text, opts),
        SymbologyId::Code39 => linear::encode_code39(text, opts),
        SymbologyId::Code93 => linear::encode_code93(text, opts),
        SymbologyId::Interleaved2Of5 | SymbologyId::Itf14 => {
            linear::encode_itf(symbology, text, opts)
        }
        SymbologyId::Msi => linear::encode_msi(text, opts),
        SymbologyId::Pharmacode => linear::encode_pharmacode(text),
        SymbologyId::Codabar => linear::encode_codabar(text, opts),
        SymbologyId::DataBarOmni => encoders::databar_omni::encode_rss14_core(
            text,
            encoders::databar_omni::DataBarRssFormat::Omni,
            symbology,
        ),
        SymbologyId::DataBarTruncated => encoders::databar_omni::encode_rss14_core(
            text,
            encoders::databar_omni::DataBarRssFormat::Truncated,
            symbology,
        ),
        SymbologyId::DataBarStacked => encoders::databar_omni::encode_rss14_core(
            text,
            encoders::databar_omni::DataBarRssFormat::Stacked,
            symbology,
        ),
        SymbologyId::DataBarStackedOmni => encoders::databar_omni::encode_rss14_core(
            text,
            encoders::databar_omni::DataBarRssFormat::StackedOmni,
            symbology,
        ),
        SymbologyId::DataBarLimited => {
            encoders::databar_limited::encode_databar_limited(text, opts)
        }
        SymbologyId::DataBarExpanded | SymbologyId::DataBarExpandedStacked => {
            encoders::databar_expanded::encode_databar_expanded_symbol(symbology, text, opts)
        }
        SymbologyId::Code11 => encoders::extra_1d::encode_code11(text, opts),
        SymbologyId::Industrial2Of5 | SymbologyId::Iata2Of5 | SymbologyId::Matrix2Of5 => {
            encoders::extra_1d::encode_code25_variant(symbology, text, opts)
        }
        SymbologyId::Code32 => encoders::extra_1d::encode_code32(text, opts),
        SymbologyId::Postnet | SymbologyId::Planet => {
            encoders::extra_1d::encode_postnet_planet(symbology, text, opts)
        }
        SymbologyId::RoyalMail | SymbologyId::Kix => {
            encoders::extra_1d::encode_royalmail_kix(symbology, text, opts)
        }
        SymbologyId::OneCode => encoders::extra_1d::encode_onecode(text),
        SymbologyId::AusPost => encoders::extra_1d::encode_auspost(text, opts),
        SymbologyId::Fim => encoders::longtail::encode_fim(text, opts),
        SymbologyId::Telepen => encoders::longtail::encode_telepen(text, opts),
        SymbologyId::PharmacodeTwoTrack => encoders::longtail::encode_pharmacode_two(text, opts),
        SymbologyId::JapanPost => encoders::longtail::encode_japanpost(text, opts),
        SymbologyId::Rmqr => encoders::rmqr::encode_rmqr(symbology, text, opts),
        SymbologyId::HanXin => encoders::hanxin::encode_hanxin(text, opts),
        SymbologyId::GridMatrix => encoders::gridmtx::encode_gridmtx(text, opts),
        SymbologyId::Mailmark => encoders::mailmark::encode_mailmark(text, opts),
    }
}
