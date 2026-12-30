//! ICAO Doc 9303 Machine Readable Zone (MRZ) builder and parser for TD1, TD2, TD3, MRVA and MRVB.

use serde_json::{json, Map, Value};

/// MRZ 7-3-1 check digit calculation.
pub fn check_digit(data: &str) -> char {
    let weights = [7u32, 3, 1];
    let mut total = 0u32;
    for (i, c) in data.chars().enumerate() {
        let up = c.to_ascii_uppercase();
        let v = match up {
            '0'..='9' => up as u32 - '0' as u32,
            'A'..='Z' => up as u32 - 'A' as u32 + 10,
            _ => 0,
        };
        total += v * weights[i % 3];
    }
    char::from_digit(total % 10, 10).unwrap_or('0')
}

/// ICAO Doc 9303 Part 3 §6.A transliteration of multinational Latin-based characters.
///
/// Variants are listed in the order the standard gives them (for the five rows that allow
/// a choice by the issuing State).
const ICAO_TABLE_A: &[(char, &[&str])] = &[
    ('\u{00C0}', &["A"]),              // À  A grave
    ('\u{00C1}', &["A"]),              // Á  A acute
    ('\u{00C2}', &["A"]),              // Â  A circumflex
    ('\u{00C3}', &["A"]),              // Ã  A tilde
    ('\u{00C4}', &["AE", "A"]),        // Ä  A diaeresis
    ('\u{00C5}', &["AA", "A"]),        // Å  A ring above
    ('\u{00C6}', &["AE"]),             // Æ  ligature AE
    ('\u{00C7}', &["C"]),              // Ç  C cedilla
    ('\u{00C8}', &["E"]),              // È  E grave
    ('\u{00C9}', &["E"]),              // É  E acute
    ('\u{00CA}', &["E"]),              // Ê  E circumflex
    ('\u{00CB}', &["E"]),              // Ë  E diaeresis
    ('\u{00CC}', &["I"]),              // Ì  I grave
    ('\u{00CD}', &["I"]),              // Í  I acute
    ('\u{00CE}', &["I"]),              // Î  I circumflex
    ('\u{00CF}', &["I"]),              // Ï  I diaeresis
    ('\u{00D0}', &["D"]),              // Ð  Eth
    ('\u{00D1}', &["N", "NXX"]),       // Ñ  N tilde
    ('\u{00D2}', &["O"]),              // Ò  O grave
    ('\u{00D3}', &["O"]),              // Ó  O acute
    ('\u{00D4}', &["O"]),              // Ô  O circumflex
    ('\u{00D5}', &["O"]),              // Õ  O tilde
    ('\u{00D6}', &["OE", "O"]),        // Ö  O diaeresis
    ('\u{00D8}', &["OE"]),             // Ø  O stroke
    ('\u{00D9}', &["U"]),              // Ù  U grave
    ('\u{00DA}', &["U"]),              // Ú  U acute
    ('\u{00DB}', &["U"]),              // Û  U circumflex
    ('\u{00DC}', &["UE", "UXX", "U"]), // Ü  U diaeresis
    ('\u{00DD}', &["Y"]),              // Ý  Y acute
    ('\u{00DE}', &["TH"]),             // Þ  Thorn (Iceland)
    ('\u{0100}', &["A"]),              // Ā  A macron
    ('\u{0102}', &["A"]),              // Ă  A breve
    ('\u{0104}', &["A"]),              // Ą  A ogonek
    ('\u{0106}', &["C"]),              // Ć  C acute
    ('\u{0108}', &["C"]),              // Ĉ  C circumflex
    ('\u{010A}', &["C"]),              // Ċ  C dot above
    ('\u{010C}', &["C"]),              // Č  C caron
    ('\u{010E}', &["D"]),              // Ď  D caron
    ('\u{0110}', &["D"]),              // Đ  D stroke
    ('\u{0112}', &["E"]),              // Ē  E macron
    ('\u{0114}', &["E"]),              // Ĕ  E breve
    ('\u{0116}', &["E"]),              // Ė  E dot above
    ('\u{0118}', &["E"]),              // Ę  E ogonek
    ('\u{011A}', &["E"]),              // Ě  E caron
    ('\u{011C}', &["G"]),              // Ĝ  G circumflex
    ('\u{011E}', &["G"]),              // Ğ  G breve
    ('\u{0120}', &["G"]),              // Ġ  G dot above
    ('\u{0122}', &["G"]),              // Ģ  G cedilla
    ('\u{0124}', &["H"]),              // Ĥ  H circumflex
    ('\u{0126}', &["H"]),              // Ħ  H stroke
    ('\u{0128}', &["I"]),              // Ĩ  I tilde
    ('\u{012A}', &["I"]),              // Ī  I macron
    ('\u{012C}', &["I"]),              // Ĭ  I breve
    ('\u{012E}', &["I"]),              // Į  I ogonek
    ('\u{0130}', &["I"]),              // İ  I dot above
    ('\u{0131}', &["I"]),              // ı  I without dot (Turkey)
    ('\u{0132}', &["IJ"]),             // Ĳ  ligature IJ
    ('\u{0134}', &["J"]),              // Ĵ  J circumflex
    ('\u{0136}', &["K"]),              // Ķ  K cedilla
    ('\u{0139}', &["L"]),              // Ĺ  L acute
    ('\u{013B}', &["L"]),              // Ļ  L cedilla
    ('\u{013D}', &["L"]),              // Ľ  L caron
    ('\u{013F}', &["L"]),              // Ŀ  L middle dot
    ('\u{0141}', &["L"]),              // Ł  L stroke
    ('\u{0143}', &["N"]),              // Ń  N acute
    ('\u{0145}', &["N"]),              // Ņ  N cedilla
    ('\u{0147}', &["N"]),              // Ň  N caron
    ('\u{014A}', &["N"]),              // Ŋ  Eng
    ('\u{014C}', &["O"]),              // Ō  O macron
    ('\u{014E}', &["O"]),              // Ŏ  O breve
    ('\u{0150}', &["O"]),              // Ő  O double acute
    ('\u{0152}', &["OE"]),             // Œ  ligature OE
    ('\u{0154}', &["R"]),              // Ŕ  R acute
    ('\u{0156}', &["R"]),              // Ŗ  R cedilla
    ('\u{0158}', &["R"]),              // Ř  R caron
    ('\u{015A}', &["S"]),              // Ś  S acute
    ('\u{015C}', &["S"]),              // Ŝ  S circumflex
    ('\u{015E}', &["S"]),              // Ş  S cedilla
    ('\u{0160}', &["S"]),              // Š  S caron
    ('\u{0162}', &["T"]),              // Ţ  T cedilla
    ('\u{0164}', &["T"]),              // Ť  T caron
    ('\u{0166}', &["T"]),              // Ŧ  T stroke
    ('\u{0168}', &["U"]),              // Ũ  U tilde
    ('\u{016A}', &["U"]),              // Ū  U macron
    ('\u{016C}', &["U"]),              // Ŭ  U breve
    ('\u{016E}', &["U"]),              // Ů  U ring above
    ('\u{0170}', &["U"]),              // Ű  U double acute
    ('\u{0172}', &["U"]),              // Ų  U ogonek
    ('\u{0174}', &["W"]),              // Ŵ  W circumflex
    ('\u{0176}', &["Y"]),              // Ŷ  Y circumflex
    ('\u{0178}', &["Y"]),              // Ÿ  Y diaeresis
    ('\u{0179}', &["Z"]),              // Ź  Z acute
    ('\u{017B}', &["Z"]),              // Ż  Z dot above
    ('\u{017D}', &["Z"]),              // Ž  Z caron
    ('\u{1E9E}', &["SS"]),             // ẞ  double s (Germany)
];

