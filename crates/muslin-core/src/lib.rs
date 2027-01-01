//! Muslin core: pattern data model, cloth meshing, particle cloth solver, avatar collision,
//! pattern editing, and exporters.
//!
//! The core has no GPU dependency. It is used by the `muslin` CLI, the built-in MCP server,
//! the headless renderer, and the desktop editor.

pub mod avatar;
pub mod bench;
pub mod blocks;
pub mod body;
pub mod collision;
pub mod decimate;
pub mod design;
pub mod edge_loops;
pub mod edit;
pub mod error;
pub mod export;
pub mod fabric;
pub mod fbx;
pub mod fbx_binary;
pub mod fit;
pub mod generate;
pub mod geom2d;
pub mod gltf;
pub mod grading;
pub mod library;
pub mod markings;
pub mod math;
pub mod mesh;
pub mod meshio;
pub mod motion;
pub mod patch;
pub mod pattern;
pub mod pattern_export;
pub mod pattern_import;
pub mod pipeline;
pub mod regression;
pub mod retopo;
pub mod rig;
pub mod sewing;
pub mod share_link;
pub mod sim;
pub mod sketch;
pub mod templates;
pub mod texture;
pub mod trims;
pub mod uv;
pub mod uv_edit;
pub mod validation;

pub use avatar::{
    avatar_mesh_from_positions, body_motion_phase, imported_avatar_mesh, inflated_mannequin,
    inflated_mannequin_custom, inflated_mannequin_for, mannequin, mannequin_custom, mannequin_for,
    mannequin_from_spec, mannequin_mesh, mannequin_mesh_animated, mannequin_mesh_custom,
    AvatarMeasurements, AvatarMesh, AvatarSpec, BodyMotion, BodyPose, BodyPrimitive, BodySize,
    PoseBlend,
};
pub use bench::{
    benchmark_scenes, machine_info, run_benchmark_scenes, run_benchmarks, BenchmarkMachine,
    BenchmarkReport, BenchmarkScene, BenchmarkSceneResult,
};
pub use blocks::{
    block_measurements, block_pieces, get_block, insert_block, list_blocks, sew_block,
    translate_piece, unsew_block, BlockInfo, BlockKind, BlockMeasurements, BlockSize,
};
pub use body::{
    import_avatar_gltf_bytes, import_avatar_obj_str, load_avatar_file, load_avatar_file_with_clip,
    AvatarAnimation, AvatarChannel, AvatarCollider, AvatarInterpolation, AvatarNode, AvatarPath,
    AvatarSkin, ImportedAvatar, DEFAULT_AVATAR_HEIGHT_M,
};
pub use collision::{
    collision_overlay, collision_overlay_from_ranges, collision_overlay_vec3, CollisionContact,
    CollisionOverlay, MAX_OVERLAY_CONTACTS,
};
pub use decimate::{
    process_manual_layout, process_mesh, MeshProcessOptions, MeshProcessReport, MeshStats,
    ProcessedMesh, RemeshMode,
};
pub use design::{
    build_from_spec, parse_prompt, BuiltDesign, Collar, DesignDraft, DesignSource,
    DesignUnderstanding, Fit as GarmentFit, GarmentLength, GarmentSpec, GarmentType, Neckline,
    SleeveLength, UnderstandingField,
};
pub use edge_loops::{
    curvature_field, field_aligned_retopology, quad_loop_stats, retopologize_field_aligned,
    surface_distance_stats, FieldRetopoOptions,
};
pub use edit::{
    add_blank_piece, add_buttonhole, add_dart, add_internal_line, add_pin, add_pleat, add_point,
    add_seam, add_sewing, add_tack, add_trim, delete_selection, duplicate_piece, fasten_button,
    grade_set, mirror_piece, move_dart, move_pleat, remove_buttonhole, remove_dart,
    remove_internal_line, remove_piece, remove_pin, remove_pleat, remove_point, remove_seam,
    remove_sewing, remove_tack, remove_trim, rename_piece, resize_dart, resize_pleat, rotate_dart,
    selection_item_anchor, set_dart_intake, set_outline_point, set_piece_layer, set_pin_release,
    set_pleat, set_pleat_fold, set_pleat_spacing, set_segment_kind, set_sewing_stage,
    set_sewing_timing, set_tack, set_tack_edge_target, set_tack_release, set_trim, set_zipper_open,
    sew_seams, tack_target_polyline, transfer_dart, transform_selection, unsew_seams, update_dart,
    upsert_piece, PointField, SegmentKind, SelectionItem, SelectionTransform,
};
pub use error::{MuslinError, Result};
pub use export::{
    export_animation_cache, export_animation_cache_json, export_diagnostics,
    export_fbx_binary_with_options, export_fbx_with_options, export_fbx_with_texture,
    export_obj_frame_string, export_obj_frame_with_options, export_obj_string,
    export_obj_with_options, export_obj_with_texture, render_preview_svg, write_animation_cache,
    write_fbx_binary_with_options, write_fbx_with_options, write_obj, write_obj_frames,
    write_obj_with_options, write_obj_with_texture, write_preview_svg, AnimationCache,
    ExportDiagnostics, MeshState, ObjOptions, PreviewOptions, TexturedObj, UvLayoutSummary,
};
pub use fabric::{search_fabrics, FabricKind, FabricMaterial, FabricParams, FabricPresetInfo};
pub use fbx::{export_fbx_string, import_fbx_string, write_fbx_document};
pub use fbx_binary::{
    export_fbx_binary_rig, import_fbx_auto, import_fbx_binary, write_fbx_binary_document, FbxImport,
};
pub use fit::{critique, fit_lines, FitMetrics};
pub use generate::{
    generate_from_draft, generate_from_prompt, generate_from_sketch, generate_from_spec,
    GenerateOptions, GeneratedDesign, WorkflowMetric, WorkflowStep,
};
pub use gltf::{
    export_glb_bytes, export_glb_bytes_with_texture, export_gltf_string,
    export_gltf_string_with_texture, write_glb, write_glb_with_texture, write_gltf,
    write_gltf_with_texture, GltfOptions,
};
pub use grading::{
    grade_in_place, grade_nest, grade_pattern, grading_rule, grading_rules, measurement_table,
    measurements_for, GradeMeasurements, GradeSize, GradingRule, SizeMeasurementRow,
};
pub use library::{
    default_library_dir, list_library, load_from_library, remove_from_library,
    resolve_library_path, save_to_library, slugify, LibraryEntry, LIBRARY_ENV,
};
pub use markings::{
    add_notch, effective_allowances, markings_summary, notch_geometries, notch_geometry,
    offset_piece_outline, piece_allowance, remove_notch, segment_allowance,
    set_edge_seam_allowance, set_notch, set_piece_seam_allowance, validate_markings,
    MarkingsSummary, NotchGeometry, OffsetOutline,
};
pub use math::{Vec2, Vec3};
pub use mesh::{
    build_topology, BuiltTrim, BuiltTrimBody, BuiltTrimTooth, ClothTopology, MeshConfig,
    PieceRegion, SeamParticleChain, SewingMeshReport, TackPair, TackTargetPair,
};
pub use meshio::{
    document_usage, export_obj_document, import_mesh_file, import_obj_string,
    mesh_document_from_processed, mesh_document_summary, write_mesh_document_json, MeshDocument,
    MeshDocumentStats, MeshMaterial,
};
pub use motion::{
    blend_motion_clips, blend_rig_clips, import_bvh_motion, import_fbx_motion, import_motion_file,
    load_motion_clip, motion_clip_duration, motion_joint_mapping, retarget_motion_to_rig,
    retime_motion_clip, rig_clip_duration, write_motion_clip, MotionClip, MotionJointTrack,
    MotionRetime,
};
pub use patch::{repair_and_validate, ValidationReport};
pub use pattern::{
    BezierPath, Buttonhole, DartSpec, InternalLine, InternalLineKind, Notch, NotchKind,
    PathSegment, Pattern, PatternAnnotation, PatternPiece, PatternSummary, PinGroup, PinTarget,
    Pleat, PleatKind, SeamAllowanceRule, SeamEase, SeamLine, SeamRef, SegmentGeometry,
    SewingRelation, Tack, TackTarget, Trim, TrimAttachment, TrimKind, SCHEMA_VERSION, UNITS_MM,
};
pub use pattern_export::{export_pattern_dxf, export_pattern_svg, write_pattern_file};
pub use pattern_import::{
    import_pattern_file, import_pattern_str, PatternFormat, PatternImportOptions,
    PatternImportReport,
};
pub use pipeline::{
    auto_fit_pattern, run_pipeline, AutoFitOptions, AutoFitResult, DesignFlowOptions,
    DesignFlowResult, FitAdjustment, FitIteration, FitReport, FitSimConfig,
};
pub use regression::{
    load_scene, result_hash, run_regression_dir, scene_config, RegressionReport, RegressionScene,
    RegressionSceneResult, REGRESSION_SCHEMA_VERSION,
};
pub use retopo::{
    retopo_obj_string, retopo_obj_string_with_edge_length, retopo_obj_string_with_options,
    retopologize, retopologize_with_edge_length, retopologize_with_options, write_retopo_obj,
    write_retopo_obj_with_edge_length, write_retopo_obj_with_options, RetopoMesh, RetopoMode,
    RetopoOptions,
};
pub use rig::{
    add_ik_handle, add_joint, apply_ik_handle, apply_ik_handle_report, auto_skin_weights,
    bake_clip_for_export, create_clip, delete_clip, delete_clip_key, drag_ik_target,
    drag_ik_target_step, generate_rig, ik_chain, move_joint, paint_skin_weights, pose_rig_clip,
    remove_ik_handle, remove_joint, rename_clip, rename_joint, reset_skin_weights, retarget_clip,
    second_rig, set_bind_pose_joint, set_clip_easing, set_clip_key, set_joint_parent,
    skin_deformed_positions, skin_displacement, skin_pose_positions, solve_ik_handle,
    solve_ik_handle_report, update_ik_handle, ClipEasing, IkSolveReport, PaintReport, RigClip,
    RigClipPose, RigData, RigIkHandle, RigJoint, RigTrack, IK_DEFAULT_ITERATIONS,
    IK_TARGET_DRAG_M_PER_PX, IK_TARGET_X_MAX_M, IK_TARGET_X_MIN_M, IK_TARGET_Y_MAX_M,
    IK_TARGET_Y_MIN_M, RIG_SCHEMA_VERSION, SKIN_FALLOFFS,
};
pub use sewing::{
    apply_sewing_plan, preview_seam_mapping, propose_sewing, propose_sewing_with_tolerance,
    seam_length_report, LengthMismatch, SeamLengthReport, SeamMappingPreview, SewingPlan,
    SewingProposal, UnpairedSeam, DEFAULT_TOLERANCE_PERCENT,
};
pub use share_link::{
    normalize_share_base, parse_short_link_url, push_share_history, share_short_id, short_link_url,
    validate_share_payload, validate_short_id, ShareCreateRequest, ShareCreateResponse,
    ShareFetchResponse, ShareHistoryEntry, SHARE_BASE_ENV, SHARE_CREATE_ROUTE, SHARE_HISTORY_MAX,
    SHARE_HISTORY_MAX_CHARS, SHARE_PAYLOAD_MAX_CHARS, SHARE_SERVER_BODY_MAX_BYTES,
    SHARE_SERVER_DEFAULT_BIND, SHORT_ID_MAX_LEN, SHORT_ID_MIN_LEN,
};
pub use sim::{
    avatar_wrap_map, simulate, simulate_with_frames, AvatarWrapMap, LayerSetting, PressureMode,
    ResultButtonhole, ResultPieceRegion, ResultSeamLine, ResultTack, ResultTackTarget, ResultTrim,
    ResultTrimBody, ResultZipperTooth, SimConfig, SimulationFrame, SimulationResult,
    SimulationSummary, SolverKind, RESULT_SCHEMA_VERSION,
};
pub use sketch::{sketch_from_png, sketch_from_svg, sketch_to_draft, SketchOptions, SketchTrace};
pub use templates::{create_pattern, TemplateKind};
pub use texture::{
    bake_fabric_texture, bake_fabric_texture_with_layout, fabric_paint_mtl, solid_fabric_texture,
    textured_retopo_obj_string, write_texture_png, write_textured_retopo_obj, BakedTexture,
    FabricPaint, FabricPattern,
};
pub use trims::{
    build_buttonhole_mesh, build_trim_mesh, trim_edge_polyline, TrimBinding, TrimBodyKind,
    TrimBodySpec, TrimCollider, TrimColliderKind, TrimMesh, TrimToothSpec, TrimVertex,
};
pub use uv::{
    compute_uv_layout, measure_uv_distortion, seam_aware_uv_layout,
    seam_aware_uv_layout_with_seams, shelf_uv_layout, uv_island_vertex_sets, uv_overlap_report,
    uv_overlap_report_with_seams, UvDistortionStats, UvIslandInfo, UvLayout, UvMethod,
    UvOverlapReport,
};
pub use uv_edit::{
    mesh_edges, pick_uv_edge, UvEditDocument, UvEditSnapshot, UvIslandTransform, UV_EDIT_FORMAT,
    UV_EDIT_VERSION,
};
pub use validation::{validation_issues, ValidationIssue};

/// Version of the Muslin workspace that built this crate.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
