//! Muslin core: pattern data model, cloth meshing, particle cloth solver, avatar collision,
//! pattern editing, and exporters.
//!
//! The core has no GPU dependency. It is used by the `muslin` CLI, the built-in MCP server,
//! the headless renderer, and the desktop editor.

pub mod avatar;
pub mod design;
pub mod edit;
pub mod error;
pub mod export;
pub mod fabric;
pub mod fit;
pub mod geom2d;
pub mod gltf;
pub mod math;
pub mod mesh;
pub mod patch;
pub mod pattern;
pub mod pipeline;
pub mod regression;
pub mod retopo;
pub mod sewing;
pub mod sim;
pub mod sketch;
pub mod templates;

pub use avatar::{
    inflated_mannequin, inflated_mannequin_custom, inflated_mannequin_for, mannequin,
    mannequin_custom, mannequin_for, mannequin_from_spec, AvatarMeasurements, AvatarSpec, BodyPose,
    BodyPrimitive, BodySize, PoseBlend,
};
pub use design::{
    build_from_spec, parse_prompt, BuiltDesign, Collar, DesignDraft, DesignSource,
    DesignUnderstanding, Fit as GarmentFit, GarmentLength, GarmentSpec, GarmentType, Neckline,
    SleeveLength, UnderstandingField,
};
pub use edit::{
    add_internal_line, add_pleat, add_point, add_seam, add_sewing, add_tack, remove_internal_line,
    remove_piece, remove_pleat, remove_point, remove_seam, remove_tack, rename_piece,
    set_outline_point, set_piece_layer, set_pleat, set_segment_kind, set_tack, upsert_piece,
    PointField, SegmentKind,
};
pub use error::{MuslinError, Result};
pub use export::{
    export_animation_cache, export_animation_cache_json, export_obj_frame_string,
    write_animation_cache, write_obj_frames, AnimationCache,
};
pub use fabric::{FabricKind, FabricParams};
pub use fit::{critique, fit_lines, FitMetrics};
pub use gltf::{export_glb_bytes, export_gltf_string, write_glb, write_gltf, GltfOptions};
pub use math::{Vec2, Vec3};
pub use mesh::{
    build_topology, ClothTopology, MeshConfig, PieceRegion, SeamParticleChain, SewingMeshReport,
    TackPair, TackTargetPair,
};
pub use patch::{repair_and_validate, ValidationReport};
pub use pattern::{
    BezierPath, InternalLine, InternalLineKind, PathSegment, Pattern, PatternPiece, PatternSummary,
    PinGroup, PinTarget, Pleat, SeamLine, SeamRef, SegmentGeometry, SewingRelation, Tack,
    TackTarget, SCHEMA_VERSION, UNITS_MM,
};
pub use pipeline::{
    run_pipeline, DesignFlowOptions, DesignFlowResult, FitAdjustment, FitIteration, FitReport,
    FitSimConfig,
};
pub use regression::{
    load_scene, result_hash, run_regression_dir, scene_config, RegressionReport, RegressionScene,
    RegressionSceneResult, REGRESSION_SCHEMA_VERSION,
};
pub use retopo::{retopo_obj_string, retopologize, write_retopo_obj, RetopoMesh};
pub use sewing::{
    apply_sewing_plan, propose_sewing, propose_sewing_with_tolerance, seam_length_report,
    LengthMismatch, SeamLengthReport, SewingPlan, SewingProposal, UnpairedSeam,
};
pub use sim::{
    simulate, simulate_with_frames, PressureMode, ResultPieceRegion, ResultSeamLine, ResultTack,
    ResultTackTarget, SimConfig, SimulationFrame, SimulationResult, SimulationSummary, SolverKind,
    RESULT_SCHEMA_VERSION,
};
pub use sketch::{sketch_from_png, sketch_from_svg, sketch_to_draft, SketchOptions, SketchTrace};
pub use templates::{create_pattern, TemplateKind};

/// Version of the Muslin workspace that built this crate.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
