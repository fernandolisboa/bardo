//! What Bardo makes of a 3D scene itself (#735, docs/spec/3d-scenes.md):
//! the ground of a relief map from elevation tiles, its flat preview and
//! what its script reads ([`relief`]), a 3D model's file read before
//! anything opens it ([`model`]), and the names written over the frames
//! Blender drew ([`names`]). The two scripts are fixed and read plain
//! arrays: nothing of a model's or of the user's is in them.

pub mod model;
pub mod names;
pub mod relief;
pub mod terrain;
