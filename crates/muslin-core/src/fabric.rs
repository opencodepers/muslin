//! Built-in fabric preset library with search, calibrated-style solver parameters, and PBR
//! material factors.
//!
//! Values are practical starting points for the PBD solver. Density and thickness are typical
//! commercial ranges; stiffness, friction, and drag values are tuned by eye against the
//! reference scenes in this repository. They are not laboratory measurements. See
//! `docs/FABRIC.md` for the full table and the measured/tuned column.

use crate::error::{MuslinError, Result};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Built-in fabric presets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FabricKind {
    /// Light woven shirting.
    #[default]
    CottonPoplin,
    /// Heavy twill.
    Denim,
    /// Light, low-bend woven.
    Silk,
    /// Stretchy single knit.
    KnitJersey,
    /// Medium-weight woven wool.
    Wool,
    /// Heavy, stiff, high-friction material.
    Leather,
    /// Very light, crisp, low-density woven.
    Organza,
    /// Thick synthetic rubber sheet.
    Neoprene,
    /// Crisp medium-light woven flax.
    Linen,
    /// Very light, airy sheer woven.
    Chiffon,
    /// Smooth, low-roughness satin weave.
    Satin,
    /// Medium-weight textured crepe.
    Crepe,
    /// Soft brushed woven flannel.
    Flannel,
    /// Heavy ribbed corduroy.
    Corduroy,
    /// Heavy, stiff plain-weave canvas.
    Canvas,
    /// Heavy coarse wool tweed.
    Tweed,
    /// Dense pile velvet with deep drape.
    Velvet,
    /// Light synthetic woven nylon.
    Nylon,
    /// Thick, soft, stretchy fleece.
    Fleece,
    /// Stiff open-weave tulle mesh.
    Tulle,
}

/// The solver parameters of one fabric preset.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FabricParams {
    /// Areal density in grams per square metre.
    pub density_g_m2: f64,
    /// Cloth thickness in millimetres (used for collision separation).
    pub thickness_mm: f64,
    /// Stretch projection stiffness in [0, 1].
    pub stretch_stiffness: f64,
    /// Bend projection stiffness in [0, 1].
    pub bend_stiffness: f64,
    /// Extra shear stiffness on bias-oriented edges in [0, 1].
    pub shear_stiffness: f64,
    /// Ground and body contact friction in [0, 1].
    pub friction: f64,
    /// Linear air drag in 1/s.
    pub drag_per_s: f64,
}

/// One searchable row in the built-in fabric library.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FabricPresetInfo {
    /// Preset identifier.
    pub kind: FabricKind,
    /// Preset identifier string (`snake_case`).
    pub id: &'static str,
    /// Display name.
    pub name: &'static str,
    /// Library category.
    pub category: &'static str,
    /// One-line description shown in the library and search results.
    pub description: &'static str,
    /// Search tags.
    pub tags: &'static [&'static str],
    /// Solver values.
    pub params: FabricParams,
    /// Exported PBR material factors.
    pub material: FabricMaterial,
}

impl FabricKind {
    /// All presets in display order.
    pub const ALL: [FabricKind; 20] = [
        FabricKind::CottonPoplin,
        FabricKind::Denim,
        FabricKind::Silk,
        FabricKind::KnitJersey,
        FabricKind::Wool,
        FabricKind::Leather,
        FabricKind::Organza,
        FabricKind::Neoprene,
        FabricKind::Linen,
        FabricKind::Chiffon,
        FabricKind::Satin,
        FabricKind::Crepe,
        FabricKind::Flannel,
        FabricKind::Corduroy,
        FabricKind::Canvas,
        FabricKind::Tweed,
        FabricKind::Velvet,
        FabricKind::Nylon,
        FabricKind::Fleece,
        FabricKind::Tulle,
    ];

