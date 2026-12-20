//! Byte sources the reader fetches header and data units from.
//!
//! A [`Source`] hands back the bytes of a `[offset, offset+len)` range. The in-memory
//! [`SliceSource`] borrows them, so decoding reads straight from the resident bytes; the
//! [`StreamSource`] over any `Read + Seek` copies the range into the caller's buffer or the
//! reader's reused staging buffer.

use std::io::Read;
use std::io::Seek;
use std::io::SeekFrom;

use crate::allocation;
use crate::fits_error::FitsError;
use crate::fits_error::Result;

/// Seals [`Source`]: implemented only by the in-tree source types, not an extension point.
mod sealed {
    #[expect(
        unnameable_types,
        reason = "sealed: outside code may use it, never name it"
    )]
    pub trait Sealed {}
}
impl<R> sealed::Sealed for StreamSource<R> {}
impl sealed::Sealed for SliceSource<'_> {}

/// A seekable byte source the reader fetches HDU header and data units from. Sealed.
#[expect(
    unnameable_types,
    reason = "sealed: outside code may use it, never name it"
)]
pub trait Source: sealed::Sealed {
    /// Total byte length, fixed for the source's lifetime; a range past it is rejected before
    /// anything is allocated for it.
    fn size(&self) -> u64;

    /// The `len` bytes at `offset`, borrowed: a slice of the source itself when resident, else of
    /// `scratch`. Errors if the range runs past the source.
    ///
    /// The borrow is tied to `&mut self` (a streaming source seeks), so a reader hands out one
    /// data unit at a time even from a resident `SliceSource`; to hold several, read each into an
    /// owned `Image`.
    fn slice<'a>(
        &'a mut self,
        offset: u64,
        len: usize,
        scratch: &'a mut Vec<u8>,
    ) -> Result<&'a [u8]>;

    /// Append the `len` bytes at `offset` to `out`, for bytes that must outlive the read. A stream
    /// reads straight into `out` (one copy) rather than staging through `scratch` (two). `out`
    /// grows as a `Vec` does, so a run of appends is linear.
    fn read_append(&mut self, offset: u64, len: usize, out: &mut Vec<u8>) -> Result<()>;

    /// Fill `out` with the bytes at `offset`: a read that lands in the caller's buffer.
    fn read_into(&mut self, offset: u64, out: &mut [u8]) -> Result<()>;

    /// The whole source, borrowed, when it is resident in memory: a read then decodes
    /// from these bytes and copies nothing first. `None` for a streaming source.
    fn resident(&self) -> Option<&[u8]>;
}

/// Reject `[offset, offset+len)` that overflows or runs past `size`, so a hostile header claiming
/// a huge unit fails before a huge allocation.
pub(super) fn check_range(offset: u64, len: usize, size: u64) -> Result<()> {
    if offset.checked_add(len as u64).is_none_or(|end| end > size) {
        return Err(FitsError::UnexpectedEof);
    }
    Ok(())
}

/// A streaming `Read + Seek` source. Each fetch reads the range into a buffer — there is
/// no resident image to borrow — and moves only when the range does not start where the
/// last read ended.
#[derive(Debug)]
pub struct StreamSource<R> {
    inner: R,
    len: u64,
    /// Where `inner` stands, when known: after a read, the end of what it read.
    position: Option<u64>,
}

impl<R: Read + Seek> StreamSource<R> {
    /// Capture the source length once, so later reads bounds-check without re-seeking.
    pub(crate) fn new(mut inner: R) -> Result<Self> {
        let len = inner.seek(SeekFrom::End(0))?;
        Ok(Self {
            inner,
            len,
            position: Some(len),
        })
    }

    pub(super) fn into_inner(self) -> R {
        self.inner
    }

    /// Move to `offset`, which `check_range` bounded: by `seek_relative` from the known
    /// position, which a `BufReader` serves from its buffer when the hop lands in it, or
    /// from the start when the position is not known.
    fn seek_to(&mut self, offset: u64) -> Result<()> {
        match self.position {
            Some(position) if position == offset => {}
            Some(position) => {
                self.position = None;
                let hop = i64::try_from(i128::from(offset) - i128::from(position))
                    .expect("two offsets inside a file");
                self.inner.seek_relative(hop)?;
            }
            None => {
                self.inner.seek(SeekFrom::Start(offset))?;
            }
        }
        Ok(())
    }

