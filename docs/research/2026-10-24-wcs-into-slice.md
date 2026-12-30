# WCS transforms into the caller's slice (2026-10-24)

Time per point on a mobile AMD CPU, `src/world_coordinates/bench.rs`, one 6000-point row a sample.
*Vec* returns a new `Vec` for each point and multiplies by the explicit inverse matrix; *slice* writes
into the caller's slice and solves with the matrix's LU factors.

| Case | Vec | slice |
|---|---:|---:|
| `to_world/tan` | 99.0 ns | 79.9 ns |
| `to_pixel/tan` | 95.6 ns | 91.7 ns |
| `to_world/linear` | 38.6 ns | 13.1 ns |
| `to_pixel/linear` | 33.8 ns | 45.4 ns |
| `to_world/spectral` | 26.6 ns | 10.1 ns |
| `to_pixel/spectral` | 20.9 ns | 11.8 ns |

- **For the cheap axes the allocation was most of the cost.**
- **`to_pixel/linear`, four coupled axes, is 34 % slower**: the LU solve is four dependent divisions,
  where the product with the inverse was one multiply-add pass. One or two axes do not show it.
