//! [`BitView`]: borrowed packed bits, the twin of [`BitVec`](crate::table::BitVec).

use std::fmt;
use std::ops::{Index, Range};

/// Packed bits, borrowed, most significant first in each byte (§7.3.2): a
/// [`BitColumn`](crate::table::BitColumn)'s row read in place, or a run of a
/// [`BitVec`](crate::table::BitVec), which may start inside a byte. Two views are equal
/// when they cover the same bits, wherever each starts.
///
/// The bytes may come from a file, so the bits before the first and past the last one may
/// hold anything.
#[derive(Clone, Copy)]
pub struct BitView<'a> {
    /// The bytes the bits lie in, and none past them.
    bytes: &'a [u8],
    /// The first bit's place in the first byte, from its most significant bit.
    start: usize,
    len: usize,
}

impl<'a> BitView<'a> {
    /// The first `len` bits of `bytes`, which hold them and no byte more.
    pub(crate) fn new(bytes: &'a [u8], len: usize) -> Self {
        debug_assert_eq!(bytes.len(), len.div_ceil(8), "the bytes of {len} bits");
        Self {
            bytes,
            start: 0,
            len,
        }
    }

    /// The number of bits.
    pub const fn len(&self) -> usize {
        self.len
    }

    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Bit `index`, `None` past the last.
    pub fn get(&self, index: usize) -> Option<bool> {
        (index < self.len).then(|| {
            let bit = self.start + index;
            self.bytes[bit / 8] & (0x80 >> (bit % 8)) != 0
        })
    }

    /// Bit `index`, as an index gives it.
    pub(crate) fn at(self, index: usize) -> &'static bool {
        let bit = self
            .get(index)
            .unwrap_or_else(|| panic!("bit {index} out of bounds ({} bits)", self.len));
        if bit { &true } else { &false }
    }

    /// The bits in `range`.
    ///
    /// # Panics
    /// When `range` is not within the bits.
    #[must_use]
    pub fn slice(self, range: Range<usize>) -> Self {
        let Range { start, end } = range;
        assert!(
            start <= end && end <= self.len,
            "bits {start}..{end} out of bounds ({} bits)",
            self.len
        );
        if start == end {
            return Self {
                bytes: &[],
                start: 0,
                len: 0,
            };
        }
        let (first, last) = (self.start + start, self.start + end);
        Self {
            bytes: &self.bytes[first / 8..last.div_ceil(8)],
            start: first % 8,
            len: end - start,
        }
    }

    /// Every bit, in order.
    pub const fn iter(&self) -> Bits<'a> {
        Bits {
            view: *self,
            next: 0,
        }
    }

    /// The bits packed from a byte's first bit on, whatever bit they start at, the unused
    /// low bits of the last byte zero.
    pub(crate) fn packed(self) -> impl ExactSizeIterator<Item = u8> + 'a {
        let Self { bytes, start, len } = self;
        (0..len.div_ceil(8)).map(move |index| {
            let next = bytes.get(index + 1).copied().unwrap_or(0);
            let byte = (u16::from_be_bytes([bytes[index], next]) << start).to_be_bytes()[0];
            let used = (len - 8 * index).min(8);
            byte & low_bits_cleared(used)
        })
    }

    /// The bytes that hold the bits, when the first bit is a byte's first; the unused low
    /// bits of the last one hold anything.
    pub(crate) fn aligned(self) -> Option<&'a [u8]> {
        (self.start == 0).then_some(self.bytes)
    }
}

/// A mask of a byte's first `used` bits, of 1 to 8.
pub(crate) const fn low_bits_cleared(used: usize) -> u8 {
    0xFF << (8 - used)
}

impl PartialEq for BitView<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.packed().eq(other.packed())
    }
}

impl Eq for BitView<'_> {}

/// The bits as a list of `0` and `1`.
impl fmt::Debug for BitView<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter().map(u8::from)).finish()
    }
}

/// `bits[index]` is the bit (panics out of range). Use [`BitView::get`] for the checked one.
impl Index<usize> for BitView<'_> {
    type Output = bool;

    fn index(&self, index: usize) -> &bool {
        self.at(index)
    }
}

impl<'a> IntoIterator for BitView<'a> {
    type Item = bool;
    type IntoIter = Bits<'a>;

    fn into_iter(self) -> Bits<'a> {
        self.iter()
    }
}

