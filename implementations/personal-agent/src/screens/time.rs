use chrono::{FixedOffset, Local};

use crate::domain::Timestamp;

#[derive(Clone, Copy, Default)]
pub enum ScreenZone {
    #[default]
    Local,
    Fixed(FixedOffset),
}

impl std::str::FromStr for ScreenZone {
    type Err = &'static str;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw {
            "local" => Ok(Self::Local),
            "UTC" => Ok(Self::Fixed(FixedOffset::east_opt(0).unwrap())),
            _ => raw
                .parse()
                .map(Self::Fixed)
                .map_err(|_| "Use local, UTC, or a UTC offset such as -03:00."),
        }
    }
}

impl ScreenZone {
    pub(super) fn date(self, at: Timestamp) -> String {
        self.format(at, "%a %-d %b")
    }

    pub(super) fn time(self, at: Timestamp) -> String {
        self.format(at, "%a %-d %b · %H:%M")
    }

    fn format(self, at: Timestamp, pattern: &str) -> String {
        match self {
            Self::Local => at.with_timezone(&Local).format(pattern).to_string(),
            Self::Fixed(offset) => at.with_timezone(&offset).format(pattern).to_string(),
        }
    }
}
