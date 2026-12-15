//! `jiff` representations of time-related logical types.

use std::collections::BTreeSet;

use proc_macro2::TokenStream;
use quote::quote;

use crate::schema::{LogicalType, SchemaNode};

use super::{Helper, SerdeWith, TimeWrapper, Wire, build_wrapper, direct_logical};

/// The bare `jiff` type a logical type maps to in direct positions.
pub(super) fn direct_type(kind: LogicalType) -> Option<TokenStream> {
    match kind {
        LogicalType::Date => Some(quote!(jiff::civil::Date)),
        LogicalType::TimeMillis | LogicalType::TimeMicros => Some(quote!(jiff::civil::Time)),
        LogicalType::TimestampMillis
        | LogicalType::TimestampMicros
        | LogicalType::TimestampNanos => Some(quote!(jiff::Timestamp)),
        LogicalType::LocalTimestampMillis
        | LogicalType::LocalTimestampMicros
        | LogicalType::LocalTimestampNanos => Some(quote!(jiff::civil::DateTime)),
        _ => None,
    }
}

/// The display name of the bare `jiff` type a logical type maps to.
pub(super) fn type_name(kind: LogicalType) -> Option<&'static str> {
    match kind {
        LogicalType::Date => Some("Date"),
        LogicalType::TimeMillis | LogicalType::TimeMicros => Some("Time"),
        LogicalType::TimestampMillis
        | LogicalType::TimestampMicros
        | LogicalType::TimestampNanos => Some("Timestamp"),
        LogicalType::LocalTimestampMillis
        | LogicalType::LocalTimestampMicros
        | LogicalType::LocalTimestampNanos => Some("DateTime"),
        _ => None,
    }
}

/// The field-level `serde(with = "...")` adapter of a schema under
/// `RustTime::Jiff`, when it is a logical type or a nullable logical type.
pub(super) fn serde_with(node: &SchemaNode) -> Option<SerdeWith> {
    let (kind, optional) = direct_logical(node)?;
    logical_serde(kind, optional)
}

fn logical_serde(kind: LogicalType, optional: bool) -> Option<SerdeWith> {
    let (path, helper) = match (kind, optional) {
        (LogicalType::Date, false) => ("__avrox_time::date", Some(Helper::Date)),
        (LogicalType::Date, true) => ("__avrox_time::date_option", Some(Helper::DateOption)),
        (LogicalType::TimeMillis, false) => ("__avrox_time::time_millis", Some(Helper::TimeMillis)),
        (LogicalType::TimeMillis, true) => (
            "__avrox_time::time_millis_option",
            Some(Helper::TimeMillisOption),
        ),
        (LogicalType::TimeMicros, false) => ("__avrox_time::time_micros", Some(Helper::TimeMicros)),
        (LogicalType::TimeMicros, true) => (
            "__avrox_time::time_micros_option",
            Some(Helper::TimeMicrosOption),
        ),
        (LogicalType::TimestampMillis, false) => (
            "__avrox_time::timestamp_millis",
            Some(Helper::TimestampMillis),
        ),
        (LogicalType::TimestampMillis, true) => (
            "__avrox_time::timestamp_millis_option",
            Some(Helper::TimestampMillisOption),
        ),
        (LogicalType::TimestampMicros, false) => (
            "__avrox_time::timestamp_micros",
            Some(Helper::TimestampMicros),
        ),
        (LogicalType::TimestampMicros, true) => (
            "__avrox_time::timestamp_micros_option",
            Some(Helper::TimestampMicrosOption),
        ),
        (LogicalType::TimestampNanos, false) => (
            "__avrox_time::timestamp_nanos",
            Some(Helper::TimestampNanos),
        ),
        (LogicalType::TimestampNanos, true) => (
            "__avrox_time::timestamp_nanos_option",
            Some(Helper::TimestampNanosOption),
        ),
        (LogicalType::LocalTimestampMillis, false) => (
            "__avrox_time::local_timestamp_millis",
            Some(Helper::LocalTimestampMillis),
        ),
        (LogicalType::LocalTimestampMillis, true) => (
            "__avrox_time::local_timestamp_millis_option",
            Some(Helper::LocalTimestampMillisOption),
        ),
        (LogicalType::LocalTimestampMicros, false) => (
            "__avrox_time::local_timestamp_micros",
            Some(Helper::LocalTimestampMicros),
        ),
        (LogicalType::LocalTimestampMicros, true) => (
            "__avrox_time::local_timestamp_micros_option",
            Some(Helper::LocalTimestampMicrosOption),
        ),
        (LogicalType::LocalTimestampNanos, false) => (
            "__avrox_time::local_timestamp_nanos",
            Some(Helper::LocalTimestampNanos),
        ),
        (LogicalType::LocalTimestampNanos, true) => (
            "__avrox_time::local_timestamp_nanos_option",
            Some(Helper::LocalTimestampNanosOption),
        ),
        _ => return None,
    };
    Some(SerdeWith { path, helper })
}