    /// Stable lowercase identifier used in files, CLI, and MCP.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CottonPoplin => "cotton_poplin",
            Self::Denim => "denim",
            Self::Silk => "silk",
            Self::KnitJersey => "knit_jersey",
            Self::Wool => "wool",
            Self::Leather => "leather",
            Self::Organza => "organza",
            Self::Neoprene => "neoprene",
            Self::Linen => "linen",
            Self::Chiffon => "chiffon",
            Self::Satin => "satin",
            Self::Crepe => "crepe",
            Self::Flannel => "flannel",
            Self::Corduroy => "corduroy",
            Self::Canvas => "canvas",
            Self::Tweed => "tweed",
            Self::Velvet => "velvet",
            Self::Nylon => "nylon",
            Self::Fleece => "fleece",
            Self::Tulle => "tulle",
        }
    }

    /// Human-readable preset name.
    pub fn label(self) -> &'static str {
        match self {
            Self::CottonPoplin => "Cotton poplin",
            Self::Denim => "Denim",
            Self::Silk => "Silk",
            Self::KnitJersey => "Knit jersey",
            Self::Wool => "Wool",
            Self::Leather => "Leather",
            Self::Organza => "Organza",
            Self::Neoprene => "Neoprene",
            Self::Linen => "Linen",
            Self::Chiffon => "Chiffon",
            Self::Satin => "Satin",
            Self::Crepe => "Crepe",
            Self::Flannel => "Flannel",
            Self::Corduroy => "Corduroy",
            Self::Canvas => "Canvas",
            Self::Tweed => "Tweed",
            Self::Velvet => "Velvet",
            Self::Nylon => "Nylon",
            Self::Fleece => "Fleece",
            Self::Tulle => "Tulle",
        }
    }

    /// Library category shown in search results and the editor library.
    pub fn category(self) -> &'static str {
        match self {
            Self::CottonPoplin | Self::Linen | Self::Crepe => "Woven basics",
            Self::Denim | Self::Corduroy | Self::Canvas | Self::Tweed => "Heavy woven",
            Self::Silk | Self::Satin | Self::Chiffon | Self::Organza | Self::Tulle => {
                "Sheer and drape"
            }
            Self::KnitJersey | Self::Fleece => "Knit",
            Self::Wool | Self::Flannel | Self::Velvet => "Wool and pile",
            Self::Leather | Self::Neoprene => "Coated and rubber",
            Self::Nylon => "Synthetic",
        }
    }

    /// One-line description of how the fabric behaves in the solver.
    pub fn description(self) -> &'static str {
        match self {
            Self::CottonPoplin => "Crisp shirting weave with light bend and medium friction.",
            Self::Denim => "Heavy twill with high bend, shear, and friction.",
            Self::Silk => "Light low-bend woven with a soft sheen and low friction.",
            Self::KnitJersey => "Stretchy single knit that stretches before it bends.",
            Self::Wool => "Medium-weight woven wool with firm bend and warmth.",
            Self::Leather => "Heavy stiff sheet with the highest friction and bend.",
            Self::Organza => "Very light crisp sheer with strong shear and low density.",
            Self::Neoprene => "Thick rubber sheet with high friction and thickness.",
            Self::Linen => "Crisp medium-light flax weave with modest bend.",
            Self::Chiffon => "Very light airy sheer that floats and folds easily.",
            Self::Satin => "Smooth low-roughness weave with fluid drape.",
            Self::Crepe => "Textured medium-weight weave with a dry hand.",
            Self::Flannel => "Soft brushed plain weave with a warm fuzzy surface.",
            Self::Corduroy => "Heavy ribbed pile weave with stiff drape.",
            Self::Canvas => "Heavy stiff plain weave with very high bend.",
            Self::Tweed => "Coarse heavyweight wool with a rough surface.",
            Self::Velvet => "Dense pile with deep drape and a soft nap.",
            Self::Nylon => "Light smooth synthetic weave with a technical hand.",
            Self::Fleece => "Thick soft knit pile with stretch and low friction.",
            Self::Tulle => "Stiff open mesh with strong shear and low weight.",
        }
    }

    /// Search keywords for the preset.
    pub fn tags(self) -> &'static [&'static str] {
        match self {
            Self::CottonPoplin => &["shirt", "shirting", "poplin", "cotton", "light", "woven"],
            Self::Denim => &["jeans", "twill", "heavy", "indigo", "woven", "workwear"],
            Self::Silk => &["drape", "smooth", "luxury", "light", "shiny", "woven"],
            Self::KnitJersey => &["t-shirt", "tee", "stretch", "jersey", "knit", "casual"],
            Self::Wool => &["winter", "suit", "coat", "woven", "warm"],
            Self::Leather => &["jacket", "stiff", "heavy", "skin", "coated"],
            Self::Organza => &["sheer", "crisp", "light", "transparent", "woven"],
            Self::Neoprene => &["technical", "rubber", "thick", "stiff", "coated"],
            Self::Linen => &[
                "summer",
                "flax",
                "shirt",
                "shirting",
                "breathable",
                "light",
                "woven",
            ],
            Self::Chiffon => &["sheer", "airy", "light", "transparent", "drape"],
            Self::Satin => &["smooth", "shiny", "drape", "evening", "silk-like", "woven"],
            Self::Crepe => &["textured", "dress", "drape", "medium", "woven"],
            Self::Flannel => &["brushed", "soft", "warm", "shirt", "winter", "woven"],
            Self::Corduroy => &["ribbed", "pile", "trousers", "heavy", "winter"],
            Self::Canvas => &["heavy", "stiff", "workwear", "tote", "plain", "woven"],
            Self::Tweed => &["wool", "coarse", "jacket", "winter", "heavy", "woven"],
            Self::Velvet => &["pile", "nap", "evening", "heavy", "drape", "soft"],
            Self::Nylon => &[
                "synthetic",
                "technical",
                "light",
                "smooth",
                "jacket",
                "woven",
            ],
            Self::Fleece => &["soft", "warm", "thick", "stretch", "synthetic", "knit"],
            Self::Tulle => &["sheer", "mesh", "stiff", "bridal", "light", "transparent"],
        }
    }

    /// Full searchable row for this preset.
    pub fn info(self) -> FabricPresetInfo {
        FabricPresetInfo {
            kind: self,
            id: self.as_str(),
            name: self.label(),
            category: self.category(),
            description: self.description(),
            tags: self.tags(),
            params: self.params(),
            material: self.material(),
        }
    }

    /// True when every whitespace-separated word in `query` matches the name, category,
    /// description, tags, or identifier. An empty query matches every preset.
    pub fn matches_query(self, query: &str) -> bool {
        let query = query.trim().to_ascii_lowercase();
        if query.is_empty() {
            return true;
        }
        let mut haystack = format!(
            "{} {} {} {} {}",
            self.as_str().replace('_', " "),
            self.label(),
            self.category(),
            self.description(),
            self.tags().join(" ")
        )
        .to_ascii_lowercase();
        haystack.push(' ');
        haystack.push_str(&self.label().to_ascii_lowercase());
        query.split_whitespace().all(|word| haystack.contains(word))
    }

    /// Solver values for this preset.
    pub fn params(self) -> FabricParams {
        match self {
            Self::CottonPoplin => FabricParams {
                density_g_m2: 150.0,
                thickness_mm: 0.25,
                stretch_stiffness: 1.0,
                bend_stiffness: 0.15,
                shear_stiffness: 0.35,
                friction: 0.35,
                drag_per_s: 0.8,
            },
            Self::Denim => FabricParams {
                density_g_m2: 380.0,
                thickness_mm: 0.85,
                stretch_stiffness: 0.98,
                bend_stiffness: 0.72,
                shear_stiffness: 0.80,
                friction: 0.55,
                drag_per_s: 0.6,
            },
            Self::Silk => FabricParams {
                density_g_m2: 65.0,
                thickness_mm: 0.12,
                stretch_stiffness: 0.88,
                bend_stiffness: 0.04,
                shear_stiffness: 0.22,
                friction: 0.18,
                drag_per_s: 1.0,
            },
            Self::KnitJersey => FabricParams {
                density_g_m2: 180.0,
                thickness_mm: 0.45,
                stretch_stiffness: 0.62,
                bend_stiffness: 0.06,
                shear_stiffness: 0.18,
                friction: 0.42,
                drag_per_s: 0.8,
            },
            Self::Wool => FabricParams {
                density_g_m2: 300.0,
                thickness_mm: 0.70,
                stretch_stiffness: 0.92,
                bend_stiffness: 0.42,
                shear_stiffness: 0.50,
                friction: 0.50,
                drag_per_s: 0.7,
            },
            Self::Leather => FabricParams {
                density_g_m2: 650.0,
                thickness_mm: 1.10,
                stretch_stiffness: 0.96,
                bend_stiffness: 0.85,
                shear_stiffness: 0.80,
                friction: 0.60,
                drag_per_s: 0.5,
            },
            Self::Organza => FabricParams {
                density_g_m2: 35.0,
                thickness_mm: 0.08,
                stretch_stiffness: 0.90,
                bend_stiffness: 0.12,
                shear_stiffness: 0.70,
                friction: 0.25,
                drag_per_s: 1.1,
            },
            Self::Neoprene => FabricParams {
                density_g_m2: 420.0,
                thickness_mm: 2.00,
                stretch_stiffness: 0.82,
                bend_stiffness: 0.60,
                shear_stiffness: 0.65,
                friction: 0.65,
                drag_per_s: 0.6,
            },
            Self::Linen => FabricParams {
                density_g_m2: 170.0,
                thickness_mm: 0.35,
                stretch_stiffness: 0.97,
                bend_stiffness: 0.28,
                shear_stiffness: 0.42,
                friction: 0.40,
                drag_per_s: 0.8,
            },
            Self::Chiffon => FabricParams {
                density_g_m2: 30.0,
                thickness_mm: 0.08,
                stretch_stiffness: 0.86,
                bend_stiffness: 0.03,
                shear_stiffness: 0.16,
                friction: 0.15,
                drag_per_s: 1.15,
            },
            Self::Satin => FabricParams {
                density_g_m2: 110.0,
                thickness_mm: 0.18,
                stretch_stiffness: 0.90,
                bend_stiffness: 0.05,
                shear_stiffness: 0.25,
                friction: 0.22,
                drag_per_s: 0.9,
            },
            Self::Crepe => FabricParams {
                density_g_m2: 130.0,
                thickness_mm: 0.30,
                stretch_stiffness: 0.93,
                bend_stiffness: 0.10,
                shear_stiffness: 0.30,
                friction: 0.32,
                drag_per_s: 0.85,
            },
            Self::Flannel => FabricParams {
                density_g_m2: 260.0,
                thickness_mm: 0.60,
                stretch_stiffness: 0.90,
                bend_stiffness: 0.30,
                shear_stiffness: 0.38,
                friction: 0.48,
                drag_per_s: 0.7,
            },
            Self::Corduroy => FabricParams {
                density_g_m2: 340.0,
                thickness_mm: 0.80,
                stretch_stiffness: 0.95,
                bend_stiffness: 0.55,
                shear_stiffness: 0.60,
                friction: 0.52,
                drag_per_s: 0.65,
            },
            Self::Canvas => FabricParams {
                density_g_m2: 400.0,
                thickness_mm: 0.90,
                stretch_stiffness: 0.99,
                bend_stiffness: 0.70,
                shear_stiffness: 0.75,
                friction: 0.58,
                drag_per_s: 0.6,
            },
            Self::Tweed => FabricParams {
                density_g_m2: 360.0,
                thickness_mm: 0.85,
                stretch_stiffness: 0.94,
                bend_stiffness: 0.55,
                shear_stiffness: 0.58,
                friction: 0.52,
                drag_per_s: 0.65,
            },
            Self::Velvet => FabricParams {
                density_g_m2: 320.0,
                thickness_mm: 0.90,
                stretch_stiffness: 0.93,
                bend_stiffness: 0.18,
                shear_stiffness: 0.35,
                friction: 0.45,
                drag_per_s: 0.8,
            },
            Self::Nylon => FabricParams {
                density_g_m2: 70.0,
                thickness_mm: 0.15,
                stretch_stiffness: 0.94,
                bend_stiffness: 0.08,
                shear_stiffness: 0.28,
                friction: 0.28,
                drag_per_s: 0.9,
            },
            Self::Fleece => FabricParams {
                density_g_m2: 280.0,
                thickness_mm: 1.60,
                stretch_stiffness: 0.70,
                bend_stiffness: 0.12,
                shear_stiffness: 0.22,
                friction: 0.55,
                drag_per_s: 0.7,
            },
            Self::Tulle => FabricParams {
                density_g_m2: 25.0,
                thickness_mm: 0.10,
                stretch_stiffness: 0.88,
                bend_stiffness: 0.22,
                shear_stiffness: 0.55,
                friction: 0.20,
                drag_per_s: 1.1,
            },
        }
    }
}