/// ICAO Doc 9303 Part 3 §6.B Cyrillic characters: the base (Russian) column.
///
/// Language-conditional rows and the Ukrainian first-character forms are applied in
/// [`icao_cyrillic_char`].
const ICAO_TABLE_B: &[(char, &str)] = &[
    ('\u{0401}', "E"),    // Ё   Belarusian = IO
    ('\u{0402}', "D"),    // Ђ   (printed Ћ — glyph slip; U+0402 is Dje)
    ('\u{0404}', "IE"),   // Є   Ukrainian first character = YE
    ('\u{0405}', "DZ"),   // Ѕ
    ('\u{0406}', "I"),    // І
    ('\u{0407}', "I"),    // Ї   Ukrainian first character = YI
    ('\u{0408}', "J"),    // Ј
    ('\u{0409}', "LJ"),   // Љ
    ('\u{040A}', "NJ"),   // Њ
    ('\u{040C}', "K"),    // Ќ   Macedonian = KJ
    ('\u{040E}', "U"),    // Ў   (printed lowercase — glyph slip)
    ('\u{040F}', "DZ"),   // Џ   Macedonian = DJ
    ('\u{0410}', "A"),    // А
    ('\u{0411}', "B"),    // Б
    ('\u{0412}', "V"),    // В
    ('\u{0413}', "G"),    // Г   Belarusian, Serbian, Ukrainian = H
    ('\u{0414}', "D"),    // Д
    ('\u{0415}', "E"),    // Е
    ('\u{0416}', "ZH"),   // Ж   Serbian = Z
    ('\u{0417}', "Z"),    // З
    ('\u{0418}', "I"),    // И   Ukrainian = Y
    ('\u{0419}', "I"),    // Й   Ukrainian first character = Y
    ('\u{041A}', "K"),    // К
    ('\u{041B}', "L"),    // Л
    ('\u{041C}', "M"),    // М
    ('\u{041D}', "N"),    // Н
    ('\u{041E}', "O"),    // О
    ('\u{041F}', "P"),    // П
    ('\u{0420}', "R"),    // Р
    ('\u{0421}', "S"),    // С
    ('\u{0422}', "T"),    // Т
    ('\u{0423}', "U"),    // У
    ('\u{0424}', "F"),    // Ф
    ('\u{0425}', "KH"),   // Х   Serbian, Macedonian = H
    ('\u{0426}', "TS"),   // Ц   Serbian, Macedonian = C
    ('\u{0427}', "CH"),   // Ч   Serbian = C
    ('\u{0428}', "SH"),   // Ш   Serbian = S
    ('\u{0429}', "SHCH"), // Щ   Bulgarian = SHT
    ('\u{042A}', "IE"),   // Ъ
    ('\u{042B}', "Y"),    // Ы
    ('\u{042D}', "E"),    // Э
    ('\u{042E}', "IU"),   // Ю   Ukrainian first character = YU
    ('\u{042F}', "IA"),   // Я   Ukrainian first character = YA
    ('\u{046A}', "U"),    // Ѫ
    ('\u{0474}', "Y"),    // Ѵ   (printed Latin V — glyph slip; U+0474 is Izhitsa)
    ('\u{0490}', "G"),    // Ґ
    ('\u{0492}', "G"),    // Ғ   Macedonian = GJ
    ('\u{04BA}', "C"),    // Һ
];

/// Which of the ICAO 9303 §6.A alternatives to choose where a character has more than one
/// recommended transliteration (the issuing State decides).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransliterationStyle {
    /// Digraph/doubled form: Ä→AE, Å→AA, Ö→OE, Ü→UE (the default, e.g. German names).
    Expanded,
    /// Base letter only: Ä→A, Å→A, Ö→O, Ü→U, Ñ→N.
    Simple,
    /// Spanish-style suffix: Ñ→NXX, Ü→UXX; other rows follow the expanded form.
    XxSuffix,
}

impl TransliterationStyle {
    /// Parses `expanded`, `simple` or `xxsuffix` (case-insensitive).
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "" | "expanded" | "expand" | "default" => Some(Self::Expanded),
            "simple" => Some(Self::Simple),
            "xxsuffix" | "xx" | "xx_suffix" | "suffix" => Some(Self::XxSuffix),
            _ => None,
        }
    }
}

/// Language column of the ICAO 9303 §6.B Cyrillic table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CyrillicLanguage {
    /// The unnamed (base) column, effectively Russian.
    Russian,
    Belarusian,
    Bulgarian,
    Serbian,
    Ukrainian,
    Macedonian,
}

impl CyrillicLanguage {
    /// Parses a language name such as `russian`, `ukrainian` or `serbian`.
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "" | "russian" | "ru" | "rus" => Some(Self::Russian),
            "belarusian" | "belorussian" | "be" | "bel" => Some(Self::Belarusian),
            "bulgarian" | "bg" | "bul" => Some(Self::Bulgarian),
            "serbian" | "sr" | "srp" => Some(Self::Serbian),
            "ukrainian" | "uk" | "ukr" => Some(Self::Ukrainian),
            "macedonian" | "mk" | "mkd" => Some(Self::Macedonian),
            _ => None,
        }
    }
}

/// Transliteration options used when sanitizing MRZ fields.
#[derive(Debug, Clone, Copy)]
pub struct TransliterationOptions {
    pub style: TransliterationStyle,
    pub cyrillic: CyrillicLanguage,
    /// Use the built-in surname pinyin table for common Chinese characters.
    pub pinyin: bool,
}

impl Default for TransliterationOptions {
    fn default() -> Self {
        Self {
            style: TransliterationStyle::Expanded,
            cyrillic: CyrillicLanguage::Russian,
            pinyin: false,
        }
    }
}