/// The wrappers for the wall-clock values of `RustTime::Jiff`.
fn wall_clock_wrapper(kind: LogicalType) -> Option<TimeWrapper> {
    let (name, inner, wire, serialize, deserialize) = match kind {
        LogicalType::Date => (
            "Date",
            quote!(jiff::civil::Date),
            Wire::I32,
            quote! {
                i32::try_from(
                    self.0
                        .duration_since(jiff::civil::Date::constant(1970, 1, 1))
                        .as_secs()
                        / 86_400,
                )
                .ok()
            },
            quote! {
                i64::from(v).checked_mul(24).and_then(|hours| {
                    jiff::civil::Date::constant(1970, 1, 1)
                        .checked_add(jiff::SignedDuration::from_hours(hours))
                        .ok()
                })
            },
        ),
        LogicalType::TimeMillis => (
            "TimeMillis",
            quote!(jiff::civil::Time),
            Wire::I32,
            quote! {
                {
                    let millis = i64::from(self.0.hour()) * 3_600_000
                        + i64::from(self.0.minute()) * 60_000
                        + i64::from(self.0.second()) * 1_000
                        + i64::from(self.0.subsec_nanosecond()) / 1_000_000;
                    i32::try_from(millis).ok()
                }
            },
            quote! {
                if !(0..86_400_000).contains(&v) {
                    None
                } else {
                    let seconds = v / 1_000;
                    let nanos = (v % 1_000) * 1_000_000;
                    jiff::civil::Time::new(
                        (seconds / 3_600) as i8,
                        ((seconds % 3_600) / 60) as i8,
                        (seconds % 60) as i8,
                        nanos,
                    )
                    .ok()
                }
            },
        ),
        LogicalType::TimeMicros => (
            "TimeMicros",
            quote!(jiff::civil::Time),
            Wire::I64,
            quote! {
                {
                    let micros = i64::from(self.0.hour()) * 3_600_000_000
                        + i64::from(self.0.minute()) * 60_000_000
                        + i64::from(self.0.second()) * 1_000_000
                        + i64::from(self.0.subsec_nanosecond()) / 1_000;
                    Some(micros)
                }
            },
            quote! {
                if !(0..86_400_000_000).contains(&v) {
                    None
                } else {
                    let seconds = v / 1_000_000;
                    let nanos = ((v % 1_000_000) * 1_000) as i32;
                    jiff::civil::Time::new(
                        (seconds / 3_600) as i8,
                        ((seconds % 3_600) / 60) as i8,
                        (seconds % 60) as i8,
                        nanos,
                    )
                    .ok()
                }
            },
        ),
        _ => return None,
    };
    Some(build_wrapper(
        name,
        kind,
        inner,
        wire,
        serialize,
        deserialize,
    ))
}

/// The wrappers for the instants of `RustTime::Jiff`.
fn timestamp_wrapper(kind: LogicalType) -> Option<TimeWrapper> {
    let (name, inner, wire, serialize, deserialize) = match kind {
        LogicalType::TimestampMillis => (
            "TimestampMillis",
            quote!(jiff::Timestamp),
            Wire::I64,
            quote! { Some(self.0.as_millisecond()) },
            quote! { jiff::Timestamp::from_millisecond(v).ok() },
        ),
        LogicalType::TimestampMicros => (
            "TimestampMicros",
            quote!(jiff::Timestamp),
            Wire::I64,
            quote! { Some(self.0.as_microsecond()) },
            quote! { jiff::Timestamp::from_microsecond(v).ok() },
        ),
        LogicalType::TimestampNanos => (
            "TimestampNanos",
            quote!(jiff::Timestamp),
            Wire::I64,
            quote! { i64::try_from(self.0.as_nanosecond()).ok() },
            quote! { jiff::Timestamp::from_nanosecond(i128::from(v)).ok() },
        ),
        LogicalType::LocalTimestampMillis => (
            "LocalTimestampMillis",
            quote!(jiff::civil::DateTime),
            Wire::I64,
            quote! {
                jiff::tz::Offset::UTC
                    .to_timestamp(self.0)
                    .ok()
                    .map(|timestamp| timestamp.as_millisecond())
            },
            quote! {
                jiff::Timestamp::from_millisecond(v)
                    .ok()
                    .map(|timestamp| jiff::tz::Offset::UTC.to_datetime(timestamp))
            },
        ),
        LogicalType::LocalTimestampMicros => (
            "LocalTimestampMicros",
            quote!(jiff::civil::DateTime),
            Wire::I64,
            quote! {
                jiff::tz::Offset::UTC
                    .to_timestamp(self.0)
                    .ok()
                    .map(|timestamp| timestamp.as_microsecond())
            },
            quote! {
                jiff::Timestamp::from_microsecond(v)
                    .ok()
                    .map(|timestamp| jiff::tz::Offset::UTC.to_datetime(timestamp))
            },
        ),
        LogicalType::LocalTimestampNanos => (
            "LocalTimestampNanos",
            quote!(jiff::civil::DateTime),
            Wire::I64,
            quote! {
                jiff::tz::Offset::UTC
                    .to_timestamp(self.0)
                    .ok()
                    .and_then(|timestamp| i64::try_from(timestamp.as_nanosecond()).ok())
            },
            quote! {
                jiff::Timestamp::from_nanosecond(i128::from(v))
                    .ok()
                    .map(|timestamp| jiff::tz::Offset::UTC.to_datetime(timestamp))
            },
        ),
        _ => return None,
    };
    Some(build_wrapper(
        name,
        kind,
        inner,
        wire,
        serialize,
        deserialize,
    ))
}

