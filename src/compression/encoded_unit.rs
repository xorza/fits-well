//! [`EncodedUnit`]: a compressed container's header and its data unit in parts.

use crate::header_model::Header;

/// A compressed container as an encoder hands it to the writer: header, main table rows, and
/// the heap as encoded cells, written as they are with no copy into one buffer.
#[derive(Debug)]
pub(crate) struct EncodedUnit {
    pub(crate) header: Header,
    pub(crate) rows: Vec<u8>,
    pub(crate) heap: Vec<Vec<u8>>,
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::compression::encoded_unit::EncodedUnit;

    impl EncodedUnit {
        pub(crate) fn data(&self) -> Vec<u8> {
            let mut data = self.rows.clone();
            for cell in &self.heap {
                data.extend_from_slice(cell);
            }
            data
        }
    }
}
