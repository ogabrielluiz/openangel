use rusqlite::{
    ToSql,
    types::{FromSql, FromSqlError, FromSqlResult, ToSqlOutput, ValueRef},
};

use super::*;

macro_rules! text_sql {
    ($type:ty, $parse:expr) => {
        impl ToSql for $type {
            fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
                Ok(ToSqlOutput::Borrowed(ValueRef::Text(
                    self.as_str().as_bytes(),
                )))
            }
        }

        impl FromSql for $type {
            fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
                $parse(value).ok_or_else(|| FromSqlError::Other("invalid stored text".into()))
            }
        }
    };
    ($type:ty) => {
        text_sql!($type, |value: ValueRef<'_>| value
            .as_str()
            .ok()
            .and_then(|text| Self::parse(text.to_owned())));
    };
}

text_sql!(ClientId);
text_sql!(RequestId);
text_sql!(PermissionId);
text_sql!(Line);
text_sql!(Question);
text_sql!(Purpose);
text_sql!(Account);
text_sql!(AnswerText);
text_sql!(ReturnAddress, |value: ValueRef<'_>| value
    .as_str()
    .ok()
    .and_then(Self::parse));
text_sql!(Author, |value: ValueRef<'_>| value
    .as_str()
    .ok()
    .and_then(|text| Self::try_from(text.to_owned()).ok()));

impl ToSql for HoldReason {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(serde_json::to_string(self)
            .expect("reason serializes")
            .into())
    }
}

impl FromSql for HoldReason {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        serde_json::from_str(value.as_str()?).map_err(|error| FromSqlError::Other(error.into()))
    }
}

impl ToSql for Period {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        self.0.to_sql()
    }
}

impl FromSql for Period {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        Self::try_from(i64::column_result(value)?)
            .map_err(|error| FromSqlError::Other(error.into()))
    }
}

impl ToSql for VersionNumber {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        self.0.to_sql()
    }
}

impl FromSql for VersionNumber {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        u32::column_result(value).map(Self)
    }
}

impl ToSql for ConnectionState {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        match self {
            Self::AwaitingFirstRead => Ok(ToSqlOutput::Borrowed(ValueRef::Null)),
            Self::Connected { highest_received } => highest_received.to_sql(),
        }
    }
}

impl FromSql for ConnectionState {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        Ok(match Option::<VersionNumber>::column_result(value)? {
            Some(highest_received) => Self::Connected { highest_received },
            None => Self::AwaitingFirstRead,
        })
    }
}