/// The wrapper for any time-related logical type.
pub(super) fn wrapper(kind: LogicalType) -> Option<TimeWrapper> {
    wall_clock_wrapper(kind).or_else(|| timestamp_wrapper(kind))
}

/// Renders the local `__avrox_time` module with the requested adapters.
pub(super) fn helper_module(helpers: &BTreeSet<Helper>) -> Option<TokenStream> {
    if helpers.is_empty() {
        return None;
    }
    let date =
        (helpers.contains(&Helper::Date) || helpers.contains(&Helper::DateOption)).then(date);
    let date_option = helpers.contains(&Helper::DateOption).then(date_option);
    let time_millis = (helpers.contains(&Helper::TimeMillis)
        || helpers.contains(&Helper::TimeMillisOption))
    .then(time_millis);
    let time_millis_option = helpers
        .contains(&Helper::TimeMillisOption)
        .then(time_millis_option);
    let time_micros = (helpers.contains(&Helper::TimeMicros)
        || helpers.contains(&Helper::TimeMicrosOption))
    .then(time_micros);
    let time_micros_option = helpers
        .contains(&Helper::TimeMicrosOption)
        .then(time_micros_option);
    let timestamp_millis = (helpers.contains(&Helper::TimestampMillis)
        || helpers.contains(&Helper::TimestampMillisOption))
    .then(timestamp_millis);
    let timestamp_millis_option = helpers
        .contains(&Helper::TimestampMillisOption)
        .then(timestamp_millis_option);
    let timestamp_micros = (helpers.contains(&Helper::TimestampMicros)
        || helpers.contains(&Helper::TimestampMicrosOption))
    .then(timestamp_micros);
    let timestamp_micros_option = helpers
        .contains(&Helper::TimestampMicrosOption)
        .then(timestamp_micros_option);
    let timestamp_nanos = (helpers.contains(&Helper::TimestampNanos)
        || helpers.contains(&Helper::TimestampNanosOption))
    .then(timestamp_nanos);
    let timestamp_nanos_option = helpers
        .contains(&Helper::TimestampNanosOption)
        .then(timestamp_nanos_option);
    let local_timestamp_millis = (helpers.contains(&Helper::LocalTimestampMillis)
        || helpers.contains(&Helper::LocalTimestampMillisOption))
    .then(local_timestamp_millis);
    let local_timestamp_millis_option = helpers
        .contains(&Helper::LocalTimestampMillisOption)
        .then(local_timestamp_millis_option);
    let local_timestamp_micros = (helpers.contains(&Helper::LocalTimestampMicros)
        || helpers.contains(&Helper::LocalTimestampMicrosOption))
    .then(local_timestamp_micros);
    let local_timestamp_micros_option = helpers
        .contains(&Helper::LocalTimestampMicrosOption)
        .then(local_timestamp_micros_option);
    let local_timestamp_nanos = (helpers.contains(&Helper::LocalTimestampNanos)
        || helpers.contains(&Helper::LocalTimestampNanosOption))
    .then(local_timestamp_nanos);
    let local_timestamp_nanos_option = helpers
        .contains(&Helper::LocalTimestampNanosOption)
        .then(local_timestamp_nanos_option);
    Some(quote! {
        #[allow(dead_code)]
        mod __avrox_time {
            #date
            #date_option
            #time_millis
            #time_millis_option
            #time_micros
            #time_micros_option
            #timestamp_millis
            #timestamp_millis_option
            #timestamp_micros
            #timestamp_micros_option
            #timestamp_nanos
            #timestamp_nanos_option
            #local_timestamp_millis
            #local_timestamp_millis_option
            #local_timestamp_micros
            #local_timestamp_micros_option
            #local_timestamp_nanos
            #local_timestamp_nanos_option
        }
    })
}

