//! [`HduSelector`]: which HDU a read names.

/// Which HDU a read names: its 0-based position, or an extension by `EXTNAME` (case-insensitive)
/// and `EXTVER` and `EXTLEVEL` when given (each 1 where absent, §4.4.2.6). A primary HDU with no
/// `EXTNAME` is named `PRIMARY`, as astropy does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HduSelector<'a> {
    Index(usize),
    Extension {
        name: &'a str,
        version: Option<i64>,
        level: Option<i64>,
    },
}

impl From<usize> for HduSelector<'_> {
    fn from(index: usize) -> Self {
        Self::Index(index)
    }
}

impl<'a> From<&'a str> for HduSelector<'a> {
    fn from(name: &'a str) -> Self {
        Self::Extension {
            name,
            version: None,
            level: None,
        }
    }
}

impl<'a> From<(&'a str, i64)> for HduSelector<'a> {
    fn from((name, version): (&'a str, i64)) -> Self {
        Self::Extension {
            name,
            version: Some(version),
            level: None,
        }
    }
}