/// Built-in pinyin readings for common Chinese surnames (surname context, e.g. 单→SHAN,
/// 解→XIE, 曾→ZENG). Given names and other characters need caller-supplied pinyin
/// (`surnameLatin` / `givenNamesLatin`) because homographs are ambiguous.
const PINYIN_SURNAMES: &[(char, &str)] = &[
    ('丁', "DING"),
    ('万', "WAN"),
    ('东', "DONG"),
    ('严', "YAN"),
    ('乌', "WU"),
    ('乐', "YUE"),
    ('乔', "QIAO"),
    ('于', "YU"),
    ('仇', "QIU"),
    ('仰', "YANG"),
    ('仲', "ZHONG"),
    ('任', "REN"),
    ('伊', "YI"),
    ('伍', "WU"),
    ('伏', "FU"),
    ('何', "HE"),
    ('余', "YU"),
    ('侯', "HOU"),
    ('俞', "YU"),
    ('倪', "NI"),
    ('傅', "FU"),
    ('储', "CHU"),
    ('元', "YUAN"),
    ('党', "DANG"),
    ('全', "QUAN"),
    ('关', "GUAN"),
    ('冉', "RAN"),
    ('冯', "FENG"),
    ('冷', "LENG"),
    ('凌', "LING"),
    ('刘', "LIU"),
    ('利', "LI"),
    ('劳', "LAO"),
    ('包', "BAO"),
    ('区', "OU"),
    ('华', "HUA"),
    ('卓', "ZHUO"),
    ('单', "SHAN"),
    ('卜', "BU"),
    ('卢', "LU"),
    ('印', "YIN"),
    ('厉', "LI"),
    ('叶', "YE"),
    ('司', "SI"),
    ('吉', "JI"),
    ('向', "XIANG"),
    ('吕', "LYU"),
    ('吴', "WU"),
    ('周', "ZHOU"),
    ('和', "HE"),
    ('唐', "TANG"),
    ('国', "GUO"),
    ('夏', "XIA"),
    ('姚', "YAO"),
    ('姜', "JIANG"),
    ('姬', "JI"),
    ('孔', "KONG"),
    ('孙', "SUN"),
    ('孟', "MENG"),
    ('季', "JI"),
    ('宁', "NING"),
    ('安', "AN"),
    ('宋', "SONG"),
    ('宗', "ZONG"),
    ('宣', "XUAN"),
    ('宫', "GONG"),
    ('宿', "SU"),
    ('寇', "KOU"),
    ('富', "FU"),
    ('寿', "SHOU"),
    ('封', "FENG"),
    ('尚', "SHANG"),
    ('尹', "YIN"),
    ('居', "JU"),
    ('屈', "QU"),
    ('屠', "TU"),
    ('山', "SHAN"),
    ('崔', "CUI"),
    ('左', "ZUO"),
    ('巫', "WU"),
    ('师', "SHI"),
    ('席', "XI"),
    ('常', "CHANG"),
    ('平', "PING"),
    ('庄', "ZHUANG"),
    ('应', "YING"),
    ('庞', "PANG"),
    ('康', "KANG"),
    ('廉', "LIAN"),
    ('廖', "LIAO"),
    ('张', "ZHANG"),
    ('强', "QIANG"),
    ('彭', "PENG"),
    ('徐', "XU"),
    ('惠', "HUI"),
    ('成', "CHENG"),
    ('戴', "DAI"),
    ('房', "FANG"),
    ('文', "WEN"),
    ('方', "FANG"),
    ('施', "SHI"),
    ('时', "SHI"),
    ('明', "MING"),
    ('易', "YI"),
    ('晏', "YAN"),
    ('景', "JING"),
    ('曲', "QU"),
    ('曹', "CAO"),
    ('曾', "ZENG"),
    ('朱', "ZHU"),
    ('朴', "PIAO"),
    ('权', "QUAN"),
    ('李', "LI"),
    ('杜', "DU"),
    ('杨', "YANG"),
    ('杭', "HANG"),
    ('林', "LIN"),
    ('柏', "BAI"),
    ('查', "ZHA"),
    ('柯', "KE"),
    ('柳', "LIU"),
    ('柴', "CHAI"),
    ('桂', "GUI"),
    ('桑', "SANG"),
    ('梁', "LIANG"),
    ('梅', "MEI"),
    ('樊', "FAN"),
    ('欧', "OU"),
    ('步', "BU"),
    ('武', "WU"),
    ('段', "DUAN"),
    ('殷', "YIN"),
    ('毕', "BI"),
    ('毛', "MAO"),
    ('江', "JIANG"),
    ('池', "CHI"),
    ('汤', "TANG"),
    ('汪', "WANG"),
    ('沈', "SHEN"),
    ('沙', "SHA"),
    ('洪', "HONG"),
    ('浦', "PU"),
    ('温', "WEN"),
    ('游', "YOU"),
    ('滕', "TENG"),
    ('满', "MAN"),
    ('潘', "PAN"),
    ('焦', "JIAO"),
    ('熊', "XIONG"),
    ('燕', "YAN"),
    ('牛', "NIU"),
    ('牧', "MU"),
    ('王', "WANG"),
    ('班', "BAN"),
    ('甄', "ZHEN"),
    ('甘', "GAN"),
    ('田', "TIAN"),
    ('申', "SHEN"),
    ('白', "BAI"),
    ('皮', "PI"),
    ('盖', "GE"),
    ('盛', "SHENG"),
    ('石', "SHI"),
    ('祁', "QI"),
    ('祖', "ZU"),
    ('祝', "ZHU"),
    ('秋', "QIU"),
    ('秦', "QIN"),
    ('程', "CHENG"),
    ('穆', "MU"),
    ('窦', "DOU"),
    ('章', "ZHANG"),
    ('童', "TONG"),
    ('符', "FU"),
    ('简', "JIAN"),
    ('管', "GUAN"),
    ('米', "MI"),
    ('纪', "JI"),
    ('缪', "MIAO"),
    ('罗', "LUO"),
    ('羊', "YANG"),
    ('翁', "WENG"),
    ('翟', "ZHAI"),
    ('耿', "GENG"),
    ('聂', "NIE"),
    ('胡', "HU"),
    ('胥', "XU"),
    ('舒', "SHU"),
    ('艾', "AI"),
    ('芮', "RUI"),
    ('苍', "CANG"),
    ('苏', "SU"),
    ('苗', "MIAO"),
    ('范', "FAN"),
    ('茹', "RU"),
    ('荀', "XUN"),
    ('荆', "JING"),
    ('荣', "RONG"),
    ('莫', "MO"),
    ('萧', "XIAO"),
    ('葛', "GE"),
    ('董', "DONG"),
    ('蒋', "JIANG"),
    ('蒙', "MENG"),
    ('蒲', "PU"),
    ('蓝', "LAN"),
    ('蔡', "CAI"),
    ('薄', "BO"),
    ('薛', "XUE"),
    ('虞', "YU"),
    ('袁', "YUAN"),
    ('裘', "QIU"),
    ('裴', "PEI"),
    ('覃', "QIN"),
    ('解', "XIE"),
    ('詹', "ZHAN"),
    ('计', "JI"),
    ('许', "XU"),
    ('诸', "ZHU"),
    ('谈', "TAN"),
    ('谢', "XIE"),
    ('谭', "TAN"),
    ('谷', "GU"),
    ('贝', "BEI"),
    ('贡', "GONG"),
    ('费', "FEI"),
    ('贺', "HE"),
    ('贾', "JIA"),
    ('赖', "LAI"),
    ('赵', "ZHAO"),
    ('路', "LU"),
    ('车', "CHE"),
    ('辛', "XIN"),
    ('边', "BIAN"),
    ('连', "LIAN"),
    ('邓', "DENG"),
    ('邢', "XING"),
    ('邬', "WU"),
    ('邱', "QIU"),
    ('邵', "SHAO"),
    ('邹', "ZOU"),
    ('郁', "YU"),
    ('郎', "LANG"),
    ('郑', "ZHENG"),
    ('郝', "HAO"),
    ('郭', "GUO"),
    ('都', "DU"),
    ('金', "JIN"),
    ('钟', "ZHONG"),
    ('钱', "QIAN"),
    ('闵', "MIN"),
    ('闻', "WEN"),
    ('阎', "YAN"),
    ('阮', "RUAN"),
    ('阴', "YIN"),
    ('陆', "LU"),
    ('陈', "CHEN"),
    ('陶', "TAO"),
    ('雷', "LEI"),
    ('霍', "HUO"),
    ('靳', "JIN"),
    ('韦', "WEI"),
    ('韩', "HAN"),
    ('项', "XIANG"),
    ('顾', "GU"),
    ('颜', "YAN"),
    ('饶', "RAO"),
    ('马', "MA"),
    ('骆', "LUO"),
    ('高', "GAO"),
    ('魏', "WEI"),
    ('鲁', "LU"),
    ('麻', "MA"),
    ('黄', "HUANG"),
    ('黎', "LI"),
    ('齐', "QI"),
    ('龙', "LONG"),
    ('龚', "GONG"),
];