fn date() -> TokenStream {
    quote! {
        pub(crate) mod date {
            pub(super) fn days(value: &jiff::civil::Date) -> Option<i32> {
                i32::try_from(
                    value
                        .duration_since(jiff::civil::Date::constant(1970, 1, 1))
                        .as_secs()
                        / 86_400,
                )
                .ok()
            }

            fn from_days(value: i32) -> Option<jiff::civil::Date> {
                let hours = i64::from(value).checked_mul(24)?;
                jiff::civil::Date::constant(1970, 1, 1)
                    .checked_add(jiff::SignedDuration::from_hours(hours))
                    .ok()
            }

            pub(crate) fn serialize<S: serde::Serializer>(
                value: &jiff::civil::Date,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                serializer.serialize_i32(
                    days(value)
                        .ok_or_else(|| serde::ser::Error::custom("value out of range"))?,
                )
            }

            pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<jiff::civil::Date, D::Error> {
                struct Visitor;

                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = jiff::civil::Date;

                    fn expecting(
                        &self,
                        formatter: &mut std::fmt::Formatter,
                    ) -> std::fmt::Result {
                        formatter.write_str("an Avro `date` value")
                    }

                    fn visit_i32<E: serde::de::Error>(
                        self,
                        value: i32,
                    ) -> Result<Self::Value, E> {
                        from_days(value).ok_or_else(|| E::custom("value out of range"))
                    }
                }

                deserializer.deserialize_i32(Visitor)
            }
        }
    }
}

fn date_option() -> TokenStream {
    quote! {
        pub(crate) mod date_option {
            pub(crate) fn serialize<S: serde::Serializer>(
                value: &Option<jiff::civil::Date>,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                match value {
                    Some(value) => serializer.serialize_some(
                        &super::date::days(value)
                            .ok_or_else(|| serde::ser::Error::custom("value out of range"))?,
                    ),
                    None => serializer.serialize_none(),
                }
            }

            pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<Option<jiff::civil::Date>, D::Error> {
                struct Visitor;

                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = Option<jiff::civil::Date>;

                    fn expecting(
                        &self,
                        formatter: &mut std::fmt::Formatter,
                    ) -> std::fmt::Result {
                        formatter.write_str("an Avro `date` value or null")
                    }

                    fn visit_some<D: serde::Deserializer<'de>>(
                        self,
                        deserializer: D,
                    ) -> Result<Self::Value, D::Error> {
                        super::date::deserialize(deserializer).map(Some)
                    }

                    fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                        Ok(None)
                    }

                    fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                        Ok(None)
                    }
                }

                deserializer.deserialize_option(Visitor)
            }
        }
    }
}

fn time_millis() -> TokenStream {
    quote! {
        pub(crate) mod time_millis {
            pub(super) fn millis(value: &jiff::civil::Time) -> Option<i32> {
                let millis = i64::from(value.hour()) * 3_600_000
                    + i64::from(value.minute()) * 60_000
                    + i64::from(value.second()) * 1_000
                    + i64::from(value.subsec_nanosecond()) / 1_000_000;
                i32::try_from(millis).ok()
            }

            fn from_millis(value: i32) -> Option<jiff::civil::Time> {
                if !(0..86_400_000).contains(&value) {
                    return None;
                }
                let seconds = value / 1_000;
                let nanos = (value % 1_000) * 1_000_000;
                jiff::civil::Time::new(
                    (seconds / 3_600) as i8,
                    ((seconds % 3_600) / 60) as i8,
                    (seconds % 60) as i8,
                    nanos,
                )
                .ok()
            }

            pub(crate) fn serialize<S: serde::Serializer>(
                value: &jiff::civil::Time,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                serializer.serialize_i32(
                    millis(value)
                        .ok_or_else(|| serde::ser::Error::custom("value out of range"))?,
                )
            }

            pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<jiff::civil::Time, D::Error> {
                struct Visitor;

                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = jiff::civil::Time;

                    fn expecting(
                        &self,
                        formatter: &mut std::fmt::Formatter,
                    ) -> std::fmt::Result {
                        formatter.write_str("an Avro `time-millis` value")
                    }

                    fn visit_i32<E: serde::de::Error>(
                        self,
                        value: i32,
                    ) -> Result<Self::Value, E> {
                        from_millis(value).ok_or_else(|| E::custom("value out of range"))
                    }
                }

                deserializer.deserialize_i32(Visitor)
            }
        }
    }
}

fn time_millis_option() -> TokenStream {
    quote! {
        pub(crate) mod time_millis_option {
            pub(crate) fn serialize<S: serde::Serializer>(
                value: &Option<jiff::civil::Time>,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                match value {
                    Some(value) => serializer.serialize_some(
                        &super::time_millis::millis(value)
                            .ok_or_else(|| serde::ser::Error::custom("value out of range"))?,
                    ),
                    None => serializer.serialize_none(),
                }
            }

            pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<Option<jiff::civil::Time>, D::Error> {
                struct Visitor;

                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = Option<jiff::civil::Time>;

                    fn expecting(
                        &self,
                        formatter: &mut std::fmt::Formatter,
                    ) -> std::fmt::Result {
                        formatter.write_str("an Avro `time-millis` value or null")
                    }

                    fn visit_some<D: serde::Deserializer<'de>>(
                        self,
                        deserializer: D,
                    ) -> Result<Self::Value, D::Error> {
                        super::time_millis::deserialize(deserializer).map(Some)
                    }

                    fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                        Ok(None)
                    }

                    fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                        Ok(None)
                    }
                }

                deserializer.deserialize_option(Visitor)
            }
        }
    }
}