impl<'a> IntoIterator for &BitView<'a> {
    type Item = bool;
    type IntoIter = Bits<'a>;

    fn into_iter(self) -> Bits<'a> {
        self.iter()
    }
}

/// The bits of a [`BitView`], in order, from [`BitView::iter`].
#[derive(Debug, Clone)]
pub struct Bits<'a> {
    view: BitView<'a>,
    next: usize,
}

impl Iterator for Bits<'_> {
    type Item = bool;

    fn next(&mut self) -> Option<bool> {
        let bit = self.view.get(self.next)?;
        self.next += 1;
        Some(bit)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.view.len - self.next;
        (left, Some(left))
    }
}

impl ExactSizeIterator for Bits<'_> {}

#[cfg(test)]
mod tests {
    use crate::bintable::bit_view::BitView;

    /// 1010_1011 1100_1101 1110_1111 as `bool`s.
    const BYTES: [u8; 3] = [0xAB, 0xCD, 0xEF];

    fn bools() -> Vec<bool> {
        BYTES
            .iter()
            .flat_map(|byte| (0..8).map(move |bit| byte & (0x80 >> bit) != 0))
            .collect()
    }

    /// A run from each start bit and of each length up to 17 bits covers the same bits as
    /// the run of `bool`s, through every way to read it. Its packed bytes start on a byte
    /// and end in zeros: 5 bits from bit 3 of 1010_1011 are 01011, packed 0101_1000.
    #[test]
    fn a_run_from_any_bit_reads_as_its_bools() {
        let bools = bools();
        let view = BitView::new(&BYTES, 24);
        assert_eq!(view.slice(3..8).packed().collect::<Vec<_>>(), [0x58]);
        for start in 0..8 {
            for len in [0, 1, 7, 8, 9, 16] {
                let run = view.slice(start..start + len);
                let expected = &bools[start..start + len];
                assert_eq!((run.len(), run.is_empty()), (len, len == 0));
                assert_eq!(run.iter().collect::<Vec<_>>(), expected, "{start}, {len}");
                assert_eq!(run.iter().len(), len);
                assert_eq!(run.get(len), None, "past the last bit of {start}, {len}");
                for (index, &bit) in expected.iter().enumerate() {
                    assert_eq!((run.get(index), run[index]), (Some(bit), bit));
                }
                let mut packed = vec![0u8; len.div_ceil(8)];
                for (index, &bit) in expected.iter().enumerate() {
                    packed[index / 8] |= u8::from(bit) << (7 - index % 8);
                }
                assert_eq!(run.packed().collect::<Vec<_>>(), packed, "{start}, {len}");
                // A run of a run is the run of both starts.
                if len > 2 {
                    assert_eq!(
                        run.slice(1..len - 1).iter().collect::<Vec<_>>(),
                        expected[1..len - 1]
                    );
                }
            }
        }
    }

    /// Two views of the same bits are equal from different start bits, over bytes whose
    /// other bits differ; a bit more, a bit less or one other bit is not.
    #[test]
    fn views_are_equal_by_the_bits_they_cover() {
        // 10101 from bit 0 of 1010_1000, 1010_1111 and from bit 2 of 1110_1010 1...
        let clean = BitView::new(&[0xA8], 5);
        let dirty = BitView::new(&[0xAF], 5);
        let shifted = BitView::new(&[0xEA, 0xFF], 16).slice(2..7);
        assert_eq!(clean, dirty);
        assert_eq!(clean, shifted);
        assert_ne!(clean, BitView::new(&[0xA8], 6));
        assert_ne!(clean, BitView::new(&[0xA8], 4));
        assert_ne!(clean, BitView::new(&[0xA0], 5));
        assert_eq!(BitView::new(&[], 0), shifted.slice(3..3));
        assert_eq!(format!("{clean:?}"), "[1, 0, 1, 0, 1]");
    }

    #[test]
    #[should_panic(expected = "bit 5 out of bounds (5 bits)")]
    fn an_index_past_the_bits_panics() {
        let _ = BitView::new(&[0xA8], 5)[5];
    }

    #[test]
    #[should_panic(expected = "bits 2..6 out of bounds (5 bits)")]
    fn a_run_past_the_bits_panics() {
        let _ = BitView::new(&[0xA8], 5).slice(2..6);
    }
}
