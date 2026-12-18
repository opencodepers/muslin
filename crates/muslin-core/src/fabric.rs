//! Calibrated-style fabric presets.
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
}

/// The solver parameters of one fabric preset.
#[derive(Clone, Copy, Debug, PartialEq)]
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

impl FabricKind {
    /// All presets in display order.
    pub const ALL: [FabricKind; 8] = [
        FabricKind::CottonPoplin,
        FabricKind::Denim,
        FabricKind::Silk,
        FabricKind::KnitJersey,
        FabricKind::Wool,
        FabricKind::Leather,
        FabricKind::Organza,
        FabricKind::Neoprene,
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
        }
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
            other => Err(MuslinError::InvalidPattern(format!(
                "unknown fabric '{other}' (expected cotton_poplin, denim, silk, knit_jersey, wool, leather, organza, or neoprene)"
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
        }
        assert_eq!(FabricKind::ALL.len(), 8);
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
    }
}
