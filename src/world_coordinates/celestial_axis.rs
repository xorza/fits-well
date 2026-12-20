//! Which celestial coordinate a `CTYPEia` axis carries.

/// Which celestial coordinate an axis carries, per
/// [`Ctype::celestial_axis`](crate::world_coordinates::ctype::Ctype::celestial_axis).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CelestialAxis {
    Longitude,
    Latitude,
}
