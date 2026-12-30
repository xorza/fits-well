# What a compressed read holds, and what it costs (2026-10-24)

Measured on a mobile AMD CPU, flate2 1.1.10 with miniz_oxide 0.9.1, over `src/compression/bench.rs`.

- **A `flate2::read::GzDecoder` allocates 75 KB**: a 32 768-byte read buffer and the boxed
  `InflateState`, 43 296 bytes. One raw-deflate state a tile set replaced one of these a tile.
- **A stream's sections gain most from a checksum summed as they read**, 5 to 9 %, as the finish no
  longer reads the data unit again.
- **Summing a resident source between section decodes costs 16 %**: `read_compressed_section/slice/rice_1/i16`
  53.9 ms against 46.5. The sum ran on the calling thread between waves, so rayon's workers slept and
  woke for each. A resident source is summed at the finish, in place.
- **RICE's loop has to stay out of line**: inlined into `TileCodec::decode_ints`,
  `atomic/decompress/rice_1/i16` moved from 25.2 to 27.6 µs when another arm of that function
  changed.

## The bound

`tests/view_bytes.rs` and `tests/view_bytes_parallel.rs` hold `ImageReader::view_bytes` to the
allocator over every codec, from memory and from a stream.

- **On four workers** the peak never passes the figure.
- **On one worker**, over the order that grows each kept buffer once, the figure is the peak plus, for
  a container with a gzip column, the room the 64 KiB inflate bound leaves, and, from a stream, at
  most the 2 880-byte block the header scan left in the staging buffer.
