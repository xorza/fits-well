//! The reusable buffers one tile's decode writes through.

use crate::allocation;
use crate::compression::tile_codec::{CodecCapacities, CodecScratch};
use crate::compression::tile_geometry::{TileCapacities, TileScratch};
use crate::fits_error::Result;

/// Reusable buffers for one tile: geometry, decoded values and codec workspaces.
#[derive(Debug)]
pub(super) struct TileScratchSet<W> {
    pub(super) tile: TileScratch,
    pub(super) values: Vec<W>,
    pub(super) codecs: CodecScratch,
}

/// The element counts of a [`TileScratchSet`]'s buffers that the largest tile of an image fills.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct SetCapacities {
    pub(super) tile: TileCapacities,
    pub(super) values: usize,
    pub(super) value_size: usize,
    pub(super) codecs: CodecCapacities,
}

impl SetCapacities {
    pub(super) const fn heap_bytes(&self) -> usize {
        self.tile.heap_bytes() + self.values * self.value_size + self.codecs.heap_bytes()
    }
}

impl<W> TileScratchSet<W> {
    /// Grows the buffers to exactly `capacities`.
    pub(super) fn reserve(&mut self, capacities: &SetCapacities) -> Result<()> {
        self.tile.reserve(&capacities.tile)?;
        allocation::try_grow_to(&mut self.values, capacities.values)?;
        self.codecs.reserve(&capacities.codecs)
    }
}

// Hand-written: a derive would add a needless `W: Default` bound.
impl<W> Default for TileScratchSet<W> {
    fn default() -> Self {
        Self {
            tile: TileScratch::default(),
            values: Vec::new(),
            codecs: CodecScratch::default(),
        }
    }
}