fn time_micros() -> TokenStream {
    quote! {
        pub(crate) mod time_micros {
            pub(super) fn micros(value: &jiff::civil::Time) -> Option<i64> {
                Some(
                    i64::from(value.hour()) * 3_600_000_000
                        + i64::from(value.minute()) * 60_000_000
                        + i64::from(value.second()) * 1_000_000
                        + i64::from(value.subsec_nanosecond()) / 1_000,
                )
            }

            fn from_micros(value: i64) -> Option<jiff::civil::Time> {
                if !(0..86_400_000_000).contains(&value) {
                    return None;
                }
                let seconds = value / 1_000_000;
                let nanos = ((value % 1_000_000) * 1_000) as i32;
                jiff::civil::Time::new(
                    (seconds / 3_600) as i8,
                    ((seconds % 3_600) / 60) as i8,
                    (seconds % 60) as i8,
                    nanos,
                )
                .ok()
            }

            pub(crate) fn serialize<S: serde::Serializer>(
                value: &jiff::civil::Time,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                serializer.serialize_i64(
                    micros(value)
                        .ok_or_else(|| serde::ser::Error::custom("value out of range"))?,
                )
            }

            pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<jiff::civil::Time, D::Error> {
                struct Visitor;

                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = jiff::civil::Time;

                    fn expecting(
                        &self,
                        formatter: &mut std::fmt::Formatter,
                    ) -> std::fmt::Result {
                        formatter.write_str("an Avro `time-micros` value")
                    }

                    fn visit_i64<E: serde::de::Error>(
                        self,
                        value: i64,
                    ) -> Result<Self::Value, E> {
                        from_micros(value).ok_or_else(|| E::custom("value out of range"))
                    }
                }

                deserializer.deserialize_i64(Visitor)
            }
        }
    }
}

fn time_micros_option() -> TokenStream {
    quote! {
        pub(crate) mod time_micros_option {
            pub(crate) fn serialize<S: serde::Serializer>(
                value: &Option<jiff::civil::Time>,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                match value {
                    Some(value) => serializer.serialize_some(
                        &super::time_micros::micros(value)
                            .ok_or_else(|| serde::ser::Error::custom("value out of range"))?,
                    ),
                    None => serializer.serialize_none(),
                }
            }

            pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<Option<jiff::civil::Time>, D::Error> {
                struct Visitor;

                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = Option<jiff::civil::Time>;

                    fn expecting(
                        &self,
                        formatter: &mut std::fmt::Formatter,
                    ) -> std::fmt::Result {
                        formatter.write_str("an Avro `time-micros` value or null")
                    }

                    fn visit_some<D: serde::Deserializer<'de>>(
                        self,
                        deserializer: D,
                    ) -> Result<Self::Value, D::Error> {
                        super::time_micros::deserialize(deserializer).map(Some)
                    }

                    fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                        Ok(None)
                    }

                    fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                        Ok(None)
                    }
                }

                deserializer.deserialize_option(Visitor)
            }
        }
    }
}

fn timestamp_millis() -> TokenStream {
    quote! {
        pub(crate) mod timestamp_millis {
            pub(super) fn millis(value: &jiff::Timestamp) -> i64 {
                value.as_millisecond()
            }

            fn from_millis(value: i64) -> Option<jiff::Timestamp> {
                jiff::Timestamp::from_millisecond(value).ok()
            }

            pub(crate) fn serialize<S: serde::Serializer>(
                value: &jiff::Timestamp,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                serializer.serialize_i64(millis(value))
            }

            pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<jiff::Timestamp, D::Error> {
                struct Visitor;

                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = jiff::Timestamp;

                    fn expecting(
                        &self,
                        formatter: &mut std::fmt::Formatter,
                    ) -> std::fmt::Result {
                        formatter.write_str("an Avro `timestamp-millis` value")
                    }

                    fn visit_i64<E: serde::de::Error>(
                        self,
                        value: i64,
                    ) -> Result<Self::Value, E> {
                        from_millis(value).ok_or_else(|| E::custom("value out of range"))
                    }
                }

                deserializer.deserialize_i64(Visitor)
            }
        }
    }
}