    /// Append the `len` bytes at `offset` to `out`, with no fill of its new capacity.
    fn read_at(&mut self, offset: u64, len: usize, out: &mut Vec<u8>) -> Result<()> {
        check_range(offset, len, self.len)?;
        self.seek_to(offset)?;
        allocation::try_reserve(out, len)?;
        let read = (&mut self.inner).take(len as u64).read_to_end(out);
        self.position = read.as_ref().ok().map(|&read| offset + read as u64);
        if read? != len {
            return Err(FitsError::UnexpectedEof);
        }
        Ok(())
    }
}

impl<R: Read + Seek> Source for StreamSource<R> {
    fn size(&self) -> u64 {
        self.len
    }

    fn slice<'a>(
        &'a mut self,
        offset: u64,
        len: usize,
        scratch: &'a mut Vec<u8>,
    ) -> Result<&'a [u8]> {
        // `clear` keeps `scratch`'s capacity, so it reallocates only for a larger unit. The range
        // is checked first, so a size past the source never grows it.
        check_range(offset, len, self.len)?;
        scratch.clear();
        allocation::try_grow_to(scratch, len)?;
        self.read_at(offset, len, scratch)?;
        Ok(scratch)
    }

    fn read_append(&mut self, offset: u64, len: usize, out: &mut Vec<u8>) -> Result<()> {
        self.read_at(offset, len, out)
    }

    fn read_into(&mut self, offset: u64, out: &mut [u8]) -> Result<()> {
        check_range(offset, out.len(), self.len)?;
        self.seek_to(offset)?;
        let read = self.inner.read_exact(out);
        self.position = read.as_ref().ok().map(|()| offset + out.len() as u64);
        Ok(read?)
    }

    fn resident(&self) -> Option<&[u8]> {
        None
    }
}

/// An in-memory byte source: the whole file resident as a slice (a mapping the caller holds, or
/// bytes read up front). Fetches borrow, with no staging copy.
#[derive(Debug)]
pub struct SliceSource<'a> {
    bytes: &'a [u8],
}

impl<'a> SliceSource<'a> {
    pub(crate) const fn new(bytes: &'a [u8]) -> Self {
        SliceSource { bytes }
    }

    pub(super) const fn into_bytes(self) -> &'a [u8] {
        self.bytes
    }

    /// `[offset, offset+len)` of the bytes, bounds-checked.
    fn range(&self, offset: u64, len: usize) -> Result<&'a [u8]> {
        check_range(offset, len, self.bytes.len() as u64)?;
        let start = offset as usize;
        Ok(&self.bytes[start..start + len])
    }
}

impl Source for SliceSource<'_> {
    fn size(&self) -> u64 {
        self.bytes.len() as u64
    }

    fn slice<'a>(
        &'a mut self,
        offset: u64,
        len: usize,
        _scratch: &'a mut Vec<u8>,
    ) -> Result<&'a [u8]> {
        self.range(offset, len)
    }

    fn read_append(&mut self, offset: u64, len: usize, out: &mut Vec<u8>) -> Result<()> {
        let bytes = self.range(offset, len)?;
        allocation::try_reserve(out, len)?;
        out.extend_from_slice(bytes);
        Ok(())
    }

    fn read_into(&mut self, offset: u64, out: &mut [u8]) -> Result<()> {
        out.copy_from_slice(self.range(offset, out.len())?);
        Ok(())
    }

    fn resident(&self) -> Option<&[u8]> {
        Some(self.bytes)
    }
}

#[cfg(test)]
pub(crate) mod internals {
    use std::cell::RefCell;
    use std::io::{self, Cursor, Read, Seek, SeekFrom};
    use std::ops::Range;
    use std::rc::Rc;

    use crate::reader::FitsReader;
    use crate::reader::source::StreamSource;