/// PBR material factors exported for a fabric (glTF/GLB and FBX).
///
/// These are artist-facing factors tuned to match the 3D studio material previews, not measured
/// BRDF values. `metallic` is always 0 because these are dielectric fabrics. `sheen_color` and
/// `sheen_roughness` map to glTF `KHR_materials_sheen`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FabricMaterial {
    /// Stable material name, `fabric_<kind>`.
    pub name: String,
    /// Linear base colour RGB.
    pub base_color: [f32; 3],
    /// Roughness in [0, 1].
    pub roughness: f32,
    /// Metallic factor (0 for all fabrics).
    pub metallic: f32,
    /// Sheen colour RGB for `KHR_materials_sheen`.
    pub sheen_color: [f32; 3],
    /// Sheen roughness in [0, 1].
    pub sheen_roughness: f32,
}

impl FabricKind {
    /// Exported PBR material factors for this fabric.
    pub fn material(self) -> FabricMaterial {
        let (base_color, roughness, sheen_color, sheen_roughness) = match self {
            Self::CottonPoplin => ([0.87, 0.82, 0.74], 0.82, [0.55, 0.50, 0.42], 0.55),
            Self::Denim => ([0.19, 0.29, 0.43], 0.88, [0.35, 0.45, 0.60], 0.70),
            Self::Silk => ([0.72, 0.30, 0.36], 0.35, [0.95, 0.60, 0.62], 0.25),
            Self::KnitJersey => ([0.56, 0.50, 0.45], 0.92, [0.70, 0.64, 0.58], 0.65),
            Self::Wool => ([0.42, 0.35, 0.30], 0.95, [0.55, 0.48, 0.40], 0.80),
            Self::Leather => ([0.23, 0.16, 0.12], 0.48, [0.32, 0.25, 0.20], 0.45),
            Self::Organza => ([0.92, 0.88, 0.92], 0.55, [1.00, 0.95, 1.00], 0.35),
            Self::Neoprene => ([0.12, 0.13, 0.15], 0.78, [0.18, 0.19, 0.22], 0.60),
            Self::Linen => ([0.80, 0.76, 0.68], 0.80, [0.78, 0.74, 0.66], 0.55),
            Self::Chiffon => ([0.93, 0.88, 0.86], 0.45, [1.00, 0.96, 0.94], 0.30),
            Self::Satin => ([0.70, 0.16, 0.32], 0.22, [1.00, 0.55, 0.68], 0.20),
            Self::Crepe => ([0.28, 0.33, 0.42], 0.72, [0.45, 0.50, 0.58], 0.50),
            Self::Flannel => ([0.55, 0.24, 0.22], 0.94, [0.70, 0.42, 0.40], 0.80),
            Self::Corduroy => ([0.45, 0.30, 0.18], 0.88, [0.58, 0.44, 0.32], 0.70),
            Self::Canvas => ([0.72, 0.66, 0.50], 0.92, [0.80, 0.75, 0.60], 0.75),
            Self::Tweed => ([0.42, 0.38, 0.30], 0.95, [0.56, 0.52, 0.44], 0.80),
            Self::Velvet => ([0.20, 0.10, 0.24], 0.74, [0.42, 0.28, 0.48], 0.40),
            Self::Nylon => ([0.16, 0.22, 0.28], 0.42, [0.45, 0.52, 0.60], 0.30),
            Self::Fleece => ([0.66, 0.62, 0.58], 0.96, [0.78, 0.74, 0.70], 0.75),
            Self::Tulle => ([0.90, 0.86, 0.92], 0.42, [1.00, 0.96, 1.00], 0.30),
        };
        FabricMaterial {
            name: format!("fabric_{}", self.as_str()),
            base_color,
            roughness,
            metallic: 0.0,
            sheen_color,
            sheen_roughness,
        }
    }
}

