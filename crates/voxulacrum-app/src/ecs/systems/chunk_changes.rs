//! The client's side of the changed-chunk feed (design §12, "Render world and
//! extract"): once per frame, drain what the mutation door changed and rebuild
//! what the client derives from those chunks.

use bevy_ecs::prelude::*;
use glam::IVec3;
use super::meshing::rebuild_water_with_neighbors;
use crate::diagnostics::{FrameTimings, SUB_FEED, SUB_FLUID};
use crate::ecs::resources::VoxelWorld;
use crate::meshing::coordinator::MeshingCoordinator;
use crate::meshing::foliage::build_scatter;
use crate::rendering::uploads::{ChunkUpload, ChunkUploads};
use crate::prefabs::PrefabRegistryRes;
use crate::world::changes::{ChunkChange, ChunkLayers};
use crate::world::mutation::MutationOrigin;

/// Drain the change feed, however many ticks ran since the last frame. Runs
/// after streaming and seam finalization and before meshing, so a chunk changed
/// this frame starts meshing this frame.
///
/// A voxel change re-meshes the chunk and the resident neighbor across each
/// face it changed; an actor's edit is debounced and meshed ahead of streaming.
/// Meshing rebuilds a chunk's foliage and water when its new mesh lands, so a
/// change that touched voxels needs nothing else here. A change that left the
/// voxels alone rebuilds what it touched directly: water (with the neighbors its
/// surface welds to) and scatter.
///
/// A chunk that left the resident set is forgotten: its mesh state goes, and
/// everything drawn for it is removed. This is the client's chunk view (design
/// §12, "Residency").
pub fn chunk_change_system(
    mut world: ResMut<VoxelWorld>,
    mut meshing: ResMut<MeshingCoordinator>,
    prefabs: Res<PrefabRegistryRes>,
    mut uploads: ResMut<ChunkUploads>,
    mut timings: ResMut<FrameTimings>,
) {
    let feed = timings.sub_timer(SUB_FEED);
    let changes: Vec<ChunkChange> = world.0.drain_changes().collect();
    let mut water: Vec<IVec3> = Vec::new();
    for change in changes {
        let pos = IVec3::from(change.chunk);
        if !change.resident {
            meshing.pipeline.remove_chunk_state(pos);
            uploads.remove(pos);
            continue;
        }
        // Evicted since the change was published.
        let Some(chunk) = world.0.get_chunk(pos) else { continue };
        if change.layers.contains(ChunkLayers::VOXELS) {
            let edit = change.origin != MutationOrigin::System;
            meshing.pipeline.invalidate(pos, edit);
            for offset in change.faces.neighbor_offsets() {
                if world.0.get_chunk(pos + offset).is_some() {
                    meshing.pipeline.invalidate(pos + offset, edit);
                }
            }
            continue;
        }
        if change.layers.contains(ChunkLayers::FLUID) {
            water.push(pos);
        }
        if change.layers.contains(ChunkLayers::SCATTER) {
            uploads.scatter.insert(pos, ChunkUpload::Set {
                version: chunk.version,
                data: build_scatter(chunk, &prefabs),
            });
        }
    }
    drop(feed);
    let _timer = timings.sub_timer(SUB_FLUID);
    rebuild_water_with_neighbors(&mut uploads, &world.0, water);
}