/// Pinyin for a common Chinese surname character.
pub fn pinyin_surname(c: char) -> Option<&'static str> {
    PINYIN_SURNAMES
        .binary_search_by_key(&c, |&(cp, _)| cp)
        .ok()
        .map(|i| PINYIN_SURNAMES[i].1)
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2FA1F)
}

fn pick_latin_variant(
    c: char,
    variants: &[&'static str],
    style: TransliterationStyle,
) -> &'static str {
    match (c, style) {
        ('\u{00C4}', TransliterationStyle::Simple) => "A",
        ('\u{00C5}', TransliterationStyle::Simple) => "A",
        ('\u{00D1}', TransliterationStyle::Simple) => "N",
        ('\u{00D6}', TransliterationStyle::Simple) => "O",
        ('\u{00DC}', TransliterationStyle::Simple) => "U",
        ('\u{00D1}', TransliterationStyle::XxSuffix) => "NXX",
        ('\u{00DC}', TransliterationStyle::XxSuffix) => "UXX",
        _ => variants[0],
    }
}

const ASCII_UPPER: [&str; 26] = [
    "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S",
    "T", "U", "V", "W", "X", "Y", "Z",
];

/// ICAO 9303 §6.A transliteration of a single Latin-based character, or `None` when the
/// character is not in the table.
pub fn icao_latin_char(c: char, style: TransliterationStyle) -> Option<&'static str> {
    if c == 'ß' {
        return Some("SS");
    }
    if c.is_ascii_uppercase() {
        return Some(ASCII_UPPER[(c as u8 - b'A') as usize]);
    }
    if let Ok(idx) = ICAO_TABLE_A.binary_search_by_key(&c, |&(cp, _)| cp) {
        return Some(pick_latin_variant(c, ICAO_TABLE_A[idx].1, style));
    }
    let upper = c.to_uppercase().collect::<Vec<char>>();
    if upper.len() != 1 {
        return None;
    }
    let u = upper[0];
    if u.is_ascii_uppercase() {
        return Some(ASCII_UPPER[(u as u8 - b'A') as usize]);
    }
    match ICAO_TABLE_A.binary_search_by_key(&u, |&(cp, _)| cp) {
        Ok(idx) => Some(pick_latin_variant(u, ICAO_TABLE_A[idx].1, style)),
        Err(_) => None,
    }
}

/// ICAO 9303 §6.B transliteration of a single Cyrillic character for the given language
/// column. `is_first` applies the five Ukrainian word-initial forms; the soft sign maps to
/// the empty string (dropped, as on passports).
pub fn icao_cyrillic_char(c: char, lang: CyrillicLanguage, is_first: bool) -> Option<&'static str> {
    let upper = c.to_uppercase().collect::<Vec<char>>();
    if upper.len() != 1 {
        return None;
    }
    let u = upper[0];
    if u == '\u{042C}' {
        return Some("");
    }
    let idx = ICAO_TABLE_B.binary_search_by_key(&u, |&(cp, _)| cp).ok()?;
    let base = ICAO_TABLE_B[idx].1;
    use CyrillicLanguage::*;
    let selected = match u {
        '\u{0401}' if lang == Belarusian => "IO",
        '\u{040C}' if lang == Macedonian => "KJ",
        '\u{040F}' if lang == Macedonian => "DJ",
        '\u{0413}' if matches!(lang, Belarusian | Serbian | Ukrainian) => "H",
        '\u{0416}' if lang == Serbian => "Z",
        '\u{0418}' if lang == Ukrainian => "Y",
        '\u{0425}' if matches!(lang, Serbian | Macedonian) => "H",
        '\u{0426}' if matches!(lang, Serbian | Macedonian) => "C",
        '\u{0427}' if lang == Serbian => "C",
        '\u{0428}' if lang == Serbian => "S",
        '\u{0429}' if lang == Bulgarian => "SHT",
        '\u{0492}' if lang == Macedonian => "GJ",
        '\u{0404}' if lang == Ukrainian && is_first => "YE",
        '\u{0407}' if lang == Ukrainian && is_first => "YI",
        '\u{0419}' if lang == Ukrainian && is_first => "Y",
        '\u{042E}' if lang == Ukrainian && is_first => "YU",
        '\u{042F}' if lang == Ukrainian && is_first => "YA",
        _ => base,
    };
    Some(selected)
}

