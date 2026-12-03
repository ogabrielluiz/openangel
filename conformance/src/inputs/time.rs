use clap::ValueEnum;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum, serde::Serialize, serde::Deserialize)]
pub enum TimeField {
    UseBy,
    AskBy,
    DecideBy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum, serde::Serialize, serde::Deserialize)]
pub enum TimeForm {
    Whole,
    OneDigit,
    TwoDigits,
    ThreeDigits,
    FourDigits,
    LowerT,
    LowerZ,
    Offset,
    Second60,
    NoZ,
    BadDate,
}

impl TimeForm {
    pub fn valid(self) -> bool {
        matches!(
            self,
            Self::Whole | Self::OneDigit | Self::TwoDigits | Self::ThreeDigits
        )
    }

    pub fn write(self, at: chrono::DateTime<chrono::Utc>) -> String {
        let whole = at.format("%Y-%m-%dT%H:%M:%S").to_string();
        match self {
            Self::Whole => format!("{whole}Z"),
            Self::OneDigit => format!("{whole}.2Z"),
            Self::TwoDigits => format!("{whole}.25Z"),
            Self::ThreeDigits => format!("{whole}.250Z"),
            Self::FourDigits => format!("{whole}.2500Z"),
            Self::LowerT => format!("{}Z", whole.replace('T', "t")),
            Self::LowerZ => format!("{whole}z"),
            Self::Offset => format!("{whole}+00:00"),
            Self::Second60 => format!("{}60Z", &whole[..17]),
            Self::NoZ => whole,
            Self::BadDate => format!("{}-02-30T12:00:05Z", &whole[..4]),
        }
    }
}