/// Search the built-in fabric preset library. Every word in `query` must match the preset
/// name, category, description, tags, or identifier. An empty query returns every preset in
/// display order.
pub fn search_fabrics(query: &str) -> Vec<FabricPresetInfo> {
    FabricKind::ALL
        .iter()
        .filter(|kind| kind.matches_query(query))
        .map(|kind| kind.info())
        .collect()
}

impl fmt::Display for FabricKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for FabricKind {
    type Err = MuslinError;

    fn from_str(value: &str) -> Result<Self> {
        let normalised = value.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        match normalised.as_str() {
            "cotton_poplin" | "cotton" | "poplin" => Ok(Self::CottonPoplin),
            "denim" => Ok(Self::Denim),
            "silk" => Ok(Self::Silk),
            "knit_jersey" | "jersey" | "knit" => Ok(Self::KnitJersey),
            "wool" => Ok(Self::Wool),
            "leather" => Ok(Self::Leather),
            "organza" => Ok(Self::Organza),
            "neoprene" => Ok(Self::Neoprene),
            "linen" | "flax" => Ok(Self::Linen),
            "chiffon" => Ok(Self::Chiffon),
            "satin" => Ok(Self::Satin),
            "crepe" | "crêpe" => Ok(Self::Crepe),
            "flannel" => Ok(Self::Flannel),
            "corduroy" => Ok(Self::Corduroy),
            "canvas" => Ok(Self::Canvas),
            "tweed" => Ok(Self::Tweed),
            "velvet" => Ok(Self::Velvet),
            "nylon" => Ok(Self::Nylon),
            "fleece" => Ok(Self::Fleece),
            "tulle" => Ok(Self::Tulle),
            other => Err(MuslinError::InvalidPattern(format!(
                "unknown fabric '{other}' (expected one of: {})",
                FabricKind::ALL
                    .iter()
                    .map(|kind| kind.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn presets_parse_display_and_round_trip() {
        let mut ids = BTreeSet::new();
        for kind in FabricKind::ALL {
            assert!(ids.insert(kind.as_str()));
            assert_eq!(kind.as_str().parse::<FabricKind>().unwrap(), kind);
            let json = serde_json::to_string(&kind).unwrap();
            assert_eq!(json, format!("\"{}\"", kind.as_str()));
            let back: FabricKind = serde_json::from_str(&json).unwrap();
            assert_eq!(back, kind);
            let params = kind.params();
            assert!(params.density_g_m2 > 0.0);
            assert!(params.thickness_mm > 0.0);
            assert!((0.0..=1.0).contains(&params.stretch_stiffness));
            assert!((0.0..=1.0).contains(&params.bend_stiffness));
            assert!((0.0..=1.0).contains(&params.shear_stiffness));
            assert!((0.0..=1.0).contains(&params.friction));
            assert!(!kind.category().is_empty());
            assert!(!kind.description().is_empty());
            assert!(!kind.tags().is_empty());
            assert!(kind.material().name.starts_with("fabric_"));
        }
        assert_eq!(FabricKind::ALL.len(), 20);
        assert!("bulletproof".parse::<FabricKind>().is_err());
    }

    #[test]
    fn presets_are_physically_ordered() {
        let silk = FabricKind::Silk.params();
        let leather = FabricKind::Leather.params();
        let organza = FabricKind::Organza.params();
        let jersey = FabricKind::KnitJersey.params();
        assert!(silk.density_g_m2 < leather.density_g_m2);
        assert!(silk.bend_stiffness < leather.bend_stiffness);
        assert!(organza.density_g_m2 < silk.density_g_m2);
        assert!(jersey.stretch_stiffness < silk.stretch_stiffness);
        assert!(leather.friction > silk.friction);
        assert!(
            FabricKind::Canvas.params().bend_stiffness
                > FabricKind::Chiffon.params().bend_stiffness
        );
        assert!(
            FabricKind::Tulle.params().shear_stiffness
                > FabricKind::Chiffon.params().shear_stiffness
        );
    }

    #[test]
    fn search_matches_names_categories_tags_and_words() {
        assert_eq!(search_fabrics("").len(), FabricKind::ALL.len());
        assert_eq!(search_fabrics("   ").len(), FabricKind::ALL.len());
        let denim = search_fabrics("denim");
        assert_eq!(denim.len(), 1);
        assert_eq!(denim[0].kind, FabricKind::Denim);
        assert!(search_fabrics("sheer")
            .iter()
            .any(|row| row.kind == FabricKind::Chiffon));
        assert!(search_fabrics("sheer")
            .iter()
            .any(|row| row.kind == FabricKind::Tulle));
        assert!(search_fabrics("wool winter")
            .iter()
            .any(|row| row.kind == FabricKind::Tweed));
        assert!(search_fabrics("heavy woven")
            .iter()
            .any(|row| row.kind == FabricKind::Canvas));
        assert!(search_fabrics("shirting")
            .iter()
            .any(|row| row.kind == FabricKind::Linen));
        assert!(search_fabrics("zzz-nothing").is_empty());
        let heavy = search_fabrics("HEAVY");
        assert!(heavy.len() >= 4);
        for row in &heavy {
            assert!(row.params.density_g_m2 > 0.0);
            assert!(!row.id.is_empty());
        }
    }
}