/// Transliterates a name or data field into MRZ-legal characters, returning warnings for
/// characters that cannot be mapped (which are replaced by `<`).
///
/// Uses the ICAO Doc 9303 Part 3 §6 tables (Latin-based and Cyrillic), with the configured
/// style and Cyrillic language. Set `pinyin` to use the built-in pinyin table for common
/// Chinese surnames; other CJK characters need explicit pinyin via `surnameLatin` /
/// `givenNamesLatin`.
pub fn sanitize_mrz_field_with(
    input: &str,
    options: &TransliterationOptions,
) -> (String, Vec<String>) {
    let mut out = String::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut first_letter_seen = false;
    let mut warned_pinyin = false;
    for c in input.chars() {
        match c {
            'A'..='Z' | '0'..='9' | '<' => {
                out.push(c);
                if c.is_ascii_uppercase() {
                    first_letter_seen = true;
                }
            }
            ' ' | '-' | '/' | '\'' | '.' | ',' => out.push('<'),
            'a'..='z' => {
                out.push(c.to_ascii_uppercase());
                first_letter_seen = true;
            }
            _ => {
                if let Some(t) = icao_latin_char(c, options.style) {
                    out.push_str(t);
                    first_letter_seen = true;
                } else if let Some(t) = icao_cyrillic_char(c, options.cyrillic, !first_letter_seen)
                {
                    out.push_str(t);
                    first_letter_seen = true;
                } else if is_cjk(c) {
                    if options.pinyin {
                        if let Some(py) = pinyin_surname(c) {
                            out.push_str(py);
                            if !warned_pinyin {
                                warnings.push(
                                    "Built-in pinyin (surname readings) was used; verify polyphonic characters or supply surnameLatin / givenNamesLatin.".to_string(),
                                );
                                warned_pinyin = true;
                            }
                        } else {
                            warnings.push(format!(
                                "Character '{c}' is not in the built-in pinyin table; supply the document spelling with surnameLatin / givenNamesLatin (was replaced by '<')"
                            ));
                            out.push('<');
                        }
                    } else {
                        warnings.push(format!(
                            "Character '{c}' needs a pinyin transliteration: supply the document spelling with surnameLatin / givenNamesLatin, or set nameTransliteration to \"pinyin\" for common surnames (was replaced by '<')"
                        ));
                        out.push('<');
                    }
                } else {
                    warnings.push(format!(
                        "Character '{c}' is not covered by the ICAO Doc 9303 transliteration tables and was replaced by '<'"
                    ));
                    out.push('<');
                }
            }
        }
    }
    (out, warnings)
}

/// Transliterates a name into MRZ-legal characters with default options, returning warnings
/// for unmapped characters.
pub fn sanitize_mrz_field(input: &str) -> (String, Vec<String>) {
    sanitize_mrz_field_with(input, &TransliterationOptions::default())
}

pub fn normalize_country(code: &str) -> String {
    let up = code.trim().to_uppercase();
    match up.as_str() {
        "DEU" => "D".into(),
        "GBR" => "GBR".into(),
        _ => up,
    }
}

fn pad(s: &str, len: usize) -> String {
    let mut v: Vec<char> = s.chars().collect();
    while v.len() < len {
        v.push('<');
    }
    v.truncate(len);
    v.into_iter().collect()
}

fn format_names(s: &str) -> String {
    s.replace(' ', "<").trim_matches('<').to_string()
}

fn field_str(fields: &Value, keys: &[&str]) -> String {
    for k in keys {
        if let Some(v) = fields.get(*k) {
            if let Some(s) = v.as_str() {
                return s.to_string();
            }
        }
    }
    String::new()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MrzFormat {
    Td1,
    Td2,
    Td3,
    Mrva,
    Mrvb,
}

impl MrzFormat {
    pub fn parse(s: &str) -> Option<Self> {
        match s
            .trim()
            .to_ascii_uppercase()
            .replace(['-', '_', ' '], "")
            .as_str()
        {
            "TD1" | "ID1" => Some(Self::Td1),
            "TD2" | "ID2" => Some(Self::Td2),
            "TD3" | "PASSPORT" | "ID3" => Some(Self::Td3),
            "MRVA" | "MRV-A" | "VISA" => Some(Self::Mrva),
            "MRVB" | "MRV-B" => Some(Self::Mrvb),
            _ => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Td1 => "TD1",
            Self::Td2 => "TD2",
            Self::Td3 => "TD3",
            Self::Mrva => "MRVA",
            Self::Mrvb => "MRVB",
        }
    }
    fn line_lengths(self) -> &'static [usize] {
        match self {
            Self::Td1 => &[30, 30, 30],
            Self::Td2 | Self::Mrvb => &[36, 36],
            Self::Td3 | Self::Mrva => &[44, 44],
        }
    }
}

#[allow(dead_code)]
fn strip_mrz(s: &str) -> String {
    let (v, _) = sanitize_mrz_field(s);
    v
}