    /// What a [`Counting`] cursor served: the byte range of each read and the seeks.
    #[derive(Debug, Default)]
    pub(crate) struct Fetches {
        pub(crate) ranges: Vec<Range<usize>>,
        pub(crate) seeks: usize,
    }

    impl Fetches {
        /// The bytes the reads served in all.
        pub(crate) fn bytes(&self) -> usize {
            self.ranges.iter().map(Range::len).sum()
        }
    }

    /// A cursor over bytes that records each read it serves and counts its seeks, so a
    /// test sees every fetch a stream source makes.
    #[derive(Debug)]
    pub(crate) struct Counting<'a> {
        inner: Cursor<&'a [u8]>,
        fetches: Rc<RefCell<Fetches>>,
    }

    impl<'a> Counting<'a> {
        pub(crate) fn new(bytes: &'a [u8]) -> Self {
            Self {
                inner: Cursor::new(bytes),
                fetches: Rc::default(),
            }
        }

        /// The record of what this cursor serves, shared, to read after the cursor moves
        /// into a reader.
        pub(crate) fn fetches(&self) -> Rc<RefCell<Fetches>> {
            Rc::clone(&self.fetches)
        }
    }

    impl Read for Counting<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let start = usize::try_from(self.inner.position()).unwrap();
            let count = self.inner.read(buffer)?;
            if count != 0 {
                self.fetches.borrow_mut().ranges.push(start..start + count);
            }
            Ok(count)
        }
    }

    impl Seek for Counting<'_> {
        fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
            self.fetches.borrow_mut().seeks += 1;
            self.inner.seek(position)
        }
    }

    /// A stream reader of bytes over a [`Counting`] cursor, scanned.
    #[derive(Debug)]
    pub(crate) struct CountedReader<'a> {
        pub(crate) reader: FitsReader<StreamSource<Counting<'a>>>,
        fetches: Rc<RefCell<Fetches>>,
        scanned: usize,
    }

    impl<'a> CountedReader<'a> {
        pub(crate) fn open(bytes: &'a [u8]) -> Self {
            let counting = Counting::new(bytes);
            let fetches = counting.fetches();
            let reader = FitsReader::open(counting).unwrap();
            let scanned = fetches.borrow().bytes();
            Self {
                reader,
                fetches,
                scanned,
            }
        }

        /// The bytes fetched since the scan.
        pub(crate) fn fetched(&self) -> usize {
            self.fetches.borrow().bytes() - self.scanned
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::fits_error::FitsError;
    use crate::reader::source::internals::Counting;
    use crate::reader::source::{Source, StreamSource};
    use std::assert_matches;

    const BYTES: [u8; 100] = {
        let mut bytes = [0; 100];
        let mut i = 0;
        while i < 100 {
            bytes[i] = i as u8;
            i += 1;
        }
        bytes
    };

    fn source() -> StreamSource<Counting<'static>> {
        StreamSource::new(Counting::new(&BYTES)).unwrap()
    }

    /// A range past the end is refused before the staging buffer grows for it, so a size a
    /// header claims leaves no capacity behind.
    #[test]
    fn slice_past_the_end_grows_no_staging() {
        let mut source = source();
        let mut scratch = Vec::new();
        assert_matches!(
            source.slice(98, 1 << 30, &mut scratch),
            Err(FitsError::UnexpectedEof)
        );
        assert_eq!(scratch.capacity(), 0);
        assert_eq!(source.slice(98, 2, &mut scratch).unwrap(), [98, 99]);
    }

    /// A read that starts where the last one ended does not seek: the length probe at
    /// the open seeks once, the read at 10 once, and the read at 15 not at all.
    #[test]
    fn read_after_a_read_does_not_seek() {
        let mut source = source();
        let mut out = Vec::new();
        source.read_append(10, 5, &mut out).unwrap();
        source.read_append(15, 5, &mut out).unwrap();
        assert_eq!(out, (10..20).collect::<Vec<u8>>());
        assert_eq!(source.inner.fetches().borrow().seeks, 2);
        assert_matches!(
            source.read_append(98, 5, &mut out),
            Err(FitsError::UnexpectedEof)
        );
    }
}
