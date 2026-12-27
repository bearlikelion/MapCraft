//! The editing session: undo, selection, edit operations and the command registry.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod boolean;
mod commands;
pub mod control;
mod convert;
mod curves;
mod generate;
mod hand_paint;
mod issues;
mod link;
mod mirror;
mod noise;
mod ops;
mod organize;
mod prefab;
mod session;
mod shader;
mod terrain;
mod uv;
mod vertex;
mod zones;
pub use vertex::MAX_MERGE_DISTANCE;

pub use commands::{CommandSpec, commands, execute, find};

/// The material of faces nobody sees, unless the SDK names its own.
pub const NODRAW: &str = "tools/skip";

pub use convert::Converted;
pub use generate::{PATH_PARAM, along_path, generator_path, generator_transform};
pub use hand_paint::{generator_group, painted_faces};
pub use issues::{Fix, Issue, LINK_KEYS, Severity, is_broken_link, is_unresolved, target_names, validate};
pub use noise::{FractalType, HeightNoise, NoiseType};
pub use ops::{ClipKeep, ExtrudeMode, Push, Randomize, Shape, dragged_model_scale, model_scale};
pub use organize::{class_defaults, entities_of, fill_class_defaults, fill_trigger_materials, find_entities, is_trigger};
pub use prefab::{expand_instance, flatten, flatten_for_game, placement, prefab_transform, project_of};
pub use session::{HistoryStep, MeshFrame, SelectMode, Session, pick_target, whole_object};
pub use shader::{SKY_TEMPLATE, SPATIAL_TEMPLATE};
pub use terrain::{BlendFill, Falloff, Sculpt, SculptMode};
pub use uv::{FacePick, FaceTransfer, face_polygons, uv_islands};
pub use zones::{MIN_ZONE_HEIGHT, ZONE_HEIGHT, ZONE_KEYS, ZoneShape};

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error(transparent)]
    Edit(#[from] mapcraft_map::EditError),
    #[error(transparent)]
    Brush(#[from] mapcraft_map::BrushError),
    #[error(transparent)]
    Miter(#[from] mapcraft_map::MiterError),
    #[error(transparent)]
    Format(#[from] mapcraft_format::FormatError),
    #[error("nothing is selected")]
    NothingSelected,
    #[error("the map has not been saved yet")]
    NoPath,
    #[error("bad argument: {0}")]
    Argument(String),
    #[error("unknown command `{0}`")]
    UnknownCommand(String),
    #[error("`{0}` is not available right now")]
    Disabled(&'static str),
    #[error("refused: {0}")]
    Refused(&'static str),
    #[error("cannot undo {step} on its own: {later} changed the same objects after it, so undo that first")]
    Conflict { step: String, later: String },
    #[error("prefab: {0}")]
    Prefab(String),
    #[error("internal error in `{0}`; the map was kept")]
    Panic(&'static str),
}