/// Builds an MRZ document from a JSON fields object.
pub fn build(fields: &Value) -> Result<Value, String> {
    let fmt_name = field_str(fields, &["format", "documentFormat", "type"]);
    let format = if fmt_name.is_empty() {
        MrzFormat::Td3
    } else {
        MrzFormat::parse(&fmt_name).ok_or_else(|| format!("Unknown MRZ format: {fmt_name}"))?
    };
    let mut warnings: Vec<String> = Vec::new();

    let style_name = field_str(fields, &["transliterationStyle", "transliteration_style"]);
    let style = match TransliterationStyle::from_name(&style_name) {
        Some(style) => style,
        None => {
            warnings.push(format!(
                "Unknown transliterationStyle \"{style_name}\"; using \"expanded\"."
            ));
            TransliterationStyle::Expanded
        }
    };
    let cyrillic_name = field_str(fields, &["cyrillicLanguage", "cyrillic_language"]);
    let cyrillic = match CyrillicLanguage::from_name(&cyrillic_name) {
        Some(lang) => lang,
        None => {
            warnings.push(format!(
                "Unknown cyrillicLanguage \"{cyrillic_name}\"; using \"russian\"."
            ));
            CyrillicLanguage::Russian
        }
    };
    let name_mode =
        field_str(fields, &["nameTransliteration", "name_transliteration"]).to_ascii_lowercase();
    let pinyin =
        name_mode == "pinyin" || fields.get("pinyin").and_then(|v| v.as_bool()) == Some(true);
    let translit = TransliterationOptions {
        style,
        cyrillic,
        pinyin,
    };
    let mut sanitize = |raw: &str, label: &str| -> String {
        let (s, w) = sanitize_mrz_field_with(raw, &translit);
        for msg in w {
            warnings.push(format!("{label}: {msg}"));
        }
        s
    };
    let surname_latin = field_str(
        fields,
        &[
            "surnameLatin",
            "surname_latin",
            "surnamePinyin",
            "surname_pinyin",
        ],
    );
    let given_latin = field_str(
        fields,
        &[
            "givenNamesLatin",
            "given_names_latin",
            "givenNamesPinyin",
            "given_names_pinyin",
        ],
    );
    let surname_raw = if surname_latin.is_empty() {
        field_str(fields, &["surname", "lastName", "familyName"])
    } else {
        surname_latin
    };
    let given_raw = if given_latin.is_empty() {
        field_str(fields, &["givenNames", "given_names", "firstName"])
    } else {
        given_latin
    };
    let surname = format_names(&sanitize(&surname_raw, "surname"));
    let given = format_names(&sanitize(&given_raw, "givenNames"));
    let doc_num_raw = sanitize(
        &field_str(fields, &["documentNumber", "document_number", "number"]),
        "documentNumber",
    );
    let doc_num = pad(&doc_num_raw, 9);
    let issuing_raw = field_str(
        fields,
        &["issuingState", "issuing_state", "countryCode", "country"],
    );
    let issuing = pad(&normalize_country(&issuing_raw), 3);
    let nationality_raw = field_str(fields, &["nationality", "nationalityCode"]);
    let nationality = pad(
        &normalize_country(if nationality_raw.is_empty() {
            &issuing_raw
        } else {
            &nationality_raw
        }),
        3,
    );
    let birth = pad(
        &field_str(fields, &["birthDate", "birth_date", "dateOfBirth"]),
        6,
    );
    let expiry = pad(
        &field_str(fields, &["expiryDate", "expiry_date", "dateOfExpiry"]),
        6,
    );
    let sex = {
        let s = field_str(fields, &["sex", "gender"]).to_uppercase();
        if s.is_empty() {
            "<".to_string()
        } else {
            pad(&s, 1)
        }
    };
    let doc_type_default = match format {
        MrzFormat::Td1 | MrzFormat::Td2 => "I",
        MrzFormat::Mrva | MrzFormat::Mrvb => "V",
        MrzFormat::Td3 => "P",
    };
    let doc_type = {
        let s = field_str(fields, &["documentType", "document_type", "docType"]);
        if s.is_empty() {
            doc_type_default.to_string()
        } else {
            sanitize(&s, "documentType")
        }
    };
    let doc_type = pad(&doc_type, 2);
    let names = format!("{surname}<<{given}");
    let inject = field_str(fields, &["injectError", "inject_error"]);

    let mut check_digits = Map::new();

    let lines: Vec<String> = match format {
        MrzFormat::Td3 | MrzFormat::Mrva => {
            let line1 = format!("{doc_type}{issuing}{}", pad(&names, 39));
            let doc_chk = check_digit(&doc_num);
            let birth_chk = check_digit(&birth);
            let expiry_chk = check_digit(&expiry);
            let opt_len = if format == MrzFormat::Td3 { 14 } else { 16 };
            let optional = pad(
                &sanitize(
                    &field_str(fields, &["optionalData", "optional_data"]),
                    "optionalData",
                ),
                opt_len,
            );
            let mut line2 = format!(
                "{doc_num}{doc_chk}{nationality}{birth}{birth_chk}{sex}{expiry}{expiry_chk}{optional}"
            );
            check_digits.insert("documentNumber".into(), json!(doc_chk.to_string()));
            check_digits.insert("birthDate".into(), json!(birth_chk.to_string()));
            check_digits.insert("expiryDate".into(), json!(expiry_chk.to_string()));
            if format == MrzFormat::Td3 {
                let opt_chk = check_digit(&optional);
                let composite_data = format!(
                    "{doc_num}{doc_chk}{birth}{birth_chk}{expiry}{expiry_chk}{optional}{opt_chk}"
                );
                let composite = check_digit(&composite_data);
                check_digits.insert("optionalData".into(), json!(opt_chk.to_string()));
                check_digits.insert("composite".into(), json!(composite.to_string()));
                let mut composite = composite;
                let doc_chk2 = check_digit(&doc_num);
                let birth_chk2 = birth_chk;
                let expiry_chk2 = expiry_chk;
                match inject.as_str() {
                    "documentNumberCheck" => {
                        let bad = wrong_digit(doc_chk2);
                        check_digits.insert("documentNumber".into(), json!(bad.to_string()));
                        return finalize(format, vec![line1, format!("{doc_num}{bad}{nationality}{birth}{birth_chk2}{sex}{expiry}{expiry_chk2}{optional}{opt_chk}{composite}")], &check_digits, warnings, fields);
                    }
                    "birthDateCheck" => {
                        let bad = wrong_digit(birth_chk2);
                        check_digits.insert("birthDate".into(), json!(bad.to_string()));
                        return finalize(format, vec![line1, format!("{doc_num}{doc_chk2}{nationality}{birth}{bad}{sex}{expiry}{expiry_chk2}{optional}{opt_chk}{composite}")], &check_digits, warnings, fields);
                    }
                    "expiryDateCheck" => {
                        let bad = wrong_digit(expiry_chk2);
                        check_digits.insert("expiryDate".into(), json!(bad.to_string()));
                        return finalize(format, vec![line1, format!("{doc_num}{doc_chk2}{nationality}{birth}{birth_chk2}{sex}{expiry}{bad}{optional}{opt_chk}{composite}")], &check_digits, warnings, fields);
                    }
                    "composite" => {
                        composite = wrong_digit(composite);
                        check_digits.insert("composite".into(), json!(composite.to_string()));
                    }
                    "documentNumberChar" => {
                        let mut chars: Vec<char> = doc_num.chars().collect();
                        chars[0] = if chars[0] == 'A' { 'B' } else { 'A' };
                        let bad_doc: String = chars.into_iter().collect();
                        return finalize(format, vec![line1, format!("{bad_doc}{doc_chk2}{nationality}{birth}{birth_chk2}{sex}{expiry}{expiry_chk2}{optional}{opt_chk}{composite}")], &check_digits, warnings, fields);
                    }
                    _ => {}
                }
                line2 = format!(
                    "{doc_num}{doc_chk2}{nationality}{birth}{birth_chk2}{sex}{expiry}{expiry_chk2}{optional}{opt_chk}{composite}"
                );
            } else if !inject.is_empty() {
                // MRVA has no composite digit; inject single field check digit errors.
                if inject == "documentNumberCheck" {
                    let bad = wrong_digit(doc_chk);
                    check_digits.insert("documentNumber".into(), json!(bad.to_string()));
                    line2.replace_range(9..10, &bad.to_string());
                }
            }
            vec![line1, line2]
        }
        MrzFormat::Td2 | MrzFormat::Mrvb => {
            let line1 = format!("{doc_type}{issuing}{}", pad(&names, 31));
            let doc_chk = check_digit(&doc_num);
            let birth_chk = check_digit(&birth);
            let expiry_chk = check_digit(&expiry);
            let opt_len = if format == MrzFormat::Td2 { 7 } else { 8 };
            let optional = pad(
                &sanitize(
                    &field_str(fields, &["optionalData", "optional_data"]),
                    "optionalData",
                ),
                opt_len,
            );
            check_digits.insert("documentNumber".into(), json!(doc_chk.to_string()));
            check_digits.insert("birthDate".into(), json!(birth_chk.to_string()));
            check_digits.insert("expiryDate".into(), json!(expiry_chk.to_string()));
            let line2 = if format == MrzFormat::Td2 {
                let composite_data =
                    format!("{doc_num}{doc_chk}{birth}{birth_chk}{expiry}{expiry_chk}{optional}");
                let composite = check_digit(&composite_data);
                check_digits.insert("composite".into(), json!(composite.to_string()));
                format!("{doc_num}{doc_chk}{nationality}{birth}{birth_chk}{sex}{expiry}{expiry_chk}{optional}{composite}")
            } else {
                format!("{doc_num}{doc_chk}{nationality}{birth}{birth_chk}{sex}{expiry}{expiry_chk}{optional}")
            };
            vec![line1, line2]
        }
        MrzFormat::Td1 => {
            let doc_chk = check_digit(&doc_num);
            let optional1 = pad(
                &sanitize(
                    &field_str(fields, &["optionalData1", "optional_data1"]),
                    "optionalData1",
                ),
                15,
            );
            let optional2 = pad(
                &sanitize(
                    &field_str(fields, &["optionalData2", "optional_data2"]),
                    "optionalData2",
                ),
                11,
            );
            let line1 = format!("{doc_type}{issuing}{doc_num}{doc_chk}{optional1}");
            let birth_chk = check_digit(&birth);
            let expiry_chk = check_digit(&expiry);
            let composite_data = format!(
                "{doc_num}{doc_chk}{optional1}{birth}{birth_chk}{expiry}{expiry_chk}{optional2}"
            );
            let composite = check_digit(&composite_data);
            check_digits.insert("documentNumber".into(), json!(doc_chk.to_string()));
            check_digits.insert("birthDate".into(), json!(birth_chk.to_string()));
            check_digits.insert("expiryDate".into(), json!(expiry_chk.to_string()));
            check_digits.insert("composite".into(), json!(composite.to_string()));
            let line2 = format!(
                "{birth}{birth_chk}{sex}{expiry}{expiry_chk}{nationality}{optional2}{composite}"
            );
            let line3 = pad(&names, 30);
            vec![line1, line2, line3]
        }
    };
    finalize(format, lines, &check_digits, warnings, fields)
}

