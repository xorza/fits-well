//! [`TileIndex`]: a tiled image's container rows, read once for every read of the image.

use crate::allocation;
use crate::bintable::schema::Schema;
use crate::bintable::table_view::TableView;
use crate::compression::decode::tile_value::TileColumn;
use crate::fits_error::FitsError;
use crate::fits_error::Result;

/// The main table of a tiled image's container: a row per tile with its heap descriptors and
/// per-tile parameters. Read at open and kept, so a read fetches only its tiles' heap cells.
#[derive(Debug, Default)]
pub(crate) struct TileIndex {
    rows: Vec<u8>,
    zscale: TileColumn<f64>,
    zzero: TileColumn<f64>,
    zblank: TileColumn<i64>,
}

impl TileIndex {
    /// The rows of the container `schema` describes, appended by `read_rows`.
    pub(super) fn read(
        schema: &Schema,
        read_rows: impl FnOnce(usize, &mut Vec<u8>) -> Result<()>,
    ) -> Result<Self> {
        let len = main_len(schema)?;
        let mut index = Self::default();
        allocation::try_reserve_exact(&mut index.rows, len)?;
        read_rows(len, &mut index.rows)?;
        index.read_columns(schema)?;
        Ok(index)
    }

    fn read_columns(&mut self, schema: &Schema) -> Result<()> {
        let Self {
            rows,
            zscale,
            zzero,
            zblank,
        } = self;
        let table = TableView::compact(schema, schema.extent.row_count, rows);
        zscale.read_real(table, "ZSCALE")?;
        zzero.read_real(table, "ZZERO")?;
        zblank.read_integer(table, "ZBLANK")
    }

    pub(crate) fn table<'a>(&'a self, schema: &'a Schema) -> TableView<'a> {
        TableView::compact(schema, schema.extent.row_count, &self.rows)
    }

    pub(crate) fn rows(&self) -> &[u8] {
        &self.rows
    }

    pub(super) fn zscale(&self) -> Option<&[f64]> {
        self.zscale.values()
    }

    pub(super) fn zzero(&self) -> Option<&[f64]> {
        self.zzero.values()
    }

    pub(super) fn zblank(&self) -> Option<&[i64]> {
        self.zblank.values()
    }

    pub(crate) const fn heap_bytes(&self) -> usize {
        self.rows.capacity()
            + self.zscale.heap_bytes()
            + self.zzero.heap_bytes()
            + self.zblank.heap_bytes()
    }
}

fn main_len(schema: &Schema) -> Result<usize> {
    schema
        .extent
        .row_count
        .checked_mul(schema.extent.row_len)
        .ok_or(FitsError::DataUnitOverflow)
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::bintable::schema::Schema;
    use crate::bintable::table_view::TableView;
    use crate::compression::decode::tile_index::TileIndex;
    use crate::fits_error::Result;

    impl TileIndex {
        pub(crate) fn of_table(schema: &Schema, table: TableView<'_>) -> Result<Self> {
            let mut index = Self::default();
            index.rows.extend_from_slice(table.main_rows());
            index.read_columns(schema)?;
            Ok(index)
        }
    }
}