fn timestamp_millis_option() -> TokenStream {
    quote! {
        pub(crate) mod timestamp_millis_option {
            pub(crate) fn serialize<S: serde::Serializer>(
                value: &Option<jiff::Timestamp>,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                match value {
                    Some(value) => {
                        serializer.serialize_some(&super::timestamp_millis::millis(value))
                    }
                    None => serializer.serialize_none(),
                }
            }

            pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<Option<jiff::Timestamp>, D::Error> {
                struct Visitor;

                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = Option<jiff::Timestamp>;

                    fn expecting(
                        &self,
                        formatter: &mut std::fmt::Formatter,
                    ) -> std::fmt::Result {
                        formatter.write_str("an Avro `timestamp-millis` value or null")
                    }

                    fn visit_some<D: serde::Deserializer<'de>>(
                        self,
                        deserializer: D,
                    ) -> Result<Self::Value, D::Error> {
                        super::timestamp_millis::deserialize(deserializer).map(Some)
                    }

                    fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                        Ok(None)
                    }

                    fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                        Ok(None)
                    }
                }

                deserializer.deserialize_option(Visitor)
            }
        }
    }
}

fn timestamp_micros() -> TokenStream {
    quote! {
        pub(crate) mod timestamp_micros {
            pub(super) fn micros(value: &jiff::Timestamp) -> i64 {
                value.as_microsecond()
            }

            fn from_micros(value: i64) -> Option<jiff::Timestamp> {
                jiff::Timestamp::from_microsecond(value).ok()
            }

            pub(crate) fn serialize<S: serde::Serializer>(
                value: &jiff::Timestamp,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                serializer.serialize_i64(micros(value))
            }

            pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<jiff::Timestamp, D::Error> {
                struct Visitor;

                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = jiff::Timestamp;

                    fn expecting(
                        &self,
                        formatter: &mut std::fmt::Formatter,
                    ) -> std::fmt::Result {
                        formatter.write_str("an Avro `timestamp-micros` value")
                    }

                    fn visit_i64<E: serde::de::Error>(
                        self,
                        value: i64,
                    ) -> Result<Self::Value, E> {
                        from_micros(value).ok_or_else(|| E::custom("value out of range"))
                    }
                }

                deserializer.deserialize_i64(Visitor)
            }
        }
    }
}

fn timestamp_micros_option() -> TokenStream {
    quote! {
        pub(crate) mod timestamp_micros_option {
            pub(crate) fn serialize<S: serde::Serializer>(
                value: &Option<jiff::Timestamp>,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                match value {
                    Some(value) => {
                        serializer.serialize_some(&super::timestamp_micros::micros(value))
                    }
                    None => serializer.serialize_none(),
                }
            }

            pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<Option<jiff::Timestamp>, D::Error> {
                struct Visitor;

                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = Option<jiff::Timestamp>;

                    fn expecting(
                        &self,
                        formatter: &mut std::fmt::Formatter,
                    ) -> std::fmt::Result {
                        formatter.write_str("an Avro `timestamp-micros` value or null")
                    }

                    fn visit_some<D: serde::Deserializer<'de>>(
                        self,
                        deserializer: D,
                    ) -> Result<Self::Value, D::Error> {
                        super::timestamp_micros::deserialize(deserializer).map(Some)
                    }

                    fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                        Ok(None)
                    }

                    fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                        Ok(None)
                    }
                }

                deserializer.deserialize_option(Visitor)
            }
        }
    }
}

fn timestamp_nanos() -> TokenStream {
    quote! {
        pub(crate) mod timestamp_nanos {
            pub(super) fn nanos(value: &jiff::Timestamp) -> Option<i64> {
                i64::try_from(value.as_nanosecond()).ok()
            }

            fn from_nanos(value: i64) -> Option<jiff::Timestamp> {
                jiff::Timestamp::from_nanosecond(i128::from(value)).ok()
            }

            pub(crate) fn serialize<S: serde::Serializer>(
                value: &jiff::Timestamp,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                serializer.serialize_i64(
                    nanos(value).ok_or_else(|| serde::ser::Error::custom("value out of range"))?,
                )
            }

            pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<jiff::Timestamp, D::Error> {
                struct Visitor;

                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = jiff::Timestamp;

                    fn expecting(
                        &self,
                        formatter: &mut std::fmt::Formatter,
                    ) -> std::fmt::Result {
                        formatter.write_str("an Avro `timestamp-nanos` value")
                    }

                    fn visit_i64<E: serde::de::Error>(
                        self,
                        value: i64,
                    ) -> Result<Self::Value, E> {
                        from_nanos(value).ok_or_else(|| E::custom("value out of range"))
                    }
                }

                deserializer.deserialize_i64(Visitor)
            }
        }
    }
}