fn wrong_digit(orig: char) -> char {
    let d = orig.to_digit(10).unwrap_or(0);
    char::from_digit((d + 1) % 10, 10).unwrap_or('0')
}

fn finalize(
    format: MrzFormat,
    lines: Vec<String>,
    check_digits: &Map<String, Value>,
    warnings: Vec<String>,
    fields: &Value,
) -> Result<Value, String> {
    for (line, &expected) in lines.iter().zip(format.line_lengths().iter()) {
        if line.chars().count() != expected {
            return Err(format!(
                "Internal MRZ line length mismatch: got {}, expected {expected}",
                line.chars().count()
            ));
        }
    }
    let text = lines.join("\n");
    let parsed = parse_text(&text);
    let mut normalized = fields.clone();
    if let Some(obj) = normalized.as_object_mut() {
        obj.insert("format".into(), json!(format.label()));
        obj.insert("mrzText".into(), json!(text));
    }
    Ok(json!({
        "ok": true,
        "format": format.label(),
        "lines": lines,
        "text": text,
        "checkDigits": check_digits,
        "warnings": warnings,
        "fields": normalized,
        "parsed": parsed
    }))
}

/// Parses raw MRZ text (newlines or single string) into structured fields and check verdicts.
pub fn parse_text(raw: &str) -> Value {
    let cleaned = raw.replace("\r", "");
    let lines: Vec<&str> = cleaned
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        return json!({"format": null, "fields": {}, "checks": {}, "errors": ["No MRZ lines found."]});
    }
    let format = match (lines.len(), lines[0].chars().count()) {
        (3, 30) => Some(MrzFormat::Td1),
        (2, 36) => {
            if lines[0].starts_with('V') {
                Some(MrzFormat::Mrvb)
            } else {
                Some(MrzFormat::Td2)
            }
        }
        (2, 44) => {
            let first = lines[0].chars().next().unwrap_or(' ');
            if first == 'V' {
                Some(MrzFormat::Mrva)
            } else {
                Some(MrzFormat::Td3)
            }
        }
        _ => None,
    };
    let Some(fmt) = format else {
        return json!({
            "format": null,
            "fields": {},
            "checks": {},
            "errors": [format!("Unrecognized MRZ layout: {} line(s) of lengths {:?}", lines.len(), lines.iter().map(|l| l.chars().count()).collect::<Vec<_>>())]
        });
    };
    let chars = |line: &str| -> Vec<char> { line.chars().collect() };
    let sub = |line: &str, start: usize, end: usize| -> String {
        let c = chars(line);
        c.into_iter().skip(start).take(end - start).collect()
    };
    let mut fields = Map::new();
    let mut checks = Map::new();
    let mut errors: Vec<String> = Vec::new();
    let mut set_check = |checks: &mut Map<String, Value>, name: &str, ok: bool| {
        checks.insert(name.into(), json!(ok));
        if !ok {
            errors.push(format!("{name} check digit mismatch"));
        }
    };
    match fmt {
        MrzFormat::Td1 => {
            let l1 = lines[0];
            let l2 = lines[1];
            let l3 = lines[2];
            fields.insert(
                "documentType".into(),
                json!(sub(l1, 0, 2).trim_end_matches('<').to_string()),
            );
            fields.insert("issuingState".into(), json!(sub(l1, 2, 5)));
            let doc_num = sub(l1, 5, 14);
            fields.insert(
                "documentNumber".into(),
                json!(doc_num.trim_end_matches('<').to_string()),
            );
            fields.insert(
                "optionalData1".into(),
                json!(sub(l1, 15, 30).trim_end_matches('<').to_string()),
            );
            let birth = sub(l2, 0, 6);
            let birth_chk = sub(l2, 6, 7);
            let expiry = sub(l2, 8, 14);
            let expiry_chk = sub(l2, 14, 15);
            fields.insert("birthDate".into(), json!(birth));
            fields.insert("sex".into(), json!(sub(l2, 7, 8)));
            fields.insert("expiryDate".into(), json!(expiry));
            fields.insert("nationality".into(), json!(sub(l2, 15, 18)));
            fields.insert(
                "optionalData2".into(),
                json!(sub(l2, 18, 29).trim_end_matches('<').to_string()),
            );
            set_check(
                &mut checks,
                "documentNumber",
                check_digit(&doc_num).to_string() == sub(l1, 14, 15),
            );
            set_check(
                &mut checks,
                "birthDate",
                check_digit(&birth).to_string() == birth_chk,
            );
            set_check(
                &mut checks,
                "expiryDate",
                check_digit(&expiry).to_string() == expiry_chk,
            );
            let composite_data = format!(
                "{doc_num}{}{}{birth}{birth_chk}{expiry}{expiry_chk}{}",
                sub(l1, 14, 15),
                sub(l1, 15, 30),
                sub(l2, 18, 29)
            );
            set_check(
                &mut checks,
                "composite",
                check_digit(&composite_data).to_string() == sub(l2, 29, 30),
            );
            let (surname, given) = split_names(&sub(l3, 0, 30));
            fields.insert("surname".into(), json!(surname));
            fields.insert("givenNames".into(), json!(given));
        }
        MrzFormat::Td2 | MrzFormat::Mrvb | MrzFormat::Td3 | MrzFormat::Mrva => {
            let l1 = lines[0];
            let l2 = lines[1];
            fields.insert(
                "documentType".into(),
                json!(sub(l1, 0, 2).trim_end_matches('<').to_string()),
            );
            fields.insert("issuingState".into(), json!(sub(l1, 2, 5)));
            let names_len = if l1.chars().count() == 36 { 31 } else { 39 };
            let (surname, given) = split_names(&sub(l1, 5, 5 + names_len));
            fields.insert("surname".into(), json!(surname));
            fields.insert("givenNames".into(), json!(given));
            let doc_num = sub(l2, 0, 9);
            let doc_chk = sub(l2, 9, 10);
            fields.insert(
                "documentNumber".into(),
                json!(doc_num.trim_end_matches('<').to_string()),
            );
            fields.insert("nationality".into(), json!(sub(l2, 10, 13)));
            let birth = sub(l2, 13, 19);
            let birth_chk = sub(l2, 19, 20);
            fields.insert("birthDate".into(), json!(birth));
            fields.insert("sex".into(), json!(sub(l2, 20, 21)));
            let expiry = sub(l2, 21, 27);
            let expiry_chk = sub(l2, 27, 28);
            fields.insert("expiryDate".into(), json!(expiry));
            set_check(
                &mut checks,
                "documentNumber",
                check_digit(&doc_num).to_string() == doc_chk,
            );
            set_check(
                &mut checks,
                "birthDate",
                check_digit(&birth).to_string() == birth_chk,
            );
            set_check(
                &mut checks,
                "expiryDate",
                check_digit(&expiry).to_string() == expiry_chk,
            );
            match fmt {
                MrzFormat::Td3 => {
                    let optional = sub(l2, 28, 42);
                    let opt_chk = sub(l2, 42, 43);
                    fields.insert(
                        "optionalData".into(),
                        json!(optional.trim_end_matches('<').to_string()),
                    );
                    set_check(
                        &mut checks,
                        "optionalData",
                        check_digit(&optional).to_string() == opt_chk,
                    );
                    let composite_data = format!("{doc_num}{doc_chk}{birth}{birth_chk}{expiry}{expiry_chk}{optional}{opt_chk}");
                    set_check(
                        &mut checks,
                        "composite",
                        check_digit(&composite_data).to_string() == sub(l2, 43, 44),
                    );
                }
                MrzFormat::Mrva => {
                    fields.insert(
                        "optionalData".into(),
                        json!(sub(l2, 28, 44).trim_end_matches('<').to_string()),
                    );
                }
                MrzFormat::Td2 => {
                    let optional = sub(l2, 28, 35);
                    fields.insert(
                        "optionalData".into(),
                        json!(optional.trim_end_matches('<').to_string()),
                    );
                    let composite_data = format!(
                        "{doc_num}{doc_chk}{birth}{birth_chk}{expiry}{expiry_chk}{optional}"
                    );
                    set_check(
                        &mut checks,
                        "composite",
                        check_digit(&composite_data).to_string() == sub(l2, 35, 36),
                    );
                }
                MrzFormat::Mrvb => {
                    fields.insert(
                        "optionalData".into(),
                        json!(sub(l2, 28, 36).trim_end_matches('<').to_string()),
                    );
                }
                _ => {}
            }
        }
    }
    let all_checks_valid = checks.values().all(|v| v.as_bool().unwrap_or(false));
    json!({
        "format": fmt.label(),
        "fields": Value::Object(fields),
        "checks": Value::Object(checks),
        "allChecksValid": all_checks_valid,
        "errors": errors
    })
}

