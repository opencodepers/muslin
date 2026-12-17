//! Muslin core: pattern data model, cloth meshing, particle cloth solver, and exporters.
//!
//! The core has no GPU dependency. It is used by the `muslin` CLI, the built-in MCP server,
//! and (in later releases) the desktop UI.

pub mod error;
pub mod export;
pub mod geom2d;
pub mod math;
pub mod mesh;
pub mod pattern;
pub mod sim;
pub mod templates;

pub use error::{MuslinError, Result};
pub use math::{Vec2, Vec3};
pub use mesh::{build_topology, ClothTopology, MeshConfig, PieceRegion, SewingMeshReport};
pub use pattern::{
    BezierPath, InternalLine, InternalLineKind, PathSegment, Pattern, PatternPiece, PatternSummary,
    PinGroup, PinTarget, SeamLine, SeamRef, SegmentGeometry, SewingRelation, SCHEMA_VERSION,
};
pub use sim::{simulate, SimConfig, SimulationResult, SimulationSummary, RESULT_SCHEMA_VERSION};
pub use templates::{create_pattern, TemplateKind};

/// Version of the Muslin workspace that built this crate.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
