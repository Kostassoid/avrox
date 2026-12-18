//! Rendering of schema default values as Rust expressions.

use std::collections::HashSet;

use proc_macro2::{Ident, Literal, Span, TokenStream};
use quote::quote;
use serde_json::Value;

use crate::error::{Error, Result};
use crate::schema::{Field, FullName, LogicalType, NamedType, SchemaNode};
use crate::{RustTime, RustTypes};

use super::emit::{FileContext, Import};
use super::model::{Model, Node};
use super::naming;
use super::union::{self, UnionRendering};

/// Renders schema default values as expressions of their generated Rust types.
pub(super) struct Defaults<'model, 'schema> {
    model: &'model Model<'schema>,
}

impl<'model, 'schema> Defaults<'model, 'schema> {
    pub(super) fn new(model: &'model Model<'schema>) -> Self {
        Self { model }
    }

    /// The name of the helper function producing the default of `field`.
    pub(super) fn function_name(&self, record: &FullName, field: &Field) -> Ident {
        let record = &self.model.type_names[record];
        let record = naming::to_snake_case(record);
        let field = naming::to_snake_case(&field.name);
        Ident::new(&format!("default_{record}_{field}"), Span::call_site())
    }

    /// Renders the Rust expression for a schema default value at the position
    /// of `node`. `container` and `direct` mirror [`super::render::Renderer`]
    /// type rendering so the expression has the generated Rust type.
    pub(super) fn expression(
        &self,
        node: &SchemaNode,
        value: &Value,
        container: Option<Node>,
        direct: bool,
        context: &mut FileContext,
    ) -> Result<TokenStream> {
        if let SchemaNode::Logical { kind, .. } = node {
            if direct && self.model.time.direct_type(*kind).is_some() {
                return self.time_value(*kind, value);
            }
            if let Some(wrapper) = self.model.time.wrapper_for_position(*kind, false) {
                let inner = self.time_value(*kind, value)?;
                context.reference_unless_own(wrapper.name);
                let ident = naming::make_ident(wrapper.name).0;
                return Ok(quote!(#ident(#inner)));
            }
        }
        if direct && self.model.uuid.direct_type(node).is_some() {
            return Self::uuid_value(value);
        }
        if let Some(wrapper) = self.model.uuid.wrapper_for_position(node, direct) {
            let inner = Self::uuid_value(value)?;
            context.reference_unless_own(wrapper.name);
            let ident = naming::make_ident(wrapper.name).0;
            return Ok(quote!(#ident(#inner)));
        }
        if self.model.options.types == RustTypes::ApacheAvro {
            match node {
                SchemaNode::Bytes => return self.bytes_value(value, context),
                SchemaNode::Logical { kind, .. } => {
                    if let Some(expression) = Self::apache_logical_value(*kind, value)? {
                        return Ok(expression);
                    }
                }
                SchemaNode::Fixed(name) => {
                    if let Some(expression) = self.apache_fixed_value(name, value)? {
                        return Ok(expression);
                    }
                }
                _ => {}
            }
        }
        match node {
            SchemaNode::Null => Ok(unit_value(value)),
            SchemaNode::Boolean => bool_value(value),
            SchemaNode::Int => int32_value(value),
            SchemaNode::Long => int64_value(value),
            SchemaNode::Float => float32_value(value),
            SchemaNode::Double => float64_value(value),
            SchemaNode::Bytes => self.bytes_value(value, context),
            SchemaNode::String => string_value(value),
            SchemaNode::Record(name) => self.record_value(name, value, container.as_ref(), context),
            SchemaNode::Enum(name) => self.enum_value(name, value, context),
            SchemaNode::Fixed(name) => self.fixed_value(name, value, context),
            SchemaNode::Array(items) => self.array_value(items, value, context),
            SchemaNode::Map(values) => self.map_value(values, value, context),
            SchemaNode::Union(branches) => {
                self.union_value(branches, value, container, direct, context)
            }
            SchemaNode::Logical { base, .. } => {
                self.expression(base, value, container, direct, context)
            }
        }
    }

    fn bytes_value(&self, value: &Value, context: &mut FileContext) -> Result<TokenStream> {
        let bytes = default_bytes(value)?;
        match self.model.options.types {
            RustTypes::ApacheAvro => {
                context.needs(Import::ByteBuf);
                let bytes = byte_vec(&bytes);
                Ok(quote!(ByteBuf::from(#bytes)))
            }
            RustTypes::Std => {
                context.reference("Bytes");
                let bytes = byte_vec(&bytes);
                Ok(quote!(Bytes::from(#bytes)))
            }
        }
    }

    fn apache_logical_value(kind: LogicalType, value: &Value) -> Result<Option<TokenStream>> {
        match kind {
            LogicalType::Decimal { .. } | LogicalType::BigDecimal => {
                let bytes = byte_vec(&default_bytes(value)?);
                Ok(Some(quote! {
                    apache_avro::Decimal::new(#bytes).expect("invalid decimal default")
                }))
            }
            _ => Ok(None),
        }
    }

    fn apache_fixed_value(&self, name: &FullName, value: &Value) -> Result<Option<TokenStream>> {
        let Some(NamedType::Fixed(fixed)) = self.model.schema.get(name) else {
            return Err(Error::Internal(format!("`{name}` is not a fixed type")));
        };
        let Some(logical) = fixed.logical else {
            return Ok(None);
        };
        let bytes = default_bytes(value)?;
        match logical {
            LogicalType::Uuid => {
                let bytes = byte_array(&bytes);
                Ok(Some(quote!(apache_avro::Uuid::from_bytes(#bytes))))
            }
            LogicalType::Decimal { .. } => {
                let bytes = byte_vec(&bytes);
                Ok(Some(quote! {
                    apache_avro::Decimal::new(#bytes).expect("invalid decimal default")
                }))
            }
            LogicalType::Duration => {
                let bytes = byte_array(&bytes);
                Ok(Some(quote!(apache_avro::Duration::from(#bytes))))
            }
            _ => Ok(None),
        }
    }

    fn uuid_value(value: &Value) -> Result<TokenStream> {
        let text = default_string(value)?;
        Ok(quote! {
            apache_avro::Uuid::parse_str(#text).expect("invalid UUID default")
        })
    }

    fn time_value(&self, kind: LogicalType, value: &Value) -> Result<TokenStream> {
        match self.model.options.time {
            RustTime::Primitives => unrepresentable(kind, value),
            RustTime::Chrono => Self::chrono_value(kind, value),
            RustTime::Jiff => Self::jiff_value(kind, value),
            RustTime::StdTime => Self::std_time_value(kind, value),
        }
    }

    fn chrono_value(kind: LogicalType, value: &Value) -> Result<TokenStream> {
        match kind {
            LogicalType::Date => {
                let days = int32_literal(int32_default(value)?);
                Ok(quote! {
                    chrono::NaiveDate::from_epoch_days(#days)
                        .expect("date default is out of range")
                })
            }
            LogicalType::TimeMillis => {
                let millis = i64::from(int32_default(value)?);
                let (seconds, nanos) = time_parts(millis, 1_000, 1_000_000, kind)?;
                let seconds = Literal::u32_suffixed(seconds);
                let nanos = Literal::u32_suffixed(nanos);
                Ok(quote! {
                    chrono::NaiveTime::from_num_seconds_from_midnight_opt(#seconds, #nanos)
                        .expect("time default is out of range")
                })
            }
            LogicalType::TimeMicros => {
                let micros = int64_default(value)?;
                let (seconds, nanos) = time_parts(micros, 1_000_000, 1_000, kind)?;
                let seconds = Literal::u32_suffixed(seconds);
                let nanos = Literal::u32_suffixed(nanos);
                Ok(quote! {
                    chrono::NaiveTime::from_num_seconds_from_midnight_opt(#seconds, #nanos)
                        .expect("time default is out of range")
                })
            }
            LogicalType::TimestampMillis => {
                let value = int64_literal(int64_default(value)?);
                Ok(quote! {
                    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(#value)
                        .expect("timestamp default is out of range")
                })
            }
            LogicalType::TimestampMicros => {
                let value = int64_literal(int64_default(value)?);
                Ok(quote! {
                    chrono::DateTime::<chrono::Utc>::from_timestamp_micros(#value)
                        .expect("timestamp default is out of range")
                })
            }
            LogicalType::TimestampNanos => {
                let value = int64_literal(int64_default(value)?);
                Ok(quote!(chrono::DateTime::<chrono::Utc>::from_timestamp_nanos(#value)))
            }
            LogicalType::LocalTimestampMillis => {
                let value = int64_literal(int64_default(value)?);
                Ok(quote! {
                    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(#value)
                        .expect("timestamp default is out of range")
                        .naive_utc()
                })
            }
            LogicalType::LocalTimestampMicros => {
                let value = int64_literal(int64_default(value)?);
                Ok(quote! {
                    chrono::DateTime::<chrono::Utc>::from_timestamp_micros(#value)
                        .expect("timestamp default is out of range")
                        .naive_utc()
                })
            }
            LogicalType::LocalTimestampNanos => {
                let value = int64_literal(int64_default(value)?);
                Ok(quote! {
                    chrono::DateTime::<chrono::Utc>::from_timestamp_nanos(#value).naive_utc()
                })
            }
            _ => unrepresentable(kind, value),
        }
    }

    fn jiff_value(kind: LogicalType, value: &Value) -> Result<TokenStream> {
        match kind {
            LogicalType::Date => {
                let days = i64::from(int32_default(value)?);
                let hours = Literal::i64_suffixed(days * 24);
                Ok(quote! {
                    jiff::civil::Date::constant(1970, 1, 1)
                        .checked_add(jiff::SignedDuration::from_hours(#hours))
                        .expect("date default is out of range")
                })
            }
            LogicalType::TimeMillis => {
                let millis = i64::from(int32_default(value)?);
                Self::jiff_time(millis, 1_000, 1_000_000, kind)
            }
            LogicalType::TimeMicros => {
                let micros = int64_default(value)?;
                Self::jiff_time(micros, 1_000_000, 1_000, kind)
            }
            LogicalType::TimestampMillis => {
                let value = int64_literal(int64_default(value)?);
                Ok(quote! {
                    jiff::Timestamp::from_millisecond(#value)
                        .expect("timestamp default is out of range")
                })
            }
            LogicalType::TimestampMicros => {
                let value = int64_literal(int64_default(value)?);
                Ok(quote! {
                    jiff::Timestamp::from_microsecond(#value)
                        .expect("timestamp default is out of range")
                })
            }
            LogicalType::TimestampNanos => {
                let value = int64_literal(int64_default(value)?);
                Ok(quote! {
                    jiff::Timestamp::from_nanosecond(i128::from(#value))
                        .expect("timestamp default is out of range")
                })
            }
            LogicalType::LocalTimestampMillis => {
                let value = int64_literal(int64_default(value)?);
                Ok(quote! {
                    jiff::tz::Offset::UTC.to_datetime(
                        jiff::Timestamp::from_millisecond(#value)
                            .expect("timestamp default is out of range"),
                    )
                })
            }
            LogicalType::LocalTimestampMicros => {
                let value = int64_literal(int64_default(value)?);
                Ok(quote! {
                    jiff::tz::Offset::UTC.to_datetime(
                        jiff::Timestamp::from_microsecond(#value)
                            .expect("timestamp default is out of range"),
                    )
                })
            }
            LogicalType::LocalTimestampNanos => {
                let value = int64_literal(int64_default(value)?);
                Ok(quote! {
                    jiff::tz::Offset::UTC.to_datetime(
                        jiff::Timestamp::from_nanosecond(i128::from(#value))
                            .expect("timestamp default is out of range"),
                    )
                })
            }
            _ => unrepresentable(kind, value),
        }
    }

    fn jiff_time(
        value: i64,
        per_second: i64,
        nanos_per_unit: i64,
        kind: LogicalType,
    ) -> Result<TokenStream> {
        let (seconds, nanos) = time_parts(value, per_second, nanos_per_unit, kind)?;
        let hour = Literal::i8_suffixed(
            i8::try_from(seconds / 3_600).map_err(|_| out_of_range_integer(kind, value))?,
        );
        let minute = Literal::i8_suffixed(
            i8::try_from((seconds % 3_600) / 60).map_err(|_| out_of_range_integer(kind, value))?,
        );
        let second = Literal::i8_suffixed(
            i8::try_from(seconds % 60).map_err(|_| out_of_range_integer(kind, value))?,
        );
        let nanos = Literal::i32_suffixed(
            i32::try_from(nanos).map_err(|_| out_of_range_integer(kind, value))?,
        );
        Ok(quote! {
            jiff::civil::Time::new(#hour, #minute, #second, #nanos)
                .expect("time default is out of range")
        })
    }

    fn std_time_value(kind: LogicalType, value: &Value) -> Result<TokenStream> {
        match kind {
            LogicalType::TimeMillis => {
                let millis = int32_default(value)?;
                let millis = u64::try_from(millis).map_err(|_| out_of_range(kind, value))?;
                let millis = Literal::u64_suffixed(millis);
                Ok(quote!(std::time::Duration::from_millis(#millis)))
            }
            LogicalType::TimeMicros => {
                let micros = int64_default(value)?;
                let micros = u64::try_from(micros).map_err(|_| out_of_range(kind, value))?;
                let micros = Literal::u64_suffixed(micros);
                Ok(quote!(std::time::Duration::from_micros(#micros)))
            }
            LogicalType::TimestampMillis | LogicalType::LocalTimestampMillis => {
                Ok(Self::std_timestamp_value(int64_default(value)?, "millis"))
            }
            LogicalType::TimestampMicros | LogicalType::LocalTimestampMicros => {
                Ok(Self::std_timestamp_value(int64_default(value)?, "micros"))
            }
            LogicalType::TimestampNanos | LogicalType::LocalTimestampNanos => {
                Ok(Self::std_timestamp_value(int64_default(value)?, "nanos"))
            }
            _ => unrepresentable(kind, value),
        }
    }

    fn std_timestamp_value(value: i64, unit: &str) -> TokenStream {
        let magnitude = Literal::u64_suffixed(value.unsigned_abs());
        let construct = match unit {
            "millis" => quote!(std::time::Duration::from_millis(#magnitude)),
            "micros" => quote!(std::time::Duration::from_micros(#magnitude)),
            _ => quote!(std::time::Duration::from_nanos(#magnitude)),
        };
        let method = if value < 0 {
            Ident::new("checked_sub", Span::call_site())
        } else {
            Ident::new("checked_add", Span::call_site())
        };
        quote! {
            std::time::UNIX_EPOCH
                .#method(#construct)
                .expect("timestamp default is out of range")
        }
    }

    fn record_value(
        &self,
        name: &FullName,
        value: &Value,
        container: Option<&Node>,
        context: &mut FileContext,
    ) -> Result<TokenStream> {
        let Some(NamedType::Record(record)) = self.model.schema.get(name) else {
            return Err(Error::Internal(format!("`{name}` is not a record type")));
        };
        let Some(object) = value.as_object() else {
            return Err(Error::Internal(format!(
                "default of record `{name}` is not an object"
            )));
        };
        let mut fields = Vec::with_capacity(record.fields.len());
        for field in &record.fields {
            let field_value = if let Some(field_value) = object.get(&field.name) {
                field_value
            } else if let Some(default) = &field.default {
                default
            } else {
                return Err(Error::Internal(format!(
                    "default of record `{name}` is missing field `{}`",
                    field.name
                )));
            };
            let expression = self.expression(
                &field.schema,
                field_value,
                Some(Node::Type(record.name.clone())),
                true,
                context,
            )?;
            let snake = naming::to_snake_case(&field.name);
            let (ident, _) = naming::make_ident(&snake);
            fields.push(quote!(#ident: #expression));
        }
        let rust_name = &self.model.type_names[name];
        context.reference_unless_own(rust_name);
        let (ident, _) = naming::make_ident(rust_name);
        let literal = quote!(#ident { #(#fields),* });
        let boxed = container.is_some_and(|container| self.model.needs_box(container, name));
        if boxed {
            Ok(quote!(Box::new(#literal)))
        } else {
            Ok(literal)
        }
    }

    fn enum_value(
        &self,
        name: &FullName,
        value: &Value,
        context: &mut FileContext,
    ) -> Result<TokenStream> {
        let Some(NamedType::Enum(enum_)) = self.model.schema.get(name) else {
            return Err(Error::Internal(format!("`{name}` is not an enum type")));
        };
        let Some(symbol) = value.as_str() else {
            return Err(Error::Internal(format!(
                "default of enum `{name}` is not a string"
            )));
        };
        let Some(index) = enum_
            .symbols
            .iter()
            .position(|candidate| candidate == symbol)
        else {
            return Err(Error::Internal(format!(
                "`{symbol}` is not a symbol of enum `{name}`"
            )));
        };
        let mut used = HashSet::new();
        let mut variant = None;
        for (candidate_index, candidate) in enum_.symbols.iter().enumerate() {
            let camel = naming::to_upper_camel_case(candidate);
            let variant_name = naming::unique_variant_name(&camel, &mut used);
            if candidate_index == index {
                variant = Some(naming::make_ident(&variant_name).0);
                break;
            }
        }
        let variant = variant.ok_or_else(|| {
            Error::Internal(format!("symbol `{symbol}` of enum `{name}` was not found"))
        })?;
        let rust_name = &self.model.type_names[name];
        context.reference_unless_own(rust_name);
        let (ident, _) = naming::make_ident(rust_name);
        Ok(quote!(#ident::#variant))
    }

    fn fixed_value(
        &self,
        name: &FullName,
        value: &Value,
        context: &mut FileContext,
    ) -> Result<TokenStream> {
        if !matches!(self.model.schema.get(name), Some(NamedType::Fixed(_))) {
            return Err(Error::Internal(format!("`{name}` is not a fixed type")));
        }
        let bytes = byte_array(&default_bytes(value)?);
        let rust_name = &self.model.type_names[name];
        context.reference_unless_own(rust_name);
        let (ident, _) = naming::make_ident(rust_name);
        match self.model.options.types {
            RustTypes::ApacheAvro => Ok(quote!(#ident::new(#bytes))),
            RustTypes::Std => Ok(quote!(#ident(#bytes))),
        }
    }

    fn array_value(
        &self,
        items: &SchemaNode,
        value: &Value,
        context: &mut FileContext,
    ) -> Result<TokenStream> {
        let Some(values) = value.as_array() else {
            return Err(Error::Internal(
                "default of array is not an array".to_owned(),
            ));
        };
        let mut expressions = Vec::with_capacity(values.len());
        for item in values {
            expressions.push(self.expression(items, item, None, false, context)?);
        }
        Ok(quote!(vec![#(#expressions),*]))
    }

    fn map_value(
        &self,
        values: &SchemaNode,
        value: &Value,
        context: &mut FileContext,
    ) -> Result<TokenStream> {
        let Some(entries) = value.as_object() else {
            return Err(Error::Internal(
                "default of map is not an object".to_owned(),
            ));
        };
        context.needs(Import::HashMap);
        if entries.is_empty() {
            return Ok(quote!(HashMap::new()));
        }
        let mut expressions = Vec::with_capacity(entries.len());
        for (key, value) in entries {
            let key = quote!(String::from(#key));
            let value = self.expression(values, value, None, false, context)?;
            expressions.push(quote!((#key, #value)));
        }
        Ok(quote!(HashMap::from([#(#expressions),*])))
    }

    fn union_value(
        &self,
        branches: &[SchemaNode],
        value: &Value,
        container: Option<Node>,
        direct: bool,
        context: &mut FileContext,
    ) -> Result<TokenStream> {
        let id = self
            .model
            .union_id(branches)
            .ok_or_else(|| Error::Internal("union was not registered".to_owned()))?;
        match union::rendering(branches) {
            UnionRendering::Transparent => {
                self.expression(&branches[0], value, container, direct, context)
            }
            UnionRendering::Nullable { other } => {
                if value.is_null() {
                    Ok(quote!(None))
                } else {
                    let expression = self.expression(
                        &branches[other],
                        value,
                        Some(Node::Union(id)),
                        direct,
                        context,
                    )?;
                    Ok(quote!(Some(#expression)))
                }
            }
            UnionRendering::Enum => {
                let Some(index) = branches
                    .iter()
                    .position(|branch| self.default_matches(branch, value))
                else {
                    return Err(Error::Internal(
                        "default does not match any union branch".to_owned(),
                    ));
                };
                let Some(name) = self.model.unions[id].name.as_deref() else {
                    return Err(Error::Internal("union enum has no name".to_owned()));
                };
                context.reference_unless_own(name);
                let (union_ident, _) = naming::make_ident(name);
                let mut used = HashSet::new();
                let mut variant = None;
                for (branch_index, branch) in branches.iter().enumerate() {
                    let display = union::display_name(
                        branch,
                        &self.model.type_names,
                        self.model.time,
                        self.model.uuid,
                    );
                    let variant_name = naming::unique_variant_name(&display, &mut used);
                    if branch_index == index {
                        variant = Some(naming::make_ident(&variant_name).0);
                        break;
                    }
                }
                let variant = variant
                    .ok_or_else(|| Error::Internal("union variant was not found".to_owned()))?;
                let expression = self.expression(
                    &branches[index],
                    value,
                    Some(Node::Union(id)),
                    true,
                    context,
                )?;
                Ok(quote!(#union_ident::#variant(#expression)))
            }
        }
    }

    /// Checks whether a JSON default value matches a schema, for selecting a
    /// union branch when the union is rendered as an enum.
    fn default_matches(&self, node: &SchemaNode, value: &Value) -> bool {
        match node {
            SchemaNode::Null => value.is_null(),
            SchemaNode::Boolean => value.is_boolean(),
            SchemaNode::Int => value.as_i64().is_some_and(|number| {
                (i64::from(i32::MIN)..=i64::from(i32::MAX)).contains(&number)
            }),
            SchemaNode::Long => {
                value.as_i64().is_some()
                    || value
                        .as_u64()
                        .is_some_and(|number| i128::from(number) <= i128::from(i64::MAX))
            }
            SchemaNode::Float | SchemaNode::Double => value.is_number(),
            SchemaNode::Bytes => value.as_str().is_some_and(is_byte_string),
            SchemaNode::String => value.is_string(),
            SchemaNode::Fixed(name) => self.model.schema.get(name).is_some_and(|named| {
                let NamedType::Fixed(fixed) = named else {
                    return false;
                };
                value.as_str().is_some_and(|string| {
                    is_byte_string(string) && string.chars().count() == fixed.size as usize
                })
            }),
            SchemaNode::Enum(name) => self.model.schema.get(name).is_some_and(|named| {
                let NamedType::Enum(enum_) = named else {
                    return false;
                };
                value
                    .as_str()
                    .is_some_and(|symbol| enum_.symbols.iter().any(|s| s == symbol))
            }),
            SchemaNode::Record(name) => self.model.schema.get(name).is_some_and(|named| {
                let NamedType::Record(record) = named else {
                    return false;
                };
                value.as_object().is_some_and(|object| {
                    object.iter().all(|(field_name, field_value)| {
                        record
                            .fields
                            .iter()
                            .find(|field| &field.name == field_name)
                            .is_some_and(|field| self.default_matches(&field.schema, field_value))
                    }) && record
                        .fields
                        .iter()
                        .all(|field| object.contains_key(&field.name) || field.default.is_some())
                })
            }),
            SchemaNode::Array(items) => value.as_array().is_some_and(|items_json| {
                items_json
                    .iter()
                    .all(|item| self.default_matches(items, item))
            }),
            SchemaNode::Map(values) => value.as_object().is_some_and(|object| {
                object
                    .values()
                    .all(|value| self.default_matches(values, value))
            }),
            SchemaNode::Union(branches) => branches
                .iter()
                .any(|branch| self.default_matches(branch, value)),
            SchemaNode::Logical { base, .. } => self.default_matches(base, value),
        }
    }
}

fn unit_value(value: &Value) -> TokenStream {
    debug_assert!(value.is_null());
    quote!(())
}

fn bool_value(value: &Value) -> Result<TokenStream> {
    let value = value
        .as_bool()
        .ok_or_else(|| Error::Internal("default of boolean is not a boolean".to_owned()))?;
    Ok(if value { quote!(true) } else { quote!(false) })
}

fn int32_value(value: &Value) -> Result<TokenStream> {
    Ok(int32_literal(int32_default(value)?))
}

fn int64_value(value: &Value) -> Result<TokenStream> {
    Ok(int64_literal(int64_default(value)?))
}

#[allow(clippy::cast_possible_truncation)]
fn float32_value(value: &Value) -> Result<TokenStream> {
    let value = value
        .as_f64()
        .ok_or_else(|| Error::Internal("default of float is not a number".to_owned()))?
        as f32;
    let literal = Literal::f32_suffixed(value.abs());
    Ok(if value.is_sign_negative() {
        quote!(-#literal)
    } else {
        quote!(#literal)
    })
}

fn float64_value(value: &Value) -> Result<TokenStream> {
    let value = value
        .as_f64()
        .ok_or_else(|| Error::Internal("default of double is not a number".to_owned()))?;
    let literal = Literal::f64_suffixed(value.abs());
    Ok(if value.is_sign_negative() {
        quote!(-#literal)
    } else {
        quote!(#literal)
    })
}

fn string_value(value: &Value) -> Result<TokenStream> {
    let value = default_string(value)?;
    Ok(quote!(String::from(#value)))
}

fn int32_default(value: &Value) -> Result<i32> {
    i32::try_from(default_integer(value)?)
        .map_err(|_| Error::Internal("default does not fit into `int`".to_owned()))
}

fn int64_default(value: &Value) -> Result<i64> {
    default_integer(value)
}

fn default_integer(value: &Value) -> Result<i64> {
    value
        .as_i64()
        .or_else(|| value.as_u64().and_then(|number| i64::try_from(number).ok()))
        .ok_or_else(|| Error::Internal("default is not an integer".to_owned()))
}

fn default_string(value: &Value) -> Result<&str> {
    value
        .as_str()
        .ok_or_else(|| Error::Internal("default is not a string".to_owned()))
}

fn default_bytes(value: &Value) -> Result<Vec<u8>> {
    let string = default_string(value)?;
    string
        .chars()
        .map(|character| {
            u8::try_from(u32::from(character)).map_err(|_| {
                Error::Internal(format!(
                    "default byte string contains non-byte character `{character}`"
                ))
            })
        })
        .collect()
}

fn is_byte_string(string: &str) -> bool {
    string.chars().all(|character| u32::from(character) <= 0xFF)
}

fn int32_literal(value: i32) -> TokenStream {
    if value == i32::MIN {
        return quote!(i32::MIN);
    }
    let magnitude = Literal::i32_suffixed(value.abs());
    if value < 0 {
        quote!(-#magnitude)
    } else {
        quote!(#magnitude)
    }
}

fn int64_literal(value: i64) -> TokenStream {
    if value == i64::MIN {
        return quote!(i64::MIN);
    }
    let magnitude = Literal::i64_suffixed(value.abs());
    if value < 0 {
        quote!(-#magnitude)
    } else {
        quote!(#magnitude)
    }
}

fn byte_literals(bytes: &[u8]) -> Vec<Literal> {
    bytes
        .iter()
        .map(|byte| Literal::u8_suffixed(*byte))
        .collect()
}

fn byte_array(bytes: &[u8]) -> TokenStream {
    let bytes = byte_literals(bytes);
    quote!([#(#bytes),*])
}

fn byte_vec(bytes: &[u8]) -> TokenStream {
    if bytes.is_empty() {
        return quote!(Vec::<u8>::new());
    }
    let bytes = byte_literals(bytes);
    quote!(vec![#(#bytes),*])
}

/// Splits a time-of-day value into seconds from midnight and nanoseconds,
/// checking that it lies within one day.
fn time_parts(
    value: i64,
    per_second: i64,
    nanos_per_unit: i64,
    kind: LogicalType,
) -> Result<(u32, u32)> {
    let day = 86_400 * per_second;
    if !(0..day).contains(&value) {
        return Err(out_of_range_integer(kind, value));
    }
    let seconds = value / per_second;
    let nanos = (value % per_second) * nanos_per_unit;
    Ok((
        u32::try_from(seconds).map_err(|_| out_of_range_integer(kind, value))?,
        u32::try_from(nanos).map_err(|_| out_of_range_integer(kind, value))?,
    ))
}

fn unrepresentable<T>(kind: LogicalType, value: &Value) -> Result<T> {
    Err(out_of_range(kind, value))
}

fn out_of_range(kind: LogicalType, value: &Value) -> Error {
    Error::Unsupported(format!(
        "default value `{value}` is out of range for logical type `{kind}`"
    ))
}

fn out_of_range_integer(kind: LogicalType, value: i64) -> Error {
    Error::Unsupported(format!(
        "default value `{value}` is out of range for logical type `{kind}`"
    ))
}