fn split_names(field: &str) -> (String, String) {
    let trimmed = field.trim_end_matches('<');
    let mut parts = trimmed.splitn(2, "<<");
    let surname = parts
        .next()
        .unwrap_or("")
        .replace('<', " ")
        .trim()
        .to_string();
    let given = parts
        .next()
        .unwrap_or("")
        .replace('<', " ")
        .trim()
        .to_string();
    (surname, given)
}

/// Summarizes expected scanner fields for ground-truth tables.
pub fn expected_fields(fields: &Value) -> Value {
    let format = field_str(fields, &["format"]);
    let fmt = if format.is_empty() {
        MrzFormat::Td3
    } else {
        MrzFormat::parse(&format).unwrap_or(MrzFormat::Td3)
    };
    let text = if let Ok(built) = build(fields) {
        built
            .get("text")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    } else {
        String::new()
    };
    json!({
        "format": fmt.label(),
        "text": text,
        "fields": {
            "documentNumber": field_str(fields, &["documentNumber", "document_number"]),
            "surname": field_str(fields, &["surname"]).to_uppercase(),
            "givenNames": field_str(fields, &["givenNames", "given_names"]).to_uppercase(),
            "nationality": normalize_country(&field_str(fields, &["nationality"])),
            "birthDate": field_str(fields, &["birthDate", "birth_date"]),
            "sex": field_str(fields, &["sex"]),
            "expiryDate": field_str(fields, &["expiryDate", "expiry_date"])
        }
    })
}
