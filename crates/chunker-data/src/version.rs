use std::fmt;

/// Minecraft Java Edition versions supported by chunker-worldgen, oldest first.
///
/// Versions are ordered, so code that depends on one reads `version >= McVersion::V26_4`. Hotfixes
/// that generate the same world share the tables of their release ([`McVersion::release`]) and
/// differ only in the data version and the server jar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum McVersion {
    V26_3,
    V26_4,
    V26_4_1,
}

impl McVersion {
    pub const LATEST: McVersion = McVersion::V26_4_1;
    pub const ALL: &'static [McVersion] = &[McVersion::V26_3, McVersion::V26_4, McVersion::V26_4_1];

    pub fn id(self) -> &'static str {
        match self {
            McVersion::V26_3 => "26.3",
            McVersion::V26_4 => "26.4",
            McVersion::V26_4_1 => "26.4.1",
        }
    }

    /// `SharedConstants.WORLD_VERSION` / chunk `DataVersion`.
    pub fn data_version(self) -> i32 {
        match self {
            McVersion::V26_3 => 5023,
            McVersion::V26_4 => 5136,
            McVersion::V26_4_1 => 5141,
        }
    }

    /// The version whose generator and block tables this one uses: itself, or for a hotfix the
    /// release it fixes.
    pub fn release(self) -> McVersion {
        match self {
            McVersion::V26_4_1 => McVersion::V26_4,
            v => v,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|v| v.id() == s)
    }

    pub fn from_data_version(data_version: i32) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|v| v.data_version() == data_version)
    }
}

impl fmt::Display for McVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookups_round_trip() {
        for &v in McVersion::ALL {
            assert_eq!(McVersion::parse(v.id()), Some(v));
            assert_eq!(McVersion::from_data_version(v.data_version()), Some(v));
            assert_eq!(v.release().release(), v.release());
        }
        assert!(McVersion::ALL.is_sorted());
        assert_eq!(McVersion::ALL.last(), Some(&McVersion::LATEST));
    }
}
