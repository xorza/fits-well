//! Typed time coordinates (§9).
//!
//! FITS ISO-8601 datetimes and `J`/`B` epochs → MJD, time-scale declarations, and a
//! [`Frame`](frame::Frame) over a header's time keywords, the PHASE forms included. Conversion
//! between declared time frames needs external ephemeris and Earth-orientation data and is
//! outside this crate.

pub(crate) mod axis;
#[cfg(feature = "internals")]
pub(crate) mod bench;
pub(crate) mod bounds;
pub(crate) mod coordinate;
pub(crate) mod datetime;
pub(crate) mod frame;
pub(crate) mod mjd;
pub(crate) mod phase_axis;
pub(crate) mod reference_position;
pub(crate) mod scale;
pub(crate) mod time_axis_kind;
pub(crate) mod unit;
