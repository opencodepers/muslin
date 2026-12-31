//! Deterministic, offline design assistant.
//!
//! Turns a plain-text garment prompt or a structured [`GarmentSpec`] into validated parametric
//! pattern pieces. This is a rule-based grammar and parametric block generator. It does not use
//! a neural model, network access, or API keys.

use crate::error::{MuslinError, Result};
use crate::fabric::FabricKind;
use crate::math::Vec2;
use crate::patch::{repair_and_validate, ValidationReport};
use crate::pattern::{
    BezierPath, InternalLine, InternalLineKind, PathSegment, Pattern, PatternPiece, Pleat,
    SeamLine, SegmentGeometry, SCHEMA_VERSION, UNITS_MM,
};
use crate::sewing::{apply_sewing_plan, propose_sewing, SewingPlan};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Garment families the generator can build.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GarmentType {
    /// T-shirt.
    Tshirt,
    /// Button-up shirt or blouse.
    Shirt,
    /// Dress (A-line or fitted).
    Dress,
    /// Skirt (straight, A-line, or pleated).
    Skirt,
    /// Trousers.
    Trousers,
    /// Hoodie.
    Hoodie,
    /// Jacket.
    Jacket,
    /// Coat.
    Coat,
}

impl GarmentType {
    /// All supported garment types.
    pub const ALL: [GarmentType; 8] = [
        Self::Tshirt,
        Self::Shirt,
        Self::Dress,
        Self::Skirt,
        Self::Trousers,
        Self::Hoodie,
        Self::Jacket,
        Self::Coat,
    ];

    /// Stable lowercase id.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tshirt => "tshirt",
            Self::Shirt => "shirt",
            Self::Dress => "dress",
            Self::Skirt => "skirt",
            Self::Trousers => "trousers",
            Self::Hoodie => "hoodie",
            Self::Jacket => "jacket",
            Self::Coat => "coat",
        }
    }
}

impl fmt::Display for GarmentType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Tshirt => "T-shirt",
            Self::Shirt => "shirt",
            Self::Dress => "dress",
            Self::Skirt => "skirt",
            Self::Trousers => "trousers",
            Self::Hoodie => "hoodie",
            Self::Jacket => "jacket",
            Self::Coat => "coat",
        })
    }
}

impl FromStr for GarmentType {
    type Err = MuslinError;
    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "tshirt" | "t_shirt" | "t-shirt" | "tee" => Ok(Self::Tshirt),
            "shirt" | "blouse" => Ok(Self::Shirt),
            "dress" => Ok(Self::Dress),
            "skirt" => Ok(Self::Skirt),
            "trousers" | "pants" | "jeans" => Ok(Self::Trousers),
            "hoodie" => Ok(Self::Hoodie),
            "jacket" => Ok(Self::Jacket),
            "coat" => Ok(Self::Coat),
            other => Err(MuslinError::InvalidPattern(format!(
                "unknown garment type '{other}'"
            ))),
        }
    }
}

/// Length of the garment. The mapped millimetres depend on the garment family.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GarmentLength {
    /// Cropped above the waist.
    Cropped,
    /// At the waist.
    Waist,
    /// At the hip.
    Hip,
    /// Short (mini skirt or short dress).
    Short,
    /// At the knee.
    Knee,
    /// Mid calf.
    Midi,
    /// Long.
    Long,
    /// Ankle length.
    Ankle,
    /// Maxi or floor length.
    Maxi,
}

impl GarmentLength {
    /// Stable lowercase id.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cropped => "cropped",
            Self::Waist => "waist",
            Self::Hip => "hip",
            Self::Short => "short",
            Self::Knee => "knee",
            Self::Midi => "midi",
            Self::Long => "long",
            Self::Ankle => "ankle",
            Self::Maxi => "maxi",
        }
    }
}

/// Fit and silhouette of the garment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// Close to the body.
    Fitted,
    /// Regular fit.
    Regular,
    /// Straight cut.
    Straight,
    /// Relaxed fit.
    Relaxed,
    /// Oversized.
    Oversized,
    /// A-line flare.
    Aline,
    /// Pleated fullness.
    Pleated,
}

impl Fit {
    /// Stable lowercase id.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fitted => "fitted",
            Self::Regular => "regular",
            Self::Straight => "straight",
            Self::Relaxed => "relaxed",
            Self::Oversized => "oversized",
            Self::Aline => "a_line",
            Self::Pleated => "pleated",
        }
    }

    /// Default ease in millimetres for this fit.
    pub fn default_ease_mm(self) -> f64 {
        match self {
            Self::Fitted => 28.0,
            Self::Straight => 52.0,
            Self::Regular => 76.0,
            Self::Relaxed => 116.0,
            Self::Oversized => 184.0,
            Self::Aline => 112.0,
            Self::Pleated => 148.0,
        }
    }
}

/// Sleeve length.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SleeveLength {
    /// No sleeves.
    Sleeveless,
    /// Short sleeve.
    Short,
    /// Elbow length.
    Elbow,
    /// Three-quarter sleeve.
    ThreeQuarter,
    /// Long sleeve.
    Long,
}

impl SleeveLength {
    /// Stable lowercase id.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sleeveless => "sleeveless",
            Self::Short => "short",
            Self::Elbow => "elbow",
            Self::ThreeQuarter => "three_quarter",
            Self::Long => "long",
        }
    }
}

/// Neckline shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Neckline {
    /// Not applicable (skirts and trousers).
    NotApplicable,
    /// Crew or round neck.
    Crew,
    /// V neck.
    VNeck,
    /// Scoop neck.
    Scoop,
    /// Boat or bateau neck.
    Boat,
    /// Square neck.
    Square,
    /// High or mock neck.
    Mock,
}

impl Neckline {
    /// Stable lowercase id.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotApplicable => "not_applicable",
            Self::Crew => "crew",
            Self::VNeck => "v_neck",
            Self::Scoop => "scoop",
            Self::Boat => "boat",
            Self::Square => "square",
            Self::Mock => "mock",
        }
    }
}

/// Collar style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Collar {
    /// No collar.
    None,
    /// Pointed shirt collar.
    Shirt,
    /// Mandarin or stand collar.
    Stand,
    /// Notch or peak lapel.
    Lapel,
    /// Hood.
    Hood,
}

impl Collar {
    /// Stable lowercase id.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Shirt => "shirt",
            Self::Stand => "stand",
            Self::Lapel => "lapel",
            Self::Hood => "hood",
        }
    }
}

/// A structured garment specification. External agents can pass this through MCP or the CLI.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GarmentSpec {
    /// Garment family.
    pub garment: GarmentType,
    /// Garment length.
    pub length: GarmentLength,
    /// Fit and silhouette.
    pub fit: Fit,
    /// Sleeve length.
    pub sleeves: SleeveLength,
    /// Neckline shape.
    pub neckline: Neckline,
    /// Collar style.
    pub collar: Collar,
    /// Number of pleats (0 for no pleats).
    pub pleats: u32,
    /// Fabric preset.
    pub fabric: FabricKind,
    /// Named colour recorded in the design report and pattern name.
    pub colour: String,
    /// Extra ease around the body, in millimetres.
    pub ease_mm: f64,
    /// Length multiplier used by the fit/try-on critique loop (1.0 = nominal length).
    pub length_scale: f64,
}

impl Default for GarmentSpec {
    fn default() -> Self {
        Self {
            garment: GarmentType::Tshirt,
            length: GarmentLength::Hip,
            fit: Fit::Regular,
            sleeves: SleeveLength::Short,
            neckline: Neckline::Crew,
            collar: Collar::None,
            pleats: 0,
            fabric: FabricKind::KnitJersey,
            colour: "off-white".to_owned(),
            ease_mm: Fit::Regular.default_ease_mm(),
            length_scale: 1.0,
        }
    }
}

