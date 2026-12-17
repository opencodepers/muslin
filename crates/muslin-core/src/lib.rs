//! Muslin core: pattern data model, cloth meshing, particle cloth solver, avatar collision,
//! pattern editing, and exporters.
//!
//! The core has no GPU dependency. It is used by the `muslin` CLI, the built-in MCP server,
//! the headless renderer, and the desktop editor.

pub mod avatar;
pub mod edit;
pub mod error;
pub mod export;
pub mod geom2d;
pub mod math;
pub mod mesh;
pub mod pattern;
pub mod sim;
pub mod templates;

pub use avatar::{mannequin, BodyPrimitive};
pub use edit::{
    add_internal_line, add_point, add_seam, add_sewing, remove_internal_line, remove_point,
    remove_seam, rename_piece, set_outline_point, set_segment_kind, upsert_piece, PointField,
    SegmentKind,
};
pub use error::{MuslinError, Result};
pub use math::{Vec2, Vec3};
pub use mesh::{build_topology, ClothTopology, MeshConfig, PieceRegion, SewingMeshReport};
pub use pattern::{
    BezierPath, InternalLine, InternalLineKind, PathSegment, Pattern, PatternPiece, PatternSummary,
    PinGroup, PinTarget, SeamLine, SeamRef, SegmentGeometry, SewingRelation, SCHEMA_VERSION,
};
pub use sim::{
    simulate, simulate_with_frames, ResultPieceRegion, SimConfig, SimulationFrame,
    SimulationResult, SimulationSummary, RESULT_SCHEMA_VERSION,
};
pub use templates::{create_pattern, TemplateKind};

/// Version of the Muslin workspace that built this crate.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
