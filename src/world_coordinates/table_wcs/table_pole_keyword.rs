//! The two celestial-pole keywords, in their image and Table-22 spellings.
use crate::header_model::keywords;
use crate::keyword::Keyword;

/// One of the two celestial-pole keywords, `LONPOLEa` or `LATPOLEa`.
#[derive(Debug, Clone, Copy)]
pub(super) enum TablePoleKeyword {
    Longitude,
    Latitude,
}

impl TablePoleKeyword {
    pub(super) const BOTH: [Self; 2] = [Self::Longitude, Self::Latitude];

    pub(super) const fn table_root(self) -> &'static str {
        match self {
            Self::Longitude => "LONP",
            Self::Latitude => "LATP",
        }
    }

    pub(super) const fn image_root(self) -> Keyword {
        match self {
            Self::Longitude => keywords::LONPOLE,
            Self::Latitude => keywords::LATPOLE,
        }
    }
}