impl GarmentSpec {
    /// Clamp fields into a valid range and record every repair.
    pub fn sanitize(&mut self) -> Vec<String> {
        let mut repairs = Vec::new();
        if !self.ease_mm.is_finite() {
            self.ease_mm = self.fit.default_ease_mm();
            repairs.push(format!(
                "ease_mm was not finite; reset to {} mm",
                self.ease_mm
            ));
        }
        if self.ease_mm < 0.0 {
            self.ease_mm = 0.0;
            repairs.push("ease_mm clamped to 0 mm".to_owned());
        }
        if self.ease_mm > 420.0 {
            self.ease_mm = 420.0;
            repairs.push("ease_mm clamped to 420 mm".to_owned());
        }
        if !self.length_scale.is_finite() || self.length_scale <= 0.0 {
            self.length_scale = 1.0;
            repairs.push("length_scale reset to 1.0".to_owned());
        }
        if self.length_scale < 0.75 {
            self.length_scale = 0.75;
            repairs.push("length_scale clamped to 0.75".to_owned());
        }
        if self.length_scale > 1.35 {
            self.length_scale = 1.35;
            repairs.push("length_scale clamped to 1.35".to_owned());
        }
        if self.pleats > 24 {
            self.pleats = 24;
            repairs.push("pleats clamped to 24".to_owned());
        }
        if self.pleats > 0 && self.pleats < 3 {
            self.pleats = 3;
            repairs.push("pleats raised to the minimum of 3".to_owned());
        }
        if !matches!(self.garment, GarmentType::Skirt | GarmentType::Dress) && self.pleats > 0 {
            self.pleats = 0;
            repairs.push("pleats cleared: only skirts and dresses support pleats".to_owned());
        }
        if self.colour.trim().is_empty() {
            self.colour = default_colour(self.fabric).to_owned();
            repairs.push("empty colour replaced with the fabric default".to_owned());
        }
        if matches!(self.garment, GarmentType::Skirt | GarmentType::Trousers) {
            if self.neckline != Neckline::NotApplicable {
                self.neckline = Neckline::NotApplicable;
                repairs.push("neckline set to not_applicable for skirts and trousers".to_owned());
            }
            if self.collar != Collar::None {
                self.collar = Collar::None;
                repairs.push("collar cleared for skirts and trousers".to_owned());
            }
            if self.sleeves != SleeveLength::Sleeveless {
                self.sleeves = SleeveLength::Sleeveless;
                repairs.push("sleeves cleared for skirts and trousers".to_owned());
            }
        }
        repairs
    }

    /// Human-readable one-line description, used for the pattern name and the understanding card.
    pub fn describe(&self) -> String {
        let fit = match self.fit {
            Fit::Aline => "A-line".to_owned(),
            other => other.as_str().replace('_', " "),
        };
        let garment = match self.garment {
            GarmentType::Tshirt => "T-shirt".to_owned(),
            other => other.as_str().to_owned(),
        };
        let mut parts = vec![fit, self.length.as_str().replace('_', " "), garment];
        if self.pleats > 0 {
            if parts[0].eq_ignore_ascii_case("pleated") {
                parts.remove(0);
            }
            parts.insert(0, format!("{}-pleat", self.pleats));
        }
        format!(
            "{} in {} {}",
            parts.join(" "),
            self.colour.trim(),
            self.fabric.label().to_lowercase()
        )
    }

    /// Nominal garment length in millimetres after the length multiplier.
    pub fn length_mm(&self) -> f64 {
        nominal_length_mm(self.garment, self.length) * self.length_scale
    }
}

fn default_colour(fabric: FabricKind) -> &'static str {
    match fabric {
        FabricKind::CottonPoplin => "off-white",
        FabricKind::Denim => "indigo",
        FabricKind::Silk => "ivory",
        FabricKind::KnitJersey => "heather grey",
        FabricKind::Wool => "charcoal",
        FabricKind::Leather => "black",
        FabricKind::Organza => "ivory",
        FabricKind::Neoprene => "black",
        FabricKind::Linen => "natural",
        FabricKind::Chiffon => "ivory",
        FabricKind::Satin => "champagne",
        FabricKind::Crepe => "charcoal",
        FabricKind::Flannel => "red",
        FabricKind::Corduroy => "brown",
        FabricKind::Canvas => "khaki",
        FabricKind::Tweed => "oatmeal",
        FabricKind::Velvet => "plum",
        FabricKind::Nylon => "black",
        FabricKind::Fleece => "heather grey",
        FabricKind::Tulle => "ivory",
    }
}

fn nominal_length_mm(garment: GarmentType, length: GarmentLength) -> f64 {
    match (garment, length) {
        (
            GarmentType::Tshirt | GarmentType::Shirt | GarmentType::Hoodie,
            GarmentLength::Cropped,
        ) => 500.0,
        (GarmentType::Tshirt | GarmentType::Shirt | GarmentType::Hoodie, GarmentLength::Waist) => {
            560.0
        }
        (GarmentType::Tshirt | GarmentType::Shirt | GarmentType::Hoodie, GarmentLength::Hip) => {
            660.0
        }
        (GarmentType::Tshirt | GarmentType::Shirt | GarmentType::Hoodie, GarmentLength::Short) => {
            600.0
        }
        (GarmentType::Tshirt | GarmentType::Shirt | GarmentType::Hoodie, GarmentLength::Knee) => {
            760.0
        }
        (GarmentType::Tshirt | GarmentType::Shirt | GarmentType::Hoodie, GarmentLength::Midi) => {
            860.0
        }
        (GarmentType::Tshirt | GarmentType::Shirt | GarmentType::Hoodie, _) => 920.0,
        (GarmentType::Jacket, GarmentLength::Cropped) => 500.0,
        (GarmentType::Jacket, GarmentLength::Waist) => 560.0,
        (GarmentType::Jacket, GarmentLength::Hip) => 680.0,
        (GarmentType::Jacket, GarmentLength::Knee) => 880.0,
        (GarmentType::Jacket, _) => 780.0,
        (GarmentType::Coat, GarmentLength::Cropped) => 560.0,
        (GarmentType::Coat, GarmentLength::Waist) => 680.0,
        (GarmentType::Coat, GarmentLength::Hip) => 800.0,
        (GarmentType::Coat, GarmentLength::Knee) => 1000.0,
        (GarmentType::Coat, GarmentLength::Midi) => 1120.0,
        (GarmentType::Coat, GarmentLength::Long) => 1160.0,
        (GarmentType::Coat, GarmentLength::Ankle) => 1220.0,
        (GarmentType::Coat, GarmentLength::Maxi) => 1260.0,
        (GarmentType::Coat, _) => 1000.0,
        (GarmentType::Dress, GarmentLength::Cropped) => 820.0,
        (GarmentType::Dress, GarmentLength::Waist) => 760.0,
        (GarmentType::Dress, GarmentLength::Hip) => 860.0,
        (GarmentType::Dress, GarmentLength::Short) => 840.0,
        (GarmentType::Dress, GarmentLength::Knee) => 980.0,
        (GarmentType::Dress, GarmentLength::Midi) => 1130.0,
        (GarmentType::Dress, GarmentLength::Long) => 1320.0,
        (GarmentType::Dress, GarmentLength::Ankle) => 1360.0,
        (GarmentType::Dress, GarmentLength::Maxi) => 1440.0,
        (GarmentType::Skirt, GarmentLength::Cropped) => 360.0,
        (GarmentType::Skirt, GarmentLength::Waist) => 430.0,
        (GarmentType::Skirt, GarmentLength::Hip) => 500.0,
        (GarmentType::Skirt, GarmentLength::Short) => 430.0,
        (GarmentType::Skirt, GarmentLength::Knee) => 610.0,
        (GarmentType::Skirt, GarmentLength::Midi) => 780.0,
        (GarmentType::Skirt, GarmentLength::Long) => 900.0,
        (GarmentType::Skirt, GarmentLength::Ankle) => 880.0,
        (GarmentType::Skirt, GarmentLength::Maxi) => 960.0,
        (GarmentType::Trousers, GarmentLength::Cropped) => 600.0,
        (GarmentType::Trousers, GarmentLength::Short) => 650.0,
        (GarmentType::Trousers, _) => 1000.0,
    }
}

/// What the parser understood, field by field, plus any assumptions it made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnderstandingField {
    /// Field name.
    pub field: String,
    /// Understood value.
    pub value: String,
    /// Whether the value came directly from the prompt (`prompt`), was inferred (`inferred`),
    /// or came from a structured spec (`spec`).
    pub source: String,
}

