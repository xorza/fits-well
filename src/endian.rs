//! Big-endian scalar (de)serialization shared by the image, table and compression layers, one
//! helper per output shape, all on the same monomorphized per-element conversion.

use crate::allocation;
use crate::fits_error::Result;

/// Decode a sequence of big-endian buffers, in order, into one `Vec`; a binary-table column
/// read visits one strided cell per row. `capacity` is the elements the cells hold in all,
/// reserved once and fallibly: heap arrays may overlap (§7.3.5), so the file's size does not
/// bound their total.
pub(crate) fn decode_be_cells<'a, const N: usize, T, F>(
    cells: impl Iterator<Item = &'a [u8]>,
    capacity: usize,
    conv: F,
) -> Result<Vec<T>>
where
    F: Fn([u8; N]) -> T,
{
    let mut out = Vec::new();
    decode_be_cells_into(cells, capacity, conv, &mut out)?;
    Ok(out)
}

/// [`decode_be_cells`] into `out`, cleared first, so a caller reuses its buffer.
pub(crate) fn decode_be_cells_into<'a, const N: usize, T, F>(
    cells: impl Iterator<Item = &'a [u8]>,
    capacity: usize,
    conv: F,
    out: &mut Vec<T>,
) -> Result<()>
where
    F: Fn([u8; N]) -> T,
{
    out.clear();
    allocation::try_reserve_exact(out, capacity)?;
    extend_be_cells(cells, conv, out);
    Ok(())
}

fn extend_be_cells<'a, const N: usize, T, F>(
    cells: impl Iterator<Item = &'a [u8]>,
    conv: F,
    out: &mut Vec<T>,
) where
    F: Fn([u8; N]) -> T,
{
    for cell in cells {
        debug_assert_eq!(cell.len() % N, 0, "whole big-endian elements");
        out.extend(cell.as_chunks::<N>().0.iter().map(|c| conv(*c)));
    }
}

/// [`decode_be_cells_into`] of the one run `bytes`. Gated: only the tiled codecs call it.
#[cfg(feature = "compression")]
pub(crate) fn decode_be_into<const N: usize, T, F>(bytes: &[u8], out: &mut Vec<T>, conv: F)
where
    F: Fn([u8; N]) -> T,
{
    out.clear();
    out.reserve(bytes.len() / N);
    extend_be_cells(std::iter::once(bytes), conv, out);
}

/// Decode a big-endian buffer into the host-endian slice `dst` (one element per `N`-byte chunk;
/// `dst.len()` must be `bytes.len() / N`). The reader's view path decodes into a reused,
/// `u64`-aligned scratch, so a hot read loop reuses already-faulted pages. `conv` is a generic
/// `Fn`, not a `fn` pointer: a zero-sized fn item inlines, so the fixed-stride loop vectorizes.
pub(crate) fn decode_be_into_slice<const N: usize, T, F>(bytes: &[u8], dst: &mut [T], conv: F)
where
    F: Fn([u8; N]) -> T,
{
    debug_assert_eq!(
        dst.len(),
        bytes.len() / N,
        "dst must hold one element per chunk"
    );
    for (d, c) in dst.iter_mut().zip(bytes.as_chunks::<N>().0) {
        *d = conv(*c);
    }
}

/// Append fixed-width values to `out` in big-endian order.
///
/// Grows `out` once and writes each element into its `N`-byte slot, as a per-element
/// `extend_from_slice` would dominate and not vectorize. With `conv` inlined (see
/// [`decode_be_into_slice`]) the write loop vectorizes like the decode path.
pub(crate) fn extend_be<const N: usize, T: Copy, F>(out: &mut Vec<u8>, values: &[T], conv: F)
where
    F: Fn(T) -> [u8; N],
{
    let start = out.len();
    out.resize(start + values.len() * N, 0);
    for (slot, &v) in out[start..].as_chunks_mut::<N>().0.iter_mut().zip(values) {
        *slot = conv(v);
    }
}

#[cfg(test)]
mod tests {
    use std::iter;

    use crate::endian::*;

    #[test]
    fn decode_and_encode_are_inverse_and_big_endian() {
        assert_eq!(
            decode_be_cells(
                iter::once(&[0x00, 0x01, 0xFF, 0xFF][..]),
                2,
                i16::from_be_bytes
            )
            .unwrap(),
            vec![1i16, -1]
        );
        let mut enc = Vec::new();
        extend_be(&mut enc, &[1i16, -1], i16::to_be_bytes);
        assert_eq!(enc, vec![0, 1, 0xFF, 0xFF]);

        let mut out = vec![0xAAu8];
        extend_be(&mut out, &[256i32], i32::to_be_bytes);
        assert_eq!(out, vec![0xAA, 0, 0, 1, 0]);
    }

    /// Gated with `decode_be_into`, which only the tiled codecs use.
    #[cfg(feature = "compression")]
    #[test]
    fn decode_be_into_replaces_the_reused_buffer_contents() {
        // Unlike `extend_be`, this replaces: a long fill then a short one leaves no stale tail.
        // It also widens through `conv`, as the codecs decode into their `i64` scratch.
        let widen = |b| i64::from(i16::from_be_bytes(b));
        let mut reused = vec![99i64; 8];
        decode_be_into(&[0x00, 0x01, 0xFF, 0xFF], &mut reused, widen);
        assert_eq!(reused, vec![1i64, -1]);
        decode_be_into(&[0x00, 0x02], &mut reused, widen);
        assert_eq!(reused, vec![2i64]);
        decode_be_into(&[], &mut reused, widen);
        assert_eq!(reused, Vec::<i64>::new());
    }
}