fn timestamp_nanos_option() -> TokenStream {
    quote! {
        pub(crate) mod timestamp_nanos_option {
            pub(crate) fn serialize<S: serde::Serializer>(
                value: &Option<jiff::Timestamp>,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                match value {
                    Some(value) => serializer.serialize_some(
                        &super::timestamp_nanos::nanos(value)
                            .ok_or_else(|| serde::ser::Error::custom("value out of range"))?,
                    ),
                    None => serializer.serialize_none(),
                }
            }

            pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<Option<jiff::Timestamp>, D::Error> {
                struct Visitor;

                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = Option<jiff::Timestamp>;

                    fn expecting(
                        &self,
                        formatter: &mut std::fmt::Formatter,
                    ) -> std::fmt::Result {
                        formatter.write_str("an Avro `timestamp-nanos` value or null")
                    }

                    fn visit_some<D: serde::Deserializer<'de>>(
                        self,
                        deserializer: D,
                    ) -> Result<Self::Value, D::Error> {
                        super::timestamp_nanos::deserialize(deserializer).map(Some)
                    }

                    fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                        Ok(None)
                    }

                    fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                        Ok(None)
                    }
                }

                deserializer.deserialize_option(Visitor)
            }
        }
    }
}

fn local_timestamp_millis() -> TokenStream {
    quote! {
        pub(crate) mod local_timestamp_millis {
            pub(super) fn millis(value: &jiff::civil::DateTime) -> Option<i64> {
                jiff::tz::Offset::UTC
                    .to_timestamp(*value)
                    .ok()
                    .map(|timestamp| timestamp.as_millisecond())
            }

            fn from_millis(value: i64) -> Option<jiff::civil::DateTime> {
                jiff::Timestamp::from_millisecond(value)
                    .ok()
                    .map(|timestamp| jiff::tz::Offset::UTC.to_datetime(timestamp))
            }

            pub(crate) fn serialize<S: serde::Serializer>(
                value: &jiff::civil::DateTime,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                serializer.serialize_i64(
                    millis(value)
                        .ok_or_else(|| serde::ser::Error::custom("value out of range"))?,
                )
            }

            pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<jiff::civil::DateTime, D::Error> {
                struct Visitor;

                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = jiff::civil::DateTime;

                    fn expecting(
                        &self,
                        formatter: &mut std::fmt::Formatter,
                    ) -> std::fmt::Result {
                        formatter.write_str("an Avro `local-timestamp-millis` value")
                    }

                    fn visit_i64<E: serde::de::Error>(
                        self,
                        value: i64,
                    ) -> Result<Self::Value, E> {
                        from_millis(value).ok_or_else(|| E::custom("value out of range"))
                    }
                }

                deserializer.deserialize_i64(Visitor)
            }
        }
    }
}

fn local_timestamp_millis_option() -> TokenStream {
    quote! {
        pub(crate) mod local_timestamp_millis_option {
            pub(crate) fn serialize<S: serde::Serializer>(
                value: &Option<jiff::civil::DateTime>,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                match value {
                    Some(value) => serializer.serialize_some(
                        &super::local_timestamp_millis::millis(value)
                            .ok_or_else(|| serde::ser::Error::custom("value out of range"))?,
                    ),
                    None => serializer.serialize_none(),
                }
            }

            pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<Option<jiff::civil::DateTime>, D::Error> {
                struct Visitor;

                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = Option<jiff::civil::DateTime>;

                    fn expecting(
                        &self,
                        formatter: &mut std::fmt::Formatter,
                    ) -> std::fmt::Result {
                        formatter.write_str("an Avro `local-timestamp-millis` value or null")
                    }

                    fn visit_some<D: serde::Deserializer<'de>>(
                        self,
                        deserializer: D,
                    ) -> Result<Self::Value, D::Error> {
                        super::local_timestamp_millis::deserialize(deserializer).map(Some)
                    }

                    fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                        Ok(None)
                    }

                    fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                        Ok(None)
                    }
                }

                deserializer.deserialize_option(Visitor)
            }
        }
    }
}

fn local_timestamp_micros() -> TokenStream {
    quote! {
        pub(crate) mod local_timestamp_micros {
            pub(super) fn micros(value: &jiff::civil::DateTime) -> Option<i64> {
                jiff::tz::Offset::UTC
                    .to_timestamp(*value)
                    .ok()
                    .map(|timestamp| timestamp.as_microsecond())
            }

            fn from_micros(value: i64) -> Option<jiff::civil::DateTime> {
                jiff::Timestamp::from_microsecond(value)
                    .ok()
                    .map(|timestamp| jiff::tz::Offset::UTC.to_datetime(timestamp))
            }

            pub(crate) fn serialize<S: serde::Serializer>(
                value: &jiff::civil::DateTime,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                serializer.serialize_i64(
                    micros(value)
                        .ok_or_else(|| serde::ser::Error::custom("value out of range"))?,
                )
            }

            pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<jiff::civil::DateTime, D::Error> {
                struct Visitor;

                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = jiff::civil::DateTime;

                    fn expecting(
                        &self,
                        formatter: &mut std::fmt::Formatter,
                    ) -> std::fmt::Result {
                        formatter.write_str("an Avro `local-timestamp-micros` value")
                    }

                    fn visit_i64<E: serde::de::Error>(
                        self,
                        value: i64,
                    ) -> Result<Self::Value, E> {
                        from_micros(value).ok_or_else(|| E::custom("value out of range"))
                    }
                }

                deserializer.deserialize_i64(Visitor)
            }
        }
    }
}

