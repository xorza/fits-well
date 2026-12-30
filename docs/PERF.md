# Performance journal

How to measure, the numbers to compare with, and the ideas that were rejected or left open, with their
reasons. Never retry a rejected idea without new evidence. A kept idea is in its commit, with its
numbers.

## Measuring

- **Host**: a mobile AMD CPU, Linux, governor `performance`, boost on, `target-cpu=x86-64-v3` from
  `.cargo/config.toml`. The bench binary is pinned to one core with its SMT sibling idle, so a
  `parallel` case runs on one thread.
- **Noise floor** (A/A, 2026-10-25): integration cases move by at most 1.2 %. Atomic cases under 1 µs
  swing by up to 25 % between processes, as code and data alignment change. A change is kept when an
  integration case moves past 2 %, or an atomic one past its own A/A spread and an integration case
  agrees.
- **Code placement moves a case no commit touches**: `atomic/to_world/tpv` read +4 to +10 % in each
  run, and `atomic/to_pixel/tpv`, over the same polynomial, −0.1 %.

## Baseline

Medians at `a47d5b3`, 2026-10-25, a 6000 × 4000 frame. The `read_section` and `read_physical` benches
align their sections to whole tiles since, so their compressed cases do not compare with these.

| `integration/` case | plain | `rice_1` | `gzip_2` | `hcompress_1` |
|---|---:|---:|---:|---:|
| `read_image/slice/*/i16` | 6.60 ms | 87.2 ms | 179 ms | 406 ms |
| `read_image/stream/*/i16` | 12.7 ms | 91.8 ms | 185 ms | 410 ms |
| `write_image/memory/*/i16` | 9.64 ms | 81.0 ms | 311 ms | 684 ms |
| `write_image/file/*/i16` | 20.6 ms | 88.3 ms | 316 ms | 691 ms |

| `integration/` case | time |
|---|---:|
| `read_image/slice/plain/f32` | 12.4 ms |
| `verify_checksum/slice/plain/i16` | 2.34 ms |
| `read_table/slice/plain/catalog` | 1.86 ms |
| `read_table/slice/rice_1/catalog` | 14.8 ms |
| `read_ascii_table/slice/plain/catalog` | 17.5 ms |
| `write_table/memory/plain/catalog` | 1.79 ms |
| `write_ascii_table/memory/plain/catalog` | 92.8 ms |

## Rejected and open ideas

| Idea | Why it looked good | Result | Verdict |
|---|---|---|---|
| Rice v1: refill-once reader, block kind decided once | `rice::decode` 47 % | `read_image rice_1/i16` +3.8 %, `rice_1/f32` +8.1 % | rejected: `read` calls itself for reads past 56 bits, so it cannot inline |
| HCOMPRESS: skip zero words in `qtree_expand` | its byte scan for nonzero entries is the hottest loop of `qtree_decode` | `read_image hcompress_1` −1.6 %, `read_section` −2.1 % | rejected: within the noise floor |
| Plain encode: append without the zero fill of `resize` | `extend_be` fills, then overwrites | not tried: it needs `unsafe` code for about 5 % of a plain write | rejected |
| ASCII write: a faster `Fw.d`/`Ew.d` formatter | `dragon`/`grisu::format_exact` 35 % of `write_ascii_table` | not tried: an exact fixed-precision formatter is `core`'s own Grisu with Dragon fallback; a faster exact one is a large port | rejected for now |
| Noise: `u32` patterns for an f32 image's medians | selection 33 % of the quantizer; a row's `u64` patterns are 48 KB, past the 32 KB L1 | `atomic/quantize/f32` +20 %, `write_image/memory/rice_1/f32` +15 % | rejected |
| Stream reads: one swap of the whole run after its read, the code before `2c944d7` | the swap is a second pass through memory | `read_image/stream/plain/i16` 15.10 ms against 12.67 ms for a swap of each 256 KiB as it lands (16 % slower), all multi-byte types alike | rejected (`docs/design.md`, "A plain read lands in the buffer it returns") |
| Stream staging: 256 KiB chunks, not 1 MiB | the 1 MiB chunk exceeds the 512 KiB L2 | `read_physical/stream`, `verify_checksum/stream`: −2 % to +12 % | rejected |
| HCOMPRESS encode: all bit planes of a quadrant in one pass | `qtree_onebit` 34 %, `qtree_encode` 31 %: each plane reads the whole quadrant | not tried: a restructure of cfitsio's encoder for a codec writers seldom choose | rejected for now |
| Header index: a faster hasher than SipHash | `hash_one` + SipHash 13 % of `parse_header` | not tried: the keys come from untrusted files, and SipHash's random keys defend the index against crafted collisions | rejected |
| HCOMPRESS: branch-free sign bits in `dodecode` | the sign loop is `dodecode`'s 18 % of a decode | not tried: it must restore the byte reader's exact state afterwards, for a codec writers seldom choose | rejected for now |
| HCOMPRESS: a faster `hinv` | `hinv` 24 % of a decode | not tried: its rounding checks each coefficient for overflow, which the codec needs on untrusted streams | rejected |
| Quantizer: `has_null` as a fold | an `any` scan of each float tile | `atomic/quantize/f32` −3 %, `write_image rice_1/f32` −2 % to +4 % | rejected: no integration case agrees |
| Integer encode on the stored type, not a widened `i64` plane | widening `u8` to `i64` is 47 % of a PLIO write; the run scan reads 8 bytes a pixel | not tried: every integer codec encodes from the shared `i64` plane, so each would take four sample types | rejected for now |
| Null mask: its 0-or-1 check as a fold | an `any` scan of each mask tile | not tried: no bench reads a masked image | rejected for now |
| gzip: flate2's `zlib-rs` backend | inflate 31–58 % of a gzip read | `read_image/slice/gzip_2/i16` −26 %, `write_image/memory/gzip_2/i16` −22 %, `read_table_cells/slice/gzip_1/spectra` 63.2 → 1.37 ms (−98 %: its runs are distance-1 matches, which `miniz_oxide` copies a byte at a time); but `read_image gzip_2_lossless/f32` +11 %, `read_table gzip_2/catalog` +10 %, `write_image gzip_1/i16` +4 %, `atomic/decompress/gzip_2/i32` +85 %; its deflate splits blocks differently from `GzEncoder`, so `encode_matches_gz_encoder_with_one_scratch` fails | rejected: it regresses as many cases as it speeds up |
| Compressed sections: keep the decoded tiles the next section needs | `read_section/slice/hcompress_1/i16` 964 ms against 406 ms for `read_image`: a 10-row section cuts the 16-row tiles, so 8 sections decode 12 tiles for each 5 | not tried: a caller aligns its sections to `ImageReader::tiles()`, as lumos's `chunk_rows` does, and each tile decodes once | rejected (`docs/design.md`, "A section decodes the tiles it touches and keeps none for the next") |
