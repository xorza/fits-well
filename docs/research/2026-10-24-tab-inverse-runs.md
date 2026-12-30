# The `-TAB` inverse over monotonic runs (2026-10-24)

Time per point on a mobile AMD CPU, a `WAVE-TAB` axis over a 100 000-entry monotonic index.

| Case | scan of the intervals | binary search of the runs |
|---|---:|---:|
| `to_world/tabular` | 85.6 ns | 67.5 ns |
| `to_pixel/tabular` | 79 µs | 71.4 ns |

- **The scan costs O(K) a point, a run search O(R·log(K/R)) for R runs**, one here, so the inverse is
  as fast as the forward.
- **The result is the scan's**: the first interval in array order that holds the point.
- **A coupled table's inverse skips the cells whose corners cannot hold the point.** With a budget
  spent on each cell, a point past 2¹⁸ cells of a two-axis table was `WcsNoConvergence`.
