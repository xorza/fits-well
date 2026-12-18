//! [`BitVec`]: the bits of an `X` column, packed and owned.

use std::fmt;
use std::ops::Index;

use crate::allocation;
use crate::bintable::bit_view::{BitView, Bits, low_bits_cleared};
use crate::fits_error::Result;

/// Packed bits, owned, most significant first in each byte, as a file stores an `X`
/// column's (§7.3.2): what [`ColumnData::Bit`](crate::table::ColumnData) holds. Borrowed,
/// they are a [`BitView`].
///
/// ```
/// use fits_well::table::BitVec;
///
/// let bits = BitVec::from([true, false, true]);
/// assert_eq!((bits.len(), bits[2], bits.get(3)), (3, true, None));
/// ```
#[derive(Clone, Default, PartialEq, Eq)]
pub struct BitVec {
    /// The bytes of `len` bits and none past them. The unused low bits of the last one are
    /// zero, so equal bits are equal bytes.
    bytes: Vec<u8>,
    len: usize,
}

impl BitVec {
    pub const fn new() -> Self {
        Self {
            bytes: Vec::new(),
            len: 0,
        }
    }

    /// The number of bits.
    pub const fn len(&self) -> usize {
        self.len
    }

    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Every bit, borrowed.
    pub fn view(&self) -> BitView<'_> {
        BitView::new(&self.bytes, self.len)
    }

    /// Bit `index`, `None` past the last.
    pub fn get(&self, index: usize) -> Option<bool> {
        self.view().get(index)
    }

    /// Every bit, in order.
    pub fn iter(&self) -> Bits<'_> {
        self.view().iter()
    }

    /// Append `bits`.
    pub fn extend_from_view(&mut self, bits: BitView<'_>) {
        let used = self.len % 8;
        self.len += bits.len();
        if used != 0 {
            self.extend_past(used, bits);
        } else if let Some(bytes) = bits.aligned() {
            self.bytes.extend_from_slice(bytes);
            let used = self.len % 8;
            if used != 0 {
                *self.bytes.last_mut().expect("a byte holds the last bit") &=
                    low_bits_cleared(used);
            }
        } else {
            self.bytes.extend(bits.packed());
        }
    }

    /// Append the bytes of `bits`, which `len` counts already, past the `used` bits of the
    /// last byte: each gives its high bits to that byte and the rest to a new one, if any
    /// bit of the rest is one of `bits`.
    fn extend_past(&mut self, used: usize, bits: BitView<'_>) {
        let byte_count = self.len.div_ceil(8);
        for byte in bits.packed() {
            let [high, low] = (u16::from(byte) << (8 - used)).to_be_bytes();
            *self.bytes.last_mut().expect("the last byte is partly used") |= high;
            if self.bytes.len() < byte_count {
                self.bytes.push(low);
            }
        }
    }

    /// Room for `len` bits, with none held: the bytes are reserved once, fallibly.
    pub(crate) fn restart(&mut self, len: usize) -> Result<()> {
        self.bytes.clear();
        self.len = 0;
        allocation::try_reserve_exact(&mut self.bytes, len.div_ceil(8))
    }
}

impl From<BitView<'_>> for BitVec {
    fn from(bits: BitView<'_>) -> Self {
        let mut owned = Self::new();
        owned.extend_from_view(bits);
        owned
    }
}

impl<const N: usize> From<[bool; N]> for BitVec {
    fn from(bits: [bool; N]) -> Self {
        bits.into_iter().collect()
    }
}

impl FromIterator<bool> for BitVec {
    fn from_iter<I: IntoIterator<Item = bool>>(bits: I) -> Self {
        let mut owned = Self::new();
        owned.extend(bits);
        owned
    }
}

impl Extend<bool> for BitVec {
    fn extend<I: IntoIterator<Item = bool>>(&mut self, bits: I) {
        let bits = bits.into_iter();
        self.bytes.reserve(bits.size_hint().0.div_ceil(8));
        for bit in bits {
            let used = self.len % 8;
            if used == 0 {
                self.bytes.push(0);
            }
            if bit {
                *self.bytes.last_mut().expect("a byte holds the bit") |= 0x80 >> used;
            }
            self.len += 1;
        }
    }
}

impl<'a> IntoIterator for &'a BitVec {
    type Item = bool;
    type IntoIter = Bits<'a>;

    fn into_iter(self) -> Bits<'a> {
        self.iter()
    }
}

/// `bits[index]` is the bit (panics out of range). Use [`BitVec::get`] for the checked one.
impl Index<usize> for BitVec {
    type Output = bool;

    fn index(&self, index: usize) -> &bool {
        self.view().at(index)
    }
}

/// The bits as a list of `0` and `1`.
impl fmt::Debug for BitVec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.view().fmt(f)
    }
}

#[cfg(test)]
pub(crate) mod internals {
    use crate::bintable::bit_vec::BitVec;

    /// The bits a string of `0` and `1` spells, any other character skipped.
    pub(crate) fn bit_string(digits: &str) -> BitVec {
        digits
            .chars()
            .filter_map(|digit| digit.to_digit(2))
            .map(|digit| digit == 1)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::bintable::bit_vec::BitVec;
    use crate::bintable::bit_vec::internals::bit_string;
    use crate::bintable::bit_view::BitView;

    /// Bits collected one at a time are packed most significant first: 1010_1011 11 is AB C0.
    #[test]
    fn bools_pack_most_significant_first() {
        let packed = bit_string("1010_1011 11");
        assert_eq!(
            (packed.bytes.as_slice(), packed.len()),
            (&[0xAB, 0xC0][..], 10)
        );
        assert_eq!(BitVec::from([true, false, true]).bytes, [0xA0]);
        assert_eq!(packed.iter().filter(|&bit| bit).count(), 7);
        assert_eq!((packed[9], packed.get(10)), (true, None));
        assert!(BitVec::new().is_empty());
        assert_eq!(format!("{:?}", bit_string("101")), "[1, 0, 1]");
    }

    /// A run from each start bit and of each length, appended onto a tail of each length,
    /// gives the bytes the same `bool`s give one at a time, its source's other bits being
    /// ones: no bit of a neighbor stays.
    #[test]
    fn an_append_gives_the_bytes_of_its_bools() {
        let source = [0xAB, 0xCD, 0xFF];
        let source = BitView::new(&source, 24);
        for tail in 0..=8 {
            for start in 0..8 {
                for len in [0, 1, 7, 8, 9, 16] {
                    let run = source.slice(start..start + len);
                    let head = || (0..tail).map(|bit| bit % 2 == 1);
                    let mut appended: BitVec = head().collect();
                    appended.extend_from_view(run);
                    let expected: BitVec = head().chain(run).collect();
                    assert_eq!(appended.bytes, expected.bytes, "{tail}, {start}, {len}");
                    assert_eq!(appended, expected, "{tail}, {start}, {len}");
                }
            }
        }
    }

    /// A restart keeps the buffer and no bit, and holds the bits it made room for without
    /// another allocation, an append past a partly used byte included.
    #[test]
    fn a_restart_reserves_once() {
        let mut owned = bit_string("1111");
        owned.restart(19).unwrap();
        assert!(owned.is_empty());
        let (buffer, capacity) = (owned.bytes.as_ptr(), owned.bytes.capacity());
        for run in ["10101", "1100110", "0111011"] {
            owned.extend_from_view(bit_string(run).view());
        }
        assert_eq!(owned, bit_string("10101 1100110 0111011"));
        assert_eq!(
            (owned.bytes.as_ptr(), owned.bytes.capacity()),
            (buffer, capacity)
        );
    }
}