fn local_timestamp_micros_option() -> TokenStream {
    quote! {
        pub(crate) mod local_timestamp_micros_option {
            pub(crate) fn serialize<S: serde::Serializer>(
                value: &Option<jiff::civil::DateTime>,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                match value {
                    Some(value) => serializer.serialize_some(
                        &super::local_timestamp_micros::micros(value)
                            .ok_or_else(|| serde::ser::Error::custom("value out of range"))?,
                    ),
                    None => serializer.serialize_none(),
                }
            }

            pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<Option<jiff::civil::DateTime>, D::Error> {
                struct Visitor;

                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = Option<jiff::civil::DateTime>;

                    fn expecting(
                        &self,
                        formatter: &mut std::fmt::Formatter,
                    ) -> std::fmt::Result {
                        formatter.write_str("an Avro `local-timestamp-micros` value or null")
                    }

                    fn visit_some<D: serde::Deserializer<'de>>(
                        self,
                        deserializer: D,
                    ) -> Result<Self::Value, D::Error> {
                        super::local_timestamp_micros::deserialize(deserializer).map(Some)
                    }

                    fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                        Ok(None)
                    }

                    fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                        Ok(None)
                    }
                }

                deserializer.deserialize_option(Visitor)
            }
        }
    }
}

fn local_timestamp_nanos() -> TokenStream {
    quote! {
        pub(crate) mod local_timestamp_nanos {
            pub(super) fn nanos(value: &jiff::civil::DateTime) -> Option<i64> {
                jiff::tz::Offset::UTC
                    .to_timestamp(*value)
                    .ok()
                    .and_then(|timestamp| i64::try_from(timestamp.as_nanosecond()).ok())
            }

            fn from_nanos(value: i64) -> Option<jiff::civil::DateTime> {
                jiff::Timestamp::from_nanosecond(i128::from(value))
                    .ok()
                    .map(|timestamp| jiff::tz::Offset::UTC.to_datetime(timestamp))
            }

            pub(crate) fn serialize<S: serde::Serializer>(
                value: &jiff::civil::DateTime,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                serializer.serialize_i64(
                    nanos(value)
                        .ok_or_else(|| serde::ser::Error::custom("value out of range"))?,
                )
            }

            pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<jiff::civil::DateTime, D::Error> {
                struct Visitor;

                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = jiff::civil::DateTime;

                    fn expecting(
                        &self,
                        formatter: &mut std::fmt::Formatter,
                    ) -> std::fmt::Result {
                        formatter.write_str("an Avro `local-timestamp-nanos` value")
                    }

                    fn visit_i64<E: serde::de::Error>(
                        self,
                        value: i64,
                    ) -> Result<Self::Value, E> {
                        from_nanos(value).ok_or_else(|| E::custom("value out of range"))
                    }
                }

                deserializer.deserialize_i64(Visitor)
            }
        }
    }
}

fn local_timestamp_nanos_option() -> TokenStream {
    quote! {
        pub(crate) mod local_timestamp_nanos_option {
            pub(crate) fn serialize<S: serde::Serializer>(
                value: &Option<jiff::civil::DateTime>,
                serializer: S,
            ) -> Result<S::Ok, S::Error> {
                match value {
                    Some(value) => serializer.serialize_some(
                        &super::local_timestamp_nanos::nanos(value)
                            .ok_or_else(|| serde::ser::Error::custom("value out of range"))?,
                    ),
                    None => serializer.serialize_none(),
                }
            }

            pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
                deserializer: D,
            ) -> Result<Option<jiff::civil::DateTime>, D::Error> {
                struct Visitor;

                impl<'de> serde::de::Visitor<'de> for Visitor {
                    type Value = Option<jiff::civil::DateTime>;

                    fn expecting(
                        &self,
                        formatter: &mut std::fmt::Formatter,
                    ) -> std::fmt::Result {
                        formatter.write_str("an Avro `local-timestamp-nanos` value or null")
                    }

                    fn visit_some<D: serde::Deserializer<'de>>(
                        self,
                        deserializer: D,
                    ) -> Result<Self::Value, D::Error> {
                        super::local_timestamp_nanos::deserialize(deserializer).map(Some)
                    }

                    fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                        Ok(None)
                    }

                    fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                        Ok(None)
                    }
                }

                deserializer.deserialize_option(Visitor)
            }
        }
    }
}