/// Human-readable explanation of the prompt parse.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesignUnderstanding {
    /// Input text (empty for structured specs and sketches).
    pub prompt: String,
    /// Field-by-field values.
    pub fields: Vec<UnderstandingField>,
    /// Defaults chosen because the prompt did not say.
    pub assumptions: Vec<String>,
    /// Words the grammar did not recognise.
    pub unrecognized: Vec<String>,
    /// One-line summary.
    pub summary: String,
}

impl DesignUnderstanding {
    /// Format the understanding as indented text lines.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!("Understood: {}", self.summary)];
        for field in &self.fields {
            lines.push(format!(
                "  {:<10} {} ({})",
                field.field, field.value, field.source
            ));
        }
        for note in &self.assumptions {
            lines.push(format!("  assumed: {note}"));
        }
        if !self.unrecognized.is_empty() {
            lines.push(format!("  ignored words: {}", self.unrecognized.join(", ")));
        }
        lines
    }
}

fn normalize_prompt(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    for ch in text.to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else {
            out.push(' ');
        }
    }
    let mut normalized = out.split_whitespace().collect::<Vec<_>>().join(" ");
    // Normalise common compound spellings before grammar matching.
    let replacements = [
        ("t shirt", "tshirt"),
        ("tee shirt", "tshirt"),
        ("a line", "aline"),
        ("v neck", "vneck"),
        ("button up", "buttonup"),
        ("button down", "buttondown"),
        ("three quarter", "threequarter"),
        ("3 4", "threequarter"),
        ("3 quarter", "threequarter"),
        ("mid calf", "midi"),
        ("mid length", "midi"),
        ("full length", "maxi"),
        ("off white", "offwhite"),
        ("sweat shirt", "hoodie"),
        ("sweatshirt", "hoodie"),
        ("hooded sweatshirt", "hoodie"),
        ("over coat", "coat"),
        ("trench coat", "coat"),
    ];
    for (from, to) in replacements {
        if normalized.contains(from) {
            normalized = replace_phrase(&normalized, from, to);
        }
    }
    normalized
}

fn replace_phrase(haystack: &str, phrase: &str, replacement: &str) -> String {
    let padded = format!(" {haystack} ");
    let needle = format!(" {phrase} ");
    padded.replace(&needle, &format!(" {replacement} "))
}

fn has_word(haystack: &str, phrase: &str) -> bool {
    let padded = format!(" {haystack} ");
    let needle = format!(" {phrase} ");
    padded.contains(&needle)
}

fn has_any(haystack: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|p| has_word(haystack, p))
}

const STOP_WORDS: &[&str] = &[
    "a", "an", "the", "in", "of", "with", "and", "or", "for", "to", "from", "on", "at", "by",
    "make", "build", "design", "generate", "create", "sew", "please", "muslin", "pattern", "using",
    "style", "look", "color", "colour", "fabric", "garment", "piece", "me", "i", "want", "need",
    "some", "that", "is", "it", "this", "very", "quite", "plain", "basic", "simple", "garment",
    "outfit", "clothes", "clothing", "please", "can", "you", "would", "like",
];

fn garment_phrase(garment: GarmentType) -> String {
    match garment {
        GarmentType::Tshirt => "T-shirt".to_owned(),
        other => other.as_str().to_owned(),
    }
}

/// Parse a plain-text garment prompt into a structured spec and a field-by-field explanation.
///
/// The parser is deterministic and offline. It uses a small grammar of garment nouns, synonyms,
/// modifiers, fabrics, and colours. It rejects prompts that do not name a supported garment.
pub fn parse_prompt(prompt: &str) -> Result<(GarmentSpec, DesignUnderstanding)> {
    let raw = prompt.trim();
    if raw.is_empty() {
        return Err(MuslinError::InvalidPattern(
            "empty prompt: describe a garment, for example \"pleated midi skirt in denim\""
                .to_owned(),
        ));
    }
    let text = normalize_prompt(raw);
    let mut assumptions: Vec<String> = Vec::new();
    let mut recognized_words: Vec<String> = Vec::new();
    let mut field_source: std::collections::BTreeMap<&'static str, &'static str> =
        std::collections::BTreeMap::new();

    // Garment type. Longest/most specific phrases are checked first.
    let (garment, garment_words): (GarmentType, &[&str]) =
        if has_any(&text, &["hoodie", "hooded", "fleece", "sweatshirt"]) {
            (
                GarmentType::Hoodie,
                &["hoodie", "hooded", "fleece", "sweatshirt"],
            )
        } else if has_any(&text, &["tshirt", "tee"]) {
            (GarmentType::Tshirt, &["tshirt", "tee"])
        } else if has_any(&text, &["dress", "frock", "gown"]) {
            (GarmentType::Dress, &["dress", "frock", "gown"])
        } else if has_any(&text, &["skirt"]) {
            (GarmentType::Skirt, &["skirt"])
        } else if has_any(&text, &["trousers", "trouser", "pants", "jeans", "slacks"]) {
            (
                GarmentType::Trousers,
                &["trousers", "trouser", "pants", "jeans", "slacks"],
            )
        } else if has_any(&text, &["coat", "overcoat", "parka"]) {
            (GarmentType::Coat, &["coat", "overcoat", "parka"])
        } else if has_any(&text, &["jacket", "blazer", "bomber"]) {
            (GarmentType::Jacket, &["jacket", "blazer", "bomber"])
        } else if has_any(&text, &["shirt", "blouse", "buttonup", "buttondown"]) {
            (
                GarmentType::Shirt,
                &["shirt", "blouse", "buttonup", "buttondown"],
            )
        } else {
            return Err(MuslinError::InvalidPattern(format!(
                "could not find a garment type in '{raw}'. Supported: {}",
                GarmentType::ALL
                    .iter()
                    .map(|g| g.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        };
    for word in garment_words {
        if has_word(&text, word) {
            recognized_words.push((*word).to_owned());
            break;
        }
    }
    field_source.insert("garment", "prompt");

    let mut spec = GarmentSpec {
        garment,
        ..GarmentSpec::default()
    };

    // Fit and silhouette.
    let fitted = has_any(
        &text,
        &[
            "fitted",
            "slim",
            "tight",
            "bodycon",
            "skintight",
            "tailored",
        ],
    );
    let oversized = has_any(&text, &["oversized", "baggy", "loose"]);
    let relaxed = has_any(&text, &["relaxed", "slouchy", "comfy"]);
    let aline = has_any(&text, &["aline", "a line", "flared", "flare"]);
    let straight = has_any(&text, &["straight", "pencil", "column"]);
    let pleated_word = has_any(
        &text,
        &["pleated", "pleat", "pleats", "accordion", "knife", "box"],
    );
    spec.fit = if pleated_word && matches!(garment, GarmentType::Skirt | GarmentType::Dress) {
        Fit::Pleated
    } else if oversized {
        Fit::Oversized
    } else if aline {
        Fit::Aline
    } else if fitted {
        Fit::Fitted
    } else if relaxed {
        Fit::Relaxed
    } else if straight {
        Fit::Straight
    } else {
        let default_fit = match garment {
            GarmentType::Dress => Fit::Fitted,
            GarmentType::Skirt => Fit::Aline,
            GarmentType::Hoodie => Fit::Relaxed,
            GarmentType::Coat => Fit::Relaxed,
            _ => Fit::Regular,
        };
        assumptions.push(format!(
            "fit defaulted to {} for a {}",
            default_fit.as_str(),
            garment.as_str()
        ));
        default_fit
    };
    let fit_from_prompt = pleated_word || oversized || aline || fitted || relaxed || straight;
    field_source.insert(
        "fit",
        if fit_from_prompt {
            "prompt"
        } else {
            "inferred"
        },
    );
    if pleated_word {
        recognized_words.push("pleated".to_owned());
    }

    // Length. Tokens like "short sleeve" belong to sleeves, so detect sleeves first and remove
    // those phrases from the copy used for length detection.
    let sleeves = if matches!(garment, GarmentType::Skirt | GarmentType::Trousers)
        || has_any(
            &text,
            &[
                "sleeveless",
                "tank",
                "camisole",
                "vest",
                "strappy",
                "halter",
            ],
        ) {
        SleeveLength::Sleeveless
    } else if has_any(
        &text,
        &[
            "threequarter",
            "three quarter",
            "3 4",
            "7 8",
            "elbow",
            "half sleeve",
        ],
    ) {
        if has_word(&text, "elbow") {
            SleeveLength::Elbow
        } else {
            SleeveLength::ThreeQuarter
        }
    } else if has_any(
        &text,
        &[
            "longsleeve",
            "long sleeve",
            "full sleeve",
            "long sleeved",
            "full sleeved",
        ],
    ) {
        SleeveLength::Long
    } else if has_any(
        &text,
        &[
            "short sleeve",
            "short sleeved",
            "short sleeves",
            "cap sleeve",
        ],
    ) {
        SleeveLength::Short
    } else {
        match garment {
            GarmentType::Tshirt => SleeveLength::Short,
            GarmentType::Shirt => SleeveLength::Long,
            GarmentType::Dress => SleeveLength::Short,
            GarmentType::Jacket | GarmentType::Hoodie => SleeveLength::Long,
            GarmentType::Coat => SleeveLength::Long,
            GarmentType::Skirt | GarmentType::Trousers => SleeveLength::Sleeveless,
        }
    };
    spec.sleeves = sleeves;
    let sleeves_from_prompt = sleeves != SleeveLength::Sleeveless
        && has_any(
            &text,
            &[
                "sleeveless",
                "tank",
                "camisole",
                "vest",
                "strappy",
                "halter",
                "threequarter",
                "three quarter",
                "elbow",
                "half sleeve",
                "longsleeve",
                "long sleeve",
                "full sleeve",
                "short sleeve",
                "short sleeves",
                "short sleeved",
                "cap sleeve",
            ],
        )
        || (matches!(garment, GarmentType::Skirt | GarmentType::Trousers));
    field_source.insert(
        "sleeves",
        if sleeves_from_prompt {
            "prompt"
        } else {
            "inferred"
        },
    );

    let length_text = text
        .replace("short sleeve", " ")
        .replace("short sleeved", " ")
        .replace("short sleeves", " ")
        .replace("long sleeve", " ")
        .replace("long sleeved", " ")
        .replace("long sleeves", " ")
        .replace("longsleeve", " ")
        .replace("full sleeve", " ")
        .replace("threequarter", " ")
        .replace("three quarter", " ");
    let length_from_prompt = if has_any(&length_text, &["cropped", "crop", "cropped fit"]) {
        Some(GarmentLength::Cropped)
    } else if has_any(
        &length_text,
        &["floor length", "floor", "maxi", "full length", "long"],
    ) {
        if has_word(&length_text, "maxi") || has_word(&length_text, "floor") {
            Some(GarmentLength::Maxi)
        } else {
            Some(GarmentLength::Long)
        }
    } else if has_any(
        &length_text,
        &["midi", "mid calf", "calf length", "tea length"],
    ) {
        Some(GarmentLength::Midi)
    } else if has_any(&length_text, &["ankle", "ankle length", "full"]) {
        Some(GarmentLength::Ankle)
    } else if has_any(
        &length_text,
        &["knee", "knee length", "above knee", "below knee"],
    ) {
        Some(GarmentLength::Knee)
    } else if has_any(&length_text, &["mini", "micro", "short"]) {
        Some(GarmentLength::Short)
    } else if has_any(&length_text, &["waist length", "waist"]) {
        Some(GarmentLength::Waist)
    } else if has_any(&length_text, &["hip length", "hip", "tunic"]) {
        Some(GarmentLength::Hip)
    } else {
        None
    };
    spec.length = match length_from_prompt {
        Some(length) => length,
        None => {
            let default_length = match garment {
                GarmentType::Tshirt | GarmentType::Shirt | GarmentType::Hoodie => {
                    GarmentLength::Hip
                }
                GarmentType::Jacket => GarmentLength::Hip,
                GarmentType::Coat => GarmentLength::Knee,
                GarmentType::Dress => GarmentLength::Knee,
                GarmentType::Skirt => GarmentLength::Knee,
                GarmentType::Trousers => GarmentLength::Long,
            };
            assumptions.push(format!(
                "length defaulted to {} for a {}",
                default_length.as_str(),
                garment.as_str()
            ));
            default_length
        }
    };
    field_source.insert(
        "length",
        if length_from_prompt.is_some() {
            "prompt"
        } else {
            "inferred"
        },
    );
    if length_from_prompt.is_some() {
        let word = match spec.length {
            GarmentLength::Cropped => "cropped",
            GarmentLength::Waist => "waist",
            GarmentLength::Hip => "hip",
            GarmentLength::Short => "mini",
            GarmentLength::Knee => "knee",
            GarmentLength::Midi => "midi",
            GarmentLength::Long => "long",
            GarmentLength::Ankle => "ankle",
            GarmentLength::Maxi => "maxi",
        };
        recognized_words.push(word.to_owned());
    }

    // Neckline.
    let neckline_from_prompt = if matches!(garment, GarmentType::Skirt | GarmentType::Trousers) {
        None
    } else if has_any(&text, &["vneck", "v neck", "vee neck", "plunge"]) {
        Some(Neckline::VNeck)
    } else if has_any(&text, &["scoop", "scooped"]) {
        Some(Neckline::Scoop)
    } else if has_any(&text, &["boat", "bateau", "wide neck"]) {
        Some(Neckline::Boat)
    } else if has_any(&text, &["square neck", "square"]) {
        Some(Neckline::Square)
    } else if has_any(&text, &["high neck", "mock", "turtleneck", "turtle neck"]) {
        Some(Neckline::Mock)
    } else if has_any(&text, &["crew", "round neck", "round"]) {
        Some(Neckline::Crew)
    } else {
        None
    };
    spec.neckline = match garment {
        GarmentType::Skirt | GarmentType::Trousers => Neckline::NotApplicable,
        _ => neckline_from_prompt.unwrap_or(Neckline::Crew),
    };
    field_source.insert(
        "neckline",
        if matches!(garment, GarmentType::Skirt | GarmentType::Trousers) {
            "inferred"
        } else if neckline_from_prompt.is_some() {
            "prompt"
        } else {
            "inferred"
        },
    );
    if let Some(n) = neckline_from_prompt {
        recognized_words.push(n.as_str().replace('_', "-"));
    }

    // Collar.
    let collar_from_prompt = if matches!(garment, GarmentType::Skirt | GarmentType::Trousers) {
        None
    } else if has_any(&text, &["hood", "hooded"]) {
        Some(Collar::Hood)
    } else if has_any(
        &text,
        &["mandarin", "stand collar", "band collar", "mock collar"],
    ) {
        Some(Collar::Stand)
    } else if has_any(&text, &["lapel", "notch", "peak lapel"]) {
        Some(Collar::Lapel)
    } else if has_any(
        &text,
        &[
            "shirt collar",
            "point collar",
            "collared",
            "collar",
            "buttonup",
            "buttondown",
        ],
    ) {
        Some(Collar::Shirt)
    } else if has_any(&text, &["collarless", "no collar"]) {
        Some(Collar::None)
    } else {
        None
    };
    spec.collar = match garment {
        GarmentType::Skirt | GarmentType::Trousers => Collar::None,
        GarmentType::Hoodie => Collar::Hood,
        GarmentType::Shirt => collar_from_prompt.unwrap_or(Collar::Shirt),
        GarmentType::Jacket | GarmentType::Coat => collar_from_prompt.unwrap_or(Collar::Lapel),
        _ => collar_from_prompt.unwrap_or(Collar::None),
    };
    field_source.insert(
        "collar",
        if garment == GarmentType::Hoodie {
            "inferred"
        } else if collar_from_prompt.is_some() {
            "prompt"
        } else {
            "inferred"
        },
    );
    if let Some(c) = collar_from_prompt {
        recognized_words.push(c.as_str().to_owned());
    }

    // Pleats and count.
    if pleated_word && matches!(garment, GarmentType::Skirt | GarmentType::Dress) {
        let defaults = 8u32;
        let count = parse_pleat_count(&text).unwrap_or(defaults);
        if parse_pleat_count(&text).is_none() {
            assumptions.push(format!(
                "pleat count defaulted to {defaults} because no number was given"
            ));
        }
        spec.pleats = count;
        field_source.insert(
            "pleats",
            if parse_pleat_count(&text).is_some() {
                "prompt"
            } else {
                "inferred"
            },
        );
    } else {
        spec.pleats = 0;
        field_source.insert("pleats", "inferred");
    }

    // Fabric.
    let fabric_from_prompt = if has_any(&text, &["denim", "jean", "jeans", "chambray"]) {
        Some(FabricKind::Denim)
    } else if has_any(&text, &["chiffon"]) {
        Some(FabricKind::Chiffon)
    } else if has_any(&text, &["satin"]) {
        Some(FabricKind::Satin)
    } else if has_any(&text, &["crepe", "crêpe"]) {
        Some(FabricKind::Crepe)
    } else if has_any(&text, &["velvet"]) {
        Some(FabricKind::Velvet)
    } else if has_any(&text, &["corduroy"]) {
        Some(FabricKind::Corduroy)
    } else if has_any(&text, &["canvas"]) {
        Some(FabricKind::Canvas)
    } else if has_any(&text, &["nylon"]) {
        Some(FabricKind::Nylon)
    } else if has_any(&text, &["tulle"]) {
        Some(FabricKind::Tulle)
    } else if has_any(&text, &["fleece"]) {
        Some(FabricKind::Fleece)
    } else if has_any(&text, &["linen", "flax"]) {
        Some(FabricKind::Linen)
    } else if has_any(&text, &["tweed"]) {
        Some(FabricKind::Tweed)
    } else if has_any(&text, &["flannel"]) {
        Some(FabricKind::Flannel)
    } else if has_any(&text, &["silk", "sateen"]) {
        Some(FabricKind::Silk)
    } else if has_any(
        &text,
        &["knit", "jersey", "jersey knit", "knit jersey", "ribbed"],
    ) {
        Some(FabricKind::KnitJersey)
    } else if has_any(&text, &["wool", "cashmere", "felt"]) {
        Some(FabricKind::Wool)
    } else if has_any(&text, &["leather", "suede", "faux leather"]) {
        Some(FabricKind::Leather)
    } else if has_any(&text, &["organza", "voile"]) {
        Some(FabricKind::Organza)
    } else if has_any(&text, &["neoprene", "scuba"]) {
        Some(FabricKind::Neoprene)
    } else if has_any(
        &text,
        &["cotton", "poplin", "cotton poplin", "broadcloth", "oxford"],
    ) {
        Some(FabricKind::CottonPoplin)
    } else {
        None
    };
    spec.fabric = match fabric_from_prompt {
        Some(fabric) => fabric,
        None => {
            let default_fabric = match garment {
                GarmentType::Tshirt | GarmentType::Hoodie => FabricKind::KnitJersey,
                GarmentType::Jacket | GarmentType::Coat => FabricKind::Wool,
                _ => FabricKind::CottonPoplin,
            };
            assumptions.push(format!(
                "fabric defaulted to {} for a {}",
                default_fabric.label().to_lowercase(),
                garment.as_str()
            ));
            default_fabric
        }
    };
    field_source.insert(
        "fabric",
        if fabric_from_prompt.is_some() {
            "prompt"
        } else {
            "inferred"
        },
    );
    if let Some(fabric) = fabric_from_prompt {
        recognized_words.push(fabric.as_str().replace('_', " "));
    }

    // Colour.
    let colour_from_prompt = parse_colour(&text);
    spec.colour = match colour_from_prompt {
        Some(colour) => colour.to_owned(),
        None => {
            let default = default_colour(spec.fabric);
            if spec.fabric != FabricKind::CottonPoplin || fabric_from_prompt.is_some() {
                assumptions.push(format!(
                    "colour defaulted to {default} for {}",
                    spec.fabric.label().to_lowercase()
                ));
            }
            default.to_owned()
        }
    };
    field_source.insert(
        "colour",
        if colour_from_prompt.is_some() {
            "prompt"
        } else {
            "inferred"
        },
    );
    if let Some(colour) = colour_from_prompt {
        recognized_words.push(colour.to_owned());
    }

    spec.ease_mm = spec.fit.default_ease_mm();
    spec.length_scale = 1.0;

    // Unrecognized content words (informational only).
    let mut unrecognized = Vec::new();
    for token in text.split_whitespace() {
        let token_lower = token.to_ascii_lowercase();
        let is_number = token_lower.chars().all(|c| c.is_ascii_digit());
        let is_known_stop = STOP_WORDS.contains(&token_lower.as_str());
        let is_recognized = recognized_words.iter().any(|w| {
            let w = w.to_ascii_lowercase();
            w == token_lower
                || w.split(' ').any(|part| part == token_lower)
                || w.replace(' ', "") == token_lower
        });
        let is_grammar_word = [
            "sleeve",
            "sleeves",
            "sleeved",
            "length",
            "fit",
            "neck",
            "collar",
            "pleat",
            "pleats",
            "knife",
            "box",
            "hood",
            "hooded",
            "trim",
            "detail",
            "details",
            "long",
            "short",
            "full",
            "mini",
            "maxi",
            "midi",
            "knee",
            "ankle",
            "floor",
            "waist",
            "hip",
            "cropped",
            "crop",
            "round",
            "square",
            "boat",
            "scoop",
            "high",
            "mock",
            "lapel",
            "stand",
            "turtleneck",
        ];
        if is_number
            || is_known_stop
            || is_recognized
            || is_grammar_word.contains(&token_lower.as_str())
        {
            continue;
        }
        if !unrecognized.contains(&token_lower) {
            unrecognized.push(token_lower);
        }
    }

    let fields = vec![
        UnderstandingField {
            field: "garment".to_owned(),
            value: garment_phrase(garment),
            source: field_source
                .get("garment")
                .copied()
                .unwrap_or("prompt")
                .to_owned(),
        },
        UnderstandingField {
            field: "length".to_owned(),
            value: format!(
                "{} ({} mm nominal)",
                spec.length.as_str(),
                nominal_length_mm(garment, spec.length) as i64
            ),
            source: field_source
                .get("length")
                .copied()
                .unwrap_or("inferred")
                .to_owned(),
        },
        UnderstandingField {
            field: "fit".to_owned(),
            value: spec.fit.as_str().replace('_', " "),
            source: field_source
                .get("fit")
                .copied()
                .unwrap_or("inferred")
                .to_owned(),
        },
        UnderstandingField {
            field: "sleeves".to_owned(),
            value: spec.sleeves.as_str().replace('_', " "),
            source: field_source
                .get("sleeves")
                .copied()
                .unwrap_or("inferred")
                .to_owned(),
        },
        UnderstandingField {
            field: "neckline".to_owned(),
            value: spec.neckline.as_str().replace('_', " "),
            source: field_source
                .get("neckline")
                .copied()
                .unwrap_or("inferred")
                .to_owned(),
        },
        UnderstandingField {
            field: "collar".to_owned(),
            value: spec.collar.as_str().to_owned(),
            source: field_source
                .get("collar")
                .copied()
                .unwrap_or("inferred")
                .to_owned(),
        },
        UnderstandingField {
            field: "pleats".to_owned(),
            value: if spec.pleats > 0 {
                format!("{} knife pleats", spec.pleats)
            } else {
                "none".to_owned()
            },
            source: field_source
                .get("pleats")
                .copied()
                .unwrap_or("inferred")
                .to_owned(),
        },
        UnderstandingField {
            field: "fabric".to_owned(),
            value: spec.fabric.label().to_lowercase(),
            source: field_source
                .get("fabric")
                .copied()
                .unwrap_or("inferred")
                .to_owned(),
        },
        UnderstandingField {
            field: "colour".to_owned(),
            value: spec.colour.clone(),
            source: field_source
                .get("colour")
                .copied()
                .unwrap_or("inferred")
                .to_owned(),
        },
        UnderstandingField {
            field: "ease".to_owned(),
            value: format!("{} mm", spec.ease_mm as i64),
            source: "inferred".to_owned(),
        },
    ];
    let understanding = DesignUnderstanding {
        prompt: raw.to_owned(),
        fields,
        assumptions,
        unrecognized,
        summary: spec.describe(),
    };
    Ok((spec, understanding))
}

fn parse_pleat_count(text: &str) -> Option<u32> {
    let digits: Vec<u32> = text
        .split_whitespace()
        .filter_map(|token| token.parse::<u32>().ok())
        .filter(|n| (3..=24).contains(n))
        .collect();
    if let Some(&n) = digits.first() {
        return Some(n);
    }
    let words = [
        ("three", 3),
        ("four", 4),
        ("five", 5),
        ("six", 6),
        ("seven", 7),
        ("eight", 8),
        ("nine", 9),
        ("ten", 10),
        ("eleven", 11),
        ("twelve", 12),
    ];
    for (word, n) in words {
        if has_word(text, word) {
            return Some(n);
        }
    }
    None
}

fn parse_colour(text: &str) -> Option<&'static str> {
    let colours: &[(&[&str], &'static str)] = &[
        (&["offwhite", "ivory", "cream", "white"], "white"),
        (&["black", "jet"], "black"),
        (&["charcoal", "slate"], "charcoal"),
        (&["grey", "gray", "ash"], "grey"),
        (&["navy"], "navy"),
        (&["indigo"], "indigo"),
        (
            &["cobalt", "royal blue", "sky blue", "blue", "azure"],
            "blue",
        ),
        (&["teal", "turquoise", "cyan", "aqua"], "teal"),
        (&["emerald", "forest", "kelly", "green"], "green"),
        (&["olive", "khaki", "sage"], "olive"),
        (&["mustard", "gold", "yellow"], "yellow"),
        (&["orange", "rust", "terracotta", "apricot"], "orange"),
        (&["burgundy", "maroon", "wine", "claret"], "burgundy"),
        (&["red", "crimson", "scarlet", "cherry"], "red"),
        (&["pink", "blush", "rose"], "pink"),
        (&["lilac", "lavender", "purple", "violet", "plum"], "purple"),
        (&["brown", "chocolate", "espresso"], "brown"),
        (&["tan", "camel", "beige", "sand", "taupe"], "beige"),
    ];
    for (phrases, name) in colours {
        if has_any(text, phrases) {
            return Some(name);
        }
    }
    None
}

const BASE_CIRCUMFERENCE_MM: f64 = 960.0;

fn segment(id: &str, geometry: SegmentGeometry) -> PathSegment {
    PathSegment {
        id: id.to_owned(),
        geometry,
    }
}

fn seam(id: &str, name: &str, segments: &[&str]) -> SeamLine {
    SeamLine {
        id: id.to_owned(),
        name: name.to_owned(),
        segment_ids: segments.iter().map(|s| (*s).to_owned()).collect(),
    }
}

fn grainline(x: f64, y0: f64, y1: f64) -> InternalLine {
    InternalLine {
        id: "grainline".to_owned(),
        name: "Grain line".to_owned(),
        kind: InternalLineKind::Grainline,
        path: BezierPath {
            start: Vec2::new(x, y0),
            segments: vec![segment(
                "line",
                SegmentGeometry::Line {
                    to: Vec2::new(x, y1),
                },
            )],
            closed: false,
        },

        dart: None,
    }
}

fn neck_depths(spec: &GarmentSpec) -> (f64, f64) {
    let mut front: f64 = match spec.neckline {
        Neckline::NotApplicable => 60.0,
        Neckline::Crew => 95.0,
        Neckline::VNeck => 175.0,
        Neckline::Scoop => 140.0,
        Neckline::Boat => 58.0,
        Neckline::Square => 125.0,
        Neckline::Mock => 42.0,
    };
    let mut back: f64 = match spec.neckline {
        Neckline::NotApplicable => 40.0,
        Neckline::Crew => 48.0,
        Neckline::VNeck => 60.0,
        Neckline::Scoop => 65.0,
        Neckline::Boat => 48.0,
        Neckline::Square => 52.0,
        Neckline::Mock => 26.0,
    };
    match spec.collar {
        Collar::Hood => {
            front += 25.0;
            back += 15.0;
        }
        Collar::Shirt => {
            front = front.min(75.0);
            back = back.min(42.0);
        }
        Collar::Lapel => {
            front = front.max(155.0);
            back = back.max(50.0);
        }
        Collar::Stand => {
            front = front.min(55.0);
            back = back.min(32.0);
        }
        Collar::None => {}
    }
    (front, back)
}

fn bodice_piece(
    id: &str,
    name: &str,
    x0: f64,
    width: f64,
    length: f64,
    neck_depth: f64,
) -> PatternPiece {
    let x1 = x0 + width;
    let underarm_y = (length - 262.0).max(40.0);
    let rise = length - underarm_y;
    let shoulder_inset = 0.1146 * width;
    let neck_half = 0.1667 * width;
    let center = x0 + width * 0.5;
    let neck_y = (length - neck_depth * 1.15).max(length - 0.36 * length);
    let outline = BezierPath {
        start: Vec2::new(x0, 0.0),
        segments: vec![
            segment(
                "bottom",
                SegmentGeometry::Line {
                    to: Vec2::new(x1, 0.0),
                },
            ),
            segment(
                "side_right",
                SegmentGeometry::Line {
                    to: Vec2::new(x1, underarm_y),
                },
            ),
            segment(
                "armhole_right",
                SegmentGeometry::Cubic {
                    c1: Vec2::new(x1, underarm_y + 0.344 * rise),
                    c2: Vec2::new(x1 - 0.021 * width, underarm_y + 0.668 * rise),
                    to: Vec2::new(x1 - shoulder_inset, length),
                },
            ),
            segment(
                "shoulder_right",
                SegmentGeometry::Line {
                    to: Vec2::new(center + neck_half, length),
                },
            ),
            segment(
                "neck",
                SegmentGeometry::Cubic {
                    c1: Vec2::new(center + neck_half * 0.76, neck_y),
                    c2: Vec2::new(center - neck_half * 0.76, neck_y),
                    to: Vec2::new(center - neck_half, length),
                },
            ),
            segment(
                "shoulder_left",
                SegmentGeometry::Line {
                    to: Vec2::new(x0 + shoulder_inset, length),
                },
            ),
            segment(
                "armhole_left",
                SegmentGeometry::Cubic {
                    c1: Vec2::new(x0 + 0.021 * width, underarm_y + 0.668 * rise),
                    c2: Vec2::new(x0, underarm_y + 0.344 * rise),
                    to: Vec2::new(x0, underarm_y),
                },
            ),
            segment(
                "side_left",
                SegmentGeometry::Line {
                    to: Vec2::new(x0, 0.0),
                },
            ),
        ],
        closed: true,
    };
    PatternPiece {
        id: id.to_owned(),
        name: name.to_owned(),
        layer: 0,
        outline,
        seam_lines: vec![
            seam("side_right", "Right side seam", &["side_right"]),
            seam("side_left", "Left side seam", &["side_left"]),
            seam("shoulder_right", "Right shoulder", &["shoulder_right"]),
            seam("shoulder_left", "Left shoulder", &["shoulder_left"]),
            seam("armhole_right", "Right armhole", &["armhole_right"]),
            seam("armhole_left", "Left armhole", &["armhole_left"]),
            seam("neckline", "Neckline", &["neck"]),
            seam("hem", "Hem", &["bottom"]),
        ],
        internal_lines: vec![grainline(center, length * 0.15, length * 0.62)],
    }
}

fn sleeve_piece(id: &str, name: &str, x0: f64, y0: f64, length: f64) -> PatternPiece {
    let width = 500.0;
    let outline = BezierPath {
        start: Vec2::new(x0, y0),
        segments: vec![
            segment(
                "bottom",
                SegmentGeometry::Line {
                    to: Vec2::new(x0 + width, y0),
                },
            ),
            segment(
                "underarm_right",
                SegmentGeometry::Line {
                    to: Vec2::new(x0 + width, y0 + length),
                },
            ),
            segment(
                "cap_back",
                SegmentGeometry::Line {
                    to: Vec2::new(x0 + width * 0.5, y0 + length),
                },
            ),
            segment(
                "cap_front",
                SegmentGeometry::Line {
                    to: Vec2::new(x0, y0 + length),
                },
            ),
            segment(
                "underarm_left",
                SegmentGeometry::Line {
                    to: Vec2::new(x0, y0),
                },
            ),
        ],
        closed: true,
    };
    PatternPiece {
        id: id.to_owned(),
        name: name.to_owned(),
        layer: 0,
        outline,
        seam_lines: vec![
            seam("underarm_left", "Underarm seam (left)", &["underarm_left"]),
            seam(
                "underarm_right",
                "Underarm seam (right)",
                &["underarm_right"],
            ),
            seam("cap_front", "Front sleeve cap", &["cap_front"]),
            seam("cap_back", "Back sleeve cap", &["cap_back"]),
            seam("hem", "Sleeve hem", &["bottom"]),
        ],
        internal_lines: vec![grainline(
            x0 + width * 0.5,
            y0 + length * 0.2,
            y0 + length * 0.8,
        )],
    }
}

fn skirt_piece(id: &str, name: &str, x0: f64, width: f64, length: f64) -> PatternPiece {
    let x1 = x0 + width;
    // Slightly curved hem and waist for a garment-like outline; the wrap maps X linearly.
    let hem_curve = (width * 0.02).min(18.0);
    let outline = BezierPath {
        start: Vec2::new(x0, hem_curve),
        segments: vec![
            segment(
                "bottom",
                SegmentGeometry::Cubic {
                    c1: Vec2::new(x0 + width * 0.3, -hem_curve * 0.25),
                    c2: Vec2::new(x0 + width * 0.7, -hem_curve * 0.25),
                    to: Vec2::new(x1, hem_curve),
                },
            ),
            segment(
                "side_right",
                SegmentGeometry::Line {
                    to: Vec2::new(x1, length),
                },
            ),
            segment(
                "top",
                SegmentGeometry::Cubic {
                    c1: Vec2::new(x0 + width * 0.7, length + hem_curve * 0.3),
                    c2: Vec2::new(x0 + width * 0.3, length + hem_curve * 0.3),
                    to: Vec2::new(x0, length),
                },
            ),
            segment(
                "side_left",
                SegmentGeometry::Line {
                    to: Vec2::new(x0, hem_curve),
                },
            ),
        ],
        closed: true,
    };
    PatternPiece {
        id: id.to_owned(),
        name: name.to_owned(),
        layer: 0,
        outline,
        seam_lines: vec![
            seam("side_left", "Left side seam", &["side_left"]),
            seam("side_right", "Right side seam", &["side_right"]),
            seam("waist", "Waist", &["top"]),
            seam("hem", "Hem", &["bottom"]),
        ],
        internal_lines: vec![grainline(x0 + width * 0.5, length * 0.15, length * 0.7)],
    }
}

fn leg_piece(id: &str, name: &str, x0: f64, width: f64, length: f64) -> PatternPiece {
    let x1 = x0 + width;
    let outline = BezierPath {
        start: Vec2::new(x0, 0.0),
        segments: vec![
            segment(
                "bottom",
                SegmentGeometry::Line {
                    to: Vec2::new(x1, 0.0),
                },
            ),
            segment(
                "inseam_right",
                SegmentGeometry::Line {
                    to: Vec2::new(x1, length),
                },
            ),
            segment(
                "top",
                SegmentGeometry::Line {
                    to: Vec2::new(x0, length),
                },
            ),
            segment(
                "inseam_left",
                SegmentGeometry::Line {
                    to: Vec2::new(x0, 0.0),
                },
            ),
        ],
        closed: true,
    };
    PatternPiece {
        id: id.to_owned(),
        name: name.to_owned(),
        layer: 0,
        outline,
        seam_lines: vec![
            seam("outseam_left", "Left outseam", &["inseam_left"]),
            seam("outseam_right", "Right outseam", &["inseam_right"]),
            seam("hem", "Hem", &["bottom"]),
            seam("waist", "Waistband edge", &["top"]),
        ],
        internal_lines: vec![grainline(x0 + width * 0.5, length * 0.15, length * 0.75)],
    }
}

/// Build a pattern from a structured garment spec, apply automatic sewing, repair and validate.
///
/// This never returns an invalid pattern. If a generated piece fails validation, the piece is
/// repaired or dropped and the reason is reported in [`BuiltDesign::repairs`].
pub fn build_from_spec(spec: &GarmentSpec) -> Result<BuiltDesign> {
    let mut spec = spec.clone();
    let mut repairs = spec.sanitize();
    spec.ease_mm = spec.ease_mm.clamp(0.0, 420.0);
    let length = spec.length_mm().clamp(300.0, 1700.0);
    let circumference = BASE_CIRCUMFERENCE_MM + spec.ease_mm;
    let mut half_width = circumference * 0.5;
    if spec.pleats > 0 {
        // Extra fabric for pleat folds, split across front and back.
        half_width += spec.pleats as f64 * 8.0;
    }
    if spec.fit == Fit::Aline && !matches!(spec.garment, GarmentType::Trousers) {
        half_width += 22.0;
    }
    let width = half_width.clamp(180.0, 620.0);

    let (front_neck, back_neck) = neck_depths(&spec);
    let mut pieces: Vec<PatternPiece> = Vec::new();
    let mut pleats: Vec<Pleat> = Vec::new();

    match spec.garment {
        GarmentType::Skirt => {
            pieces.push(skirt_piece(
                "skirt_front",
                "Skirt front",
                -width,
                width,
                length,
            ));
            pieces.push(skirt_piece("skirt_back", "Skirt back", 0.0, width, length));
            if spec.pleats > 0 {
                let front_count = (spec.pleats as usize).div_ceil(2);
                let back_count = spec.pleats as usize - front_count;
                let add_pleats =
                    |piece_id: &str, x0: f64, count: usize, pleats: &mut Vec<Pleat>| {
                        for i in 0..count {
                            let t = (i as f64 + 1.0) / (count as f64 + 1.0);
                            let x = x0 + width * (0.12 + 0.76 * t);
                            pleats.push(Pleat {
                                id: format!("{piece_id}-pleat-{}", i + 1),
                                name: format!("Knife pleat {}", i + 1),
                                piece: piece_id.to_owned(),
                                start: Vec2::new(x, length * 0.97),
                                end: Vec2::new(x, 24.0),
                                width_mm: 34.0,
                                depth_mm: 13.0,
                                kind: crate::pattern::PleatKind::Knife,
                                count: 1,
                                spacing_mm: 0.0,
                                fold_direction: 1,
                            });
                        }
                    };
                add_pleats("skirt_front", -width, front_count, &mut pleats);
                add_pleats("skirt_back", 0.0, back_count, &mut pleats);
            }
        }
        GarmentType::Trousers => {
            let leg_width = (width * 0.74).clamp(260.0, 440.0);
            pieces.push(leg_piece(
                "leg_left", "Left leg", -leg_width, leg_width, length,
            ));
            pieces.push(leg_piece("leg_right", "Right leg", 0.0, leg_width, length));
        }
        GarmentType::Tshirt
        | GarmentType::Shirt
        | GarmentType::Dress
        | GarmentType::Hoodie
        | GarmentType::Jacket
        | GarmentType::Coat => {
            pieces.push(bodice_piece(
                "front",
                "Front body",
                -width,
                width,
                length,
                front_neck,
            ));
            pieces.push(bodice_piece(
                "back",
                "Back body",
                0.0,
                width,
                length,
                back_neck,
            ));
            if matches!(spec.garment, GarmentType::Dress) && spec.pleats > 0 {
                let per_piece = (spec.pleats as usize).div_ceil(2);
                for (piece_id, x0) in [("front", -width), ("back", 0.0)] {
                    for i in 0..per_piece {
                        let t = (i as f64 + 1.0) / (per_piece as f64 + 1.0);
                        let x = x0 + width * (0.15 + 0.7 * t);
                        pleats.push(Pleat {
                            id: format!("{piece_id}-pleat-{}", i + 1),
                            name: format!("Skirt pleat {}", i + 1),
                            piece: piece_id.to_owned(),
                            start: Vec2::new(x, length * 0.52),
                            end: Vec2::new(x, 24.0),
                            width_mm: 34.0,
                            depth_mm: 13.0,
                            kind: crate::pattern::PleatKind::Knife,
                            count: 1,
                            spacing_mm: 0.0,
                            fold_direction: 1,
                        });
                    }
                }
            }
            let sleeve_len = match spec.sleeves {
                SleeveLength::Sleeveless => 0.0,
                SleeveLength::Short => 190.0,
                SleeveLength::Elbow => 330.0,
                SleeveLength::ThreeQuarter => 430.0,
                SleeveLength::Long => 560.0,
            };
            if sleeve_len > 0.0 {
                pieces.push(sleeve_piece(
                    "sleeve_right",
                    "Right sleeve",
                    620.0,
                    0.0,
                    sleeve_len,
                ));
                pieces.push(sleeve_piece(
                    "sleeve_left",
                    "Left sleeve",
                    620.0,
                    sleeve_len + 90.0,
                    sleeve_len,
                ));
            }
        }
    }

    let mut pattern = Pattern {
        schema_version: SCHEMA_VERSION,
        name: spec.describe(),
        units: UNITS_MM.to_owned(),
        pieces,
        sewing: Vec::new(),
        pins: Vec::new(),
        tacks: Vec::new(),
        pleats,
        trims: Vec::new(),
        buttonholes: Vec::new(),

        notches: Vec::new(),
        seam_allowances: Vec::new(),
        uv_edit: None,
        annotations: Vec::new(),
    };
    // Repair and validate before sewing; invalid pieces are removed and reported.
    repairs.extend(repair_and_validate(&mut pattern)?);
    let sewing_plan = propose_sewing(&pattern);
    apply_sewing_plan(&mut pattern, &sewing_plan)?;
    pattern.validate()?;
    Ok(BuiltDesign {
        spec,
        pattern,
        sewing_plan,
        repairs,
    })
}

/// Result of building a pattern from a spec or prompt.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuiltDesign {
    /// Sanitised spec used for the build.
    pub spec: GarmentSpec,
    /// Validated pattern with automatic sewing applied.
    pub pattern: Pattern,
    /// Proposed sewing plan with mismatch report.
    pub sewing_plan: SewingPlan,
    /// Repairs applied to make the output valid.
    pub repairs: Vec<String>,
}

/// Source of a design draft.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DesignSource {
    /// Plain-text prompt.
    Prompt {
        /// Original prompt.
        prompt: String,
    },
    /// Structured garment spec.
    Spec,
    /// SVG or PNG sketch.
    Sketch {
        /// Source path or descriptor.
        path: String,
        /// Register kind (`svg` or `png`).
        format: String,
    },
}

/// A draft pattern ready for review, before the user accepts it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesignDraft {
    /// Draft schema version.
    pub schema_version: u32,
    /// Where the draft came from.
    pub source: DesignSource,
    /// Structured spec (for prompts and specs; default for sketches).
    pub spec: Option<GarmentSpec>,
    /// What the parser understood.
    pub understanding: DesignUnderstanding,
    /// Validated pattern pieces and proposed sewing.
    pub pattern: Pattern,
    /// Sewing proposal with length mismatch report.
    pub sewing_plan: SewingPlan,
    /// Validation and repair report.
    pub validation: ValidationReport,
    /// Repairs applied during generation.
    pub repairs: Vec<String>,
}

impl DesignDraft {
    /// Build a draft from a plain-text prompt without committing it.
    pub fn from_prompt(prompt: &str) -> Result<Self> {
        let (spec, understanding) = parse_prompt(prompt)?;
        let mut draft = Self::from_spec_internal(
            spec,
            DesignSource::Prompt {
                prompt: prompt.trim().to_owned(),
            },
            understanding,
        )?;
        // Ensure the pattern name uses the descriptive spec name.
        draft.pattern.name = draft
            .spec
            .as_ref()
            .map(|s| s.describe())
            .unwrap_or_else(|| draft.pattern.name.clone());
        draft.pattern.validate()?;
        Ok(draft)
    }

    /// Build a draft from a structured garment spec. Fields left at defaults are sanitised.
    pub fn from_spec(spec: GarmentSpec) -> Result<Self> {
        let mut spec = spec;
        let mut repairs = spec.sanitize();
        let mut fields = Vec::new();
        for (field, value) in [
            ("garment", spec.garment.as_str().to_owned()),
            ("length", spec.length.as_str().to_owned()),
            ("fit", spec.fit.as_str().replace('_', " ")),
            ("sleeves", spec.sleeves.as_str().replace('_', " ")),
            ("neckline", spec.neckline.as_str().replace('_', " ")),
            ("collar", spec.collar.as_str().to_owned()),
            (
                "pleats",
                if spec.pleats > 0 {
                    spec.pleats.to_string()
                } else {
                    "none".to_owned()
                },
            ),
            ("fabric", spec.fabric.as_str().to_owned()),
            ("colour", spec.colour.clone()),
        ] {
            fields.push(UnderstandingField {
                field: field.to_owned(),
                value,
                source: "spec".to_owned(),
            });
        }
        let understanding = DesignUnderstanding {
            prompt: String::new(),
            fields,
            assumptions: Vec::new(),
            unrecognized: Vec::new(),
            summary: spec.describe(),
        };
        repairs.extend(spec.sanitize());
        let mut draft = Self::from_spec_internal(spec, DesignSource::Spec, understanding)?;
        draft.repairs.extend(repairs);
        Ok(draft)
    }

    fn from_spec_internal(
        spec: GarmentSpec,
        source: DesignSource,
        understanding: DesignUnderstanding,
    ) -> Result<Self> {
        let built = build_from_spec(&spec)?;
        let validation = ValidationReport {
            validated: true,
            piece_count: built.pattern.pieces.len(),
            sewing_count: built.pattern.sewing.len(),
            repairs: built.repairs.clone(),
        };
        Ok(Self {
            schema_version: 1,
            source,
            spec: Some(built.spec),
            understanding,
            pattern: built.pattern,
            sewing_plan: built.sewing_plan,
            validation,
            repairs: built.repairs,
        })
    }

    /// Format a human-readable review of the draft: understanding, pieces, and sewing plan.
    pub fn review_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if self.source == (DesignSource::Spec) {
            lines.push(format!("Design: {}", self.understanding.summary));
        } else {
            lines.extend(self.understanding.lines());
        }
        lines.push(format!(
            "Pattern '{}': {} pieces, {} sewing relations, {} pleats",
            self.pattern.name,
            self.pattern.pieces.len(),
            self.pattern.sewing.len(),
            self.pattern.pleats.len()
        ));
        for piece in &self.pattern.pieces {
            let area = piece.flattened_area_mm2();
            lines.push(format!(
                "  piece {:<14} {} ({:.0} cm2, {} seams)",
                piece.id,
                piece.name,
                area / 100.0,
                piece.seam_lines.len()
            ));
        }
        let plan = &self.sewing_plan;
        lines.push(format!(
            "Sewing plan: {} proposed, {} length mismatch(es), {} unpaired seam(s), tolerance {:.0}%",
            plan.pairs.len(),
            plan.mismatches.len(),
            plan.unpaired.len(),
            plan.tolerance_percent
        ));
        for pair in &plan.pairs {
            lines.push(format!(
                "  sew {}.{} <-> {}.{} ({} mm vs {} mm, diff {:+.1} mm, {:+.1}%, reverse_b={})",
                pair.a.piece,
                pair.a.seam,
                pair.b.piece,
                pair.b.seam,
                pair.length_a_mm.round() as i64,
                pair.length_b_mm.round() as i64,
                pair.length_diff_mm,
                pair.length_diff_percent,
                pair.reverse_b
            ));
        }
        for mismatch in &plan.mismatches {
            lines.push(format!(
                "  MISMATCH {}.{} <-> {}.{}: {} mm vs {} mm ({:+.1}%)",
                mismatch.a.piece,
                mismatch.a.seam,
                mismatch.b.piece,
                mismatch.b.seam,
                mismatch.length_a_mm.round() as i64,
                mismatch.length_b_mm.round() as i64,
                mismatch.length_diff_percent
            ));
        }
        for seam_ref in &plan.unpaired {
            lines.push(format!(
                "  unpaired {}.{} ({} mm)",
                seam_ref.piece, seam_ref.seam, seam_ref.length_mm as i64
            ));
        }
        for repair in &self.repairs {
            lines.push(format!("  repair: {repair}"));
        }
        lines
    }
}

impl PatternPiece {
    /// Flattened outline area in square millimetres (helper used by review output).
    pub fn flattened_area_mm2(&self) -> f64 {
        let poly = self.outline.flatten(0.5);
        crate::geom2d::polygon_area(&poly)
    }
}
