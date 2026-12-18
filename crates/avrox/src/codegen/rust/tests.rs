use super::generate;
use crate::{GeneratedFile, Layout, RustOptions, RustTime, RustTypes, Settings};

fn generate_with(source: &str, layout: Layout, options: RustOptions) -> Vec<GeneratedFile> {
    let schema = crate::schema::Schema::parse(source, crate::AvroVersion::V1_12)
        .unwrap_or_else(|error| panic!("{error}"));
    let settings = Settings::default().layout(layout).rust(options);
    generate(&schema, &settings).unwrap_or_else(|error| panic!("{error}"))
}

fn generate_ok(source: &str) -> Vec<GeneratedFile> {
    generate_with(source, Layout::SingleFile, RustOptions::default())
}

fn generate_module(source: &str) -> Vec<GeneratedFile> {
    generate_with(source, Layout::Module, RustOptions::default())
}

fn generate_std(source: &str) -> Vec<GeneratedFile> {
    generate_with(
        source,
        Layout::SingleFile,
        RustOptions {
            types: RustTypes::Std,
            ..RustOptions::default()
        },
    )
}

fn generate_with_time(source: &str, time: RustTime) -> Vec<GeneratedFile> {
    generate_with(
        source,
        Layout::SingleFile,
        RustOptions {
            time,
            ..RustOptions::default()
        },
    )
}

fn generate_err_time(source: &str, time: RustTime) -> String {
    let schema = crate::schema::Schema::parse(source, crate::AvroVersion::V1_12)
        .unwrap_or_else(|error| panic!("{error}"));
    let settings = Settings::default().rust(RustOptions {
        time,
        ..RustOptions::default()
    });
    generate(&schema, &settings)
        .expect_err("generation should fail")
        .to_string()
}

fn contents_of_time(source: &str, time: RustTime) -> String {
    contents(&generate_with_time(source, time)).to_owned()
}

fn generate_err(source: &str) -> String {
    let schema = crate::schema::Schema::parse(source, crate::AvroVersion::V1_12)
        .unwrap_or_else(|error| panic!("{error}"));
    generate(&schema, &Settings::default())
        .expect_err("generation should fail")
        .to_string()
}

fn contents(files: &[GeneratedFile]) -> &str {
    assert_eq!(files.len(), 1, "expected a single generated file");
    &files[0].contents
}

fn contents_of(source: &str) -> String {
    contents(&generate_ok(source)).to_owned()
}

fn contents_of_std(source: &str) -> String {
    contents(&generate_std(source)).to_owned()
}

fn generate_err_std(source: &str) -> String {
    let schema = crate::schema::Schema::parse(source, crate::AvroVersion::V1_12)
        .unwrap_or_else(|error| panic!("{error}"));
    let settings = Settings::default().rust(RustOptions {
        types: RustTypes::Std,
        ..RustOptions::default()
    });
    generate(&schema, &settings)
        .expect_err("generation should fail")
        .to_string()
}

fn generate_with_derives(source: &str, derives: &[&str]) -> Vec<GeneratedFile> {
    generate_with(
        source,
        Layout::SingleFile,
        RustOptions {
            derives: derives.iter().map(|derive| (*derive).to_owned()).collect(),
            ..RustOptions::default()
        },
    )
}

fn generate_err_derives(source: &str, derives: &[&str]) -> String {
    let schema = crate::schema::Schema::parse(source, crate::AvroVersion::V1_12)
        .unwrap_or_else(|error| panic!("{error}"));
    let settings = Settings::default().rust(RustOptions {
        derives: derives.iter().map(|derive| (*derive).to_owned()).collect(),
        ..RustOptions::default()
    });
    generate(&schema, &settings)
        .expect_err("generation should fail")
        .to_string()
}

fn module_file<'a>(files: &'a [GeneratedFile], path: &str) -> &'a str {
    let file = files
        .iter()
        .find(|file| file.path == path)
        .unwrap_or_else(|| panic!("`{path}` was not generated"));
    &file.contents
}

#[test]
fn defaults_to_chrono_time() {
    assert_eq!(RustOptions::default().time, RustTime::Chrono);
    assert_eq!(Settings::default().rust.time, RustTime::Chrono);
}

#[test]
fn generates_a_simple_record() {
    let files = generate_ok(
        r#"{"type": "record", "name": "User", "doc": "A user.", "fields": [
            {"name": "id", "type": "long", "doc": "Unique id."},
            {"name": "email", "type": ["null", "string"]}
        ]}"#,
    );
    assert_eq!(files[0].path, "user.rs");
    let contents = contents(&files);
    assert!(contents.contains("/// A user."));
    assert!(contents.contains("/// Unique id."));
    assert!(contents.contains("pub struct User {"));
    assert!(contents.contains("pub id: i64,"));
    assert!(contents.contains("pub email: Option<String>,"));
    assert!(contents.contains("use serde::{Deserialize, Serialize};"));
}

#[test]
fn generated_header_records_version_and_settings() {
    let files = generate_with(
        r#"{"type": "record", "name": "R", "fields": []}"#,
        Layout::Module,
        RustOptions {
            types: RustTypes::Std,
            time: RustTime::Chrono,
            derives: vec!["Hash".to_owned()],
        },
    );
    let header = module_file(&files, "mod.rs");
    assert!(header.starts_with(&format!(
        "//! Generated by avrox {} from an Avro schema. DO NOT EDIT.",
        env!("CARGO_PKG_VERSION")
    )));
    for line in [
        "//! - language: rust",
        "//! - avro version: 1.12",
        "//! - layout: module",
        "//! - rust types: std",
        "//! - rust time: chrono",
        "//! - rust derives: Hash",
    ] {
        assert!(header.contains(line), "missing `{line}` in:\n{header}");
    }
}

#[test]
fn renames_fields_that_are_not_snake_case() {
    let contents = contents_of(
        r#"{"type": "record", "name": "R", "fields": [
            {"name": "fullName", "type": "string"},
            {"name": "type", "type": "string"},
            {"name": "self", "type": "long"}
        ]}"#,
    );
    assert!(contents.contains(r#"#[serde(rename = "fullName")]"#));
    assert!(contents.contains("pub full_name: String,"));
    assert!(contents.contains(r#"#[serde(rename = "type")]"#));
    assert!(contents.contains("pub r#type: String,"));
    assert!(contents.contains(r#"#[serde(rename = "self")]"#));
    assert!(contents.contains("pub self_: i64,"));
}

#[test]
fn generates_enums_with_default_and_renames() {
    let contents = contents_of(
        r#"{"type": "record", "name": "R", "fields": [
            {"name": "suit", "type": {
                "type": "enum", "name": "Suit", "doc": "Suits.",
                "symbols": ["SPADES", "HEARTS"], "default": "SPADES"
            }}
        ]}"#,
    );
    assert!(contents.contains("/// Suits."));
    assert!(contents.contains("Default"));
    assert!(contents.contains("pub enum Suit {"));
    assert!(contents.contains(r#"#[serde(rename = "SPADES")]"#));
    assert!(contents.contains("Spades,"));
    assert!(contents.contains("#[default]"));
}

#[test]
fn generates_union_enums_and_deduplicates_them() {
    let contents = contents_of(
        r#"{"type": "record", "name": "R", "fields": [
            {"name": "a", "type": ["int", "string"]},
            {"name": "b", "type": ["int", "string"]},
            {"name": "c", "type": ["null", "int", "string"]}
        ]}"#,
    );
    assert!(contents.contains("pub enum IntOrString {"));
    assert!(contents.contains("Int(i32),"));
    assert!(contents.contains("String(String),"));
    assert_eq!(contents.matches("pub enum IntOrString {").count(), 1);
    assert!(contents.contains("pub enum NullOrIntOrString {"));
    assert!(contents.contains("Null(()),"));
}

#[test]
fn union_enums_lift_branches_with_from_impls() {
    let contents = contents_of(
        r#"{"type": "record", "name": "R", "fields": [
            {"name": "a", "type": ["int", "string"]},
            {"name": "b", "type": ["null", "int", "string"]}
        ]}"#,
    );
    assert!(contents.contains("impl From<i32> for IntOrString {"));
    assert!(contents.contains("impl From<String> for IntOrString {"));
    assert!(contents.contains("impl From<()> for NullOrIntOrString {"));
    assert!(contents.contains("Self::Int(value)"));
    assert!(contents.contains("Self::Null(value)"));
}

#[test]
fn union_from_impls_box_recursive_branches() {
    let contents = contents_of(
        r#"{"type": "record", "name": "Node", "fields": [
            {"name": "next", "type": ["null", "Node", "string"]}
        ]}"#,
    );
    assert!(contents.contains("impl From<Node> for NullOrNodeOrString {"));
    assert!(contents.contains("Self::Node(Box::new(value))"));
}

#[test]
fn union_from_impls_skip_colliding_branch_types() {
    // Two `fixed` types of the same size are aliases of the same Rust type in
    // `avro` mode, so neither can get a `From` implementation.
    let contents = contents_of(
        r#"{"type": "record", "name": "R", "fields": [
            {"name": "pair", "type": [
                {"type": "fixed", "name": "A", "size": 4},
                {"type": "fixed", "name": "B", "size": 4}
            ]}
        ]}"#,
    );
    assert!(contents.contains("pub enum AOrB {"));
    assert!(!contents.contains("impl From<"));

    // `uuid` over `string` and over `fixed` both map to `apache_avro::Uuid`.
    let contents = contents_of(
        r#"{"type": "record", "name": "R", "fields": [
            {"name": "id", "type": [
                {"type": "string", "logicalType": "uuid"},
                {"type": "fixed", "name": "UuidBytes", "size": 16, "logicalType": "uuid"}
            ]}
        ]}"#,
    );
    assert!(contents.contains("pub enum UuidOrUuidBytes {"));
    assert!(!contents.contains("impl From<"));
}

#[test]
fn boxes_recursive_references() {
    let contents = contents_of(
        r#"{"type": "record", "name": "LongList", "fields": [
            {"name": "value", "type": "long"},
            {"name": "next", "type": ["null", "LongList"]}
        ]}"#,
    );
    assert!(contents.contains("pub next: Option<Box<LongList>>,"));

    let contents = contents_of(
        r#"{"type": "record", "name": "Chain", "fields": [
            {"name": "next", "type": "Chain"}
        ]}"#,
    );
    assert!(contents.contains("pub next: Box<Chain>,"));

    let contents = contents_of(
        r#"{"type": "record", "name": "Tree", "fields": [
            {"name": "children", "type": {"type": "array", "items": "Tree"}}
        ]}"#,
    );
    assert!(contents.contains("pub children: Vec<Tree>,"));
}

#[test]
fn generates_fixed_aliases_and_maps() {
    let contents = contents_of(
        r#"{"type": "record", "name": "R", "fields": [
            {"name": "md5", "type": {"type": "fixed", "name": "Md5", "size": 16}},
            {"name": "counts", "type": {"type": "map", "values": "long"}},
            {"name": "payload", "type": "bytes"}
        ]}"#,
    );
    assert!(contents.contains("pub type Md5 = ByteArray<16>;"));
    assert!(contents.contains("pub counts: HashMap<String, i64>,"));
    assert!(contents.contains("pub payload: ByteBuf,"));
    assert!(contents.contains("use serde_bytes::{ByteArray, ByteBuf};"));
    assert!(contents.contains("use std::collections::HashMap;"));
}

#[test]
fn documents_logical_types() {
    let contents = contents_of(
        r#"{"type": "record", "name": "R", "fields": [
            {"name": "date", "type": {"type": "int", "logicalType": "date"}},
            {"name": "amount", "type": {"type": "bytes", "logicalType": "decimal",
                "precision": 4, "scale": 2}}
        ]}"#,
    );
    assert!(contents.contains("Logical type `date`: days from the unix epoch."));
    assert!(contents.contains("pub date: chrono::NaiveDate,"));
    assert!(contents.contains(
        "Logical type `decimal`: arbitrary-precision signed decimal \
                           (precision 4, scale 2)."
    ));
    assert!(contents.contains("pub amount: apache_avro::Decimal,"));
}

const LOGICAL_SCHEMA: &str = r#"{"type": "record", "name": "R", "fields": [
    {"name": "uuidString", "type": {"type": "string", "logicalType": "uuid"}},
    {"name": "uuidFixed", "type": {"type": "fixed", "name": "U", "size": 16,
        "logicalType": "uuid"}},
    {"name": "decimal", "type": {"type": "bytes", "logicalType": "decimal",
        "precision": 4, "scale": 2}},
    {"name": "decimalFixed", "type": {"type": "fixed", "name": "P", "size": 8,
        "logicalType": "decimal", "precision": 18, "scale": 6}},
    {"name": "bigDecimal", "type": {"type": "bytes", "logicalType": "big-decimal"}},
    {"name": "duration", "type": {"type": "fixed", "name": "D", "size": 12,
        "logicalType": "duration"}},
    {"name": "date", "type": {"type": "int", "logicalType": "date"}},
    {"name": "payload", "type": "bytes"},
    {"name": "digest", "type": {"type": "fixed", "name": "Digest", "size": 4}}
]}"#;

#[test]
fn avro_types_use_apache_avro_types() {
    let contents = contents_of(LOGICAL_SCHEMA);
    assert!(contents.contains("pub uuid_string: apache_avro::Uuid,"));
    assert!(contents.contains(r#"#[serde(with = "__avrox_uuid::uuid")]"#));
    assert!(contents.contains("mod __avrox_uuid {"));
    assert!(contents.contains("pub(crate) mod uuid {"));
    assert!(contents.contains("pub uuid_fixed: apache_avro::Uuid,"));
    assert!(contents.contains("pub decimal: apache_avro::Decimal,"));
    assert!(contents.contains("pub decimal_fixed: apache_avro::Decimal,"));
    assert!(contents.contains("pub big_decimal: apache_avro::Decimal,"));
    assert!(contents.contains("pub duration: apache_avro::Duration,"));
    assert!(contents.contains("pub date: chrono::NaiveDate,"));
    assert!(contents.contains("pub payload: ByteBuf,"));
    assert!(contents.contains("pub type Digest = ByteArray<4>;"));
    assert!(contents.contains("pub type U = ByteArray<16>;"));
    assert!(contents.contains("use serde_bytes::{ByteArray, ByteBuf};"));
    assert!(!contents.contains("use apache_avro"));
}

#[test]
fn avro_uuid_strings_use_a_string_serde_adapter() {
    let contents = contents_of(
        r#"{"type": "record", "name": "R", "fields": [
            {"name": "id", "type": {"type": "string", "logicalType": "uuid"}},
            {"name": "optional", "type": ["null", {
                "type": "string", "logicalType": "uuid"
            }]},
            {"name": "either", "type": [
                {"type": "string", "logicalType": "uuid"},
                "int"
            ]}
        ]}"#,
    );
    assert!(contents.contains("pub id: apache_avro::Uuid,"));
    assert!(contents.contains(r#"#[serde(with = "__avrox_uuid::uuid")]"#));
    assert!(contents.contains("pub optional: Option<apache_avro::Uuid>,"));
    assert!(contents.contains(r#"#[serde(with = "__avrox_uuid::uuid_option")]"#));
    assert!(contents.contains("pub either: UuidOrInt,"));
    assert!(contents.contains(r#"#[serde(with = "__avrox_uuid::uuid")]"#));
    assert!(contents.contains("Uuid(apache_avro::Uuid)"));
    assert!(contents.contains("pub(crate) mod uuid_option {"));
}

#[test]
fn avro_uuid_strings_in_collections_use_wrappers() {
    let contents = contents_of(
        r#"{"type": "record", "name": "R", "fields": [
            {"name": "ids", "type": {"type": "array", "items": {
                "type": "string", "logicalType": "uuid"
            }}},
            {"name": "byName", "type": {"type": "map", "values": {
                "type": "string", "logicalType": "uuid"
            }}},
            {"name": "maybe", "type": {"type": "array", "items": [
                "null", {"type": "string", "logicalType": "uuid"}
            ]}}
        ]}"#,
    );
    assert!(contents.contains("pub struct Uuid(pub apache_avro::Uuid);"));
    assert!(contents.contains("pub ids: Vec<Uuid>,"));
    assert!(contents.contains("pub by_name: HashMap<String, Uuid>,"));
    assert!(contents.contains("pub maybe: Vec<Option<Uuid>>,"));
    assert!(!contents.contains(r#"#[serde(with = "__avrox_uuid::uuid")]"#));
}

#[test]
fn avro_uuid_wrappers_work_in_module_layout() {
    let files = generate_with(
        r#"{"type": "record", "name": "R", "fields": [
            {"name": "id", "type": {"type": "string", "logicalType": "uuid"}},
            {"name": "ids", "type": {"type": "array", "items": {
                "type": "string", "logicalType": "uuid"
            }}}
        ]}"#,
        Layout::Module,
        RustOptions::default(),
    );
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["mod.rs", "uuid.rs", "r.rs"]);
    let mod_rs = module_file(&files, "mod.rs");
    assert!(mod_rs.contains("pub mod uuid;"));
    assert!(mod_rs.contains("pub use self::uuid::Uuid;"));
    let record = module_file(&files, "r.rs");
    assert!(record.contains("use super::Uuid;"));
    assert!(record.contains("pub id: apache_avro::Uuid,"));
    assert!(record.contains("pub ids: Vec<Uuid>,"));
    assert!(record.contains("mod __avrox_uuid {"));
    let uuid = module_file(&files, "uuid.rs");
    assert!(uuid.contains("pub struct Uuid(pub apache_avro::Uuid);"));
}

#[test]
fn avro_uuid_wrappers_reject_colliding_type_names() {
    let error = generate_err(
        r#"{"type": "record", "name": "Uuid", "fields": [
            {"name": "ids", "type": {"type": "array", "items": {
                "type": "string", "logicalType": "uuid"
            }}}
        ]}"#,
    );
    assert!(error.contains("type name `Uuid`"));
}

#[test]
fn std_types_use_only_std_and_generated_helpers() {
    let contents = contents_of_std(LOGICAL_SCHEMA);
    assert!(contents.contains("pub uuid_string: String,"));
    assert!(contents.contains("pub uuid_fixed: U,"));
    assert!(contents.contains("pub decimal: Bytes,"));
    assert!(contents.contains("pub decimal_fixed: P,"));
    assert!(contents.contains("pub big_decimal: Bytes,"));
    assert!(contents.contains("pub duration: D,"));
    assert!(contents.contains("pub date: chrono::NaiveDate,"));
    assert!(contents.contains("pub payload: Bytes,"));
    assert!(contents.contains("pub digest: Digest,"));
    assert!(contents.contains("pub struct Bytes(pub Vec<u8>);"));
    assert!(contents.contains("impl serde::Serialize for Bytes"));
    assert!(contents.contains("pub struct U(pub [u8; 16]);"));
    assert!(contents.contains("impl serde::Serialize for U"));
    assert!(contents.contains("pub struct Digest(pub [u8; 4]);"));
    assert!(contents.contains("pub struct D(pub [u8; 12]);"));
    assert!(!contents.contains("serde_bytes"));
    assert!(!contents.contains("apache_avro"));
    assert!(!contents.contains("pub type"));
}

#[test]
fn std_mode_rejects_the_bytes_type_name() {
    let files = generate_ok(r#"{"type": "record", "name": "Bytes", "fields": []}"#);
    assert_eq!(files.len(), 1);
    assert_eq!(
        generate_err_std(r#"{"type": "record", "name": "Bytes", "fields": []}"#),
        "unsupported schema: type name `Bytes` (from type `Bytes`) collides with a name \
         used by the generated code"
    );
}

const TIME_SCHEMA: &str = r#"{"type": "record", "name": "T", "fields": [
    {"name": "date", "type": {"type": "int", "logicalType": "date"}},
    {"name": "timeMillis", "type": {"type": "int", "logicalType": "time-millis"}},
    {"name": "timestamp", "type": {"type": "long", "logicalType": "timestamp-millis"}},
    {"name": "localNanos", "type": {"type": "long", "logicalType": "local-timestamp-nanos"}},
    {"name": "optional", "type": ["null", {"type": "long", "logicalType": "timestamp-micros"}]},
    {"name": "either", "type": [
        {"type": "long", "logicalType": "timestamp-nanos"},
        "string"
    ]}
]}"#;

#[test]
fn primitives_mode_keeps_time_integers() {
    let contents = contents_of_time(TIME_SCHEMA, RustTime::Primitives);
    assert!(contents.contains("pub date: i32,"));
    assert!(contents.contains("pub time_millis: i32,"));
    assert!(contents.contains("pub timestamp: i64,"));
    assert!(contents.contains("pub local_nanos: i64,"));
    assert!(contents.contains("pub optional: Option<i64>,"));
    assert!(!contents.contains("struct TimestampMillis"));
    assert!(!contents.contains("chrono"));
    assert!(!contents.contains("std::time"));
}

#[test]
fn std_time_mode_uses_bare_std_types() {
    let contents = contents_of_time(TIME_SCHEMA, RustTime::StdTime);
    assert!(contents.contains("pub date: i32,"));
    assert!(contents.contains("pub time_millis: std::time::Duration,"));
    assert!(contents.contains("pub timestamp: std::time::SystemTime,"));
    assert!(contents.contains("pub local_nanos: std::time::SystemTime,"));
    assert!(contents.contains("pub optional: Option<std::time::SystemTime>,"));
    assert!(contents.contains("pub enum SystemTimeOrString {"));
    assert!(contents.contains("SystemTime(std::time::SystemTime)"));
    assert!(contents.contains(r#"#[serde(with = "__avrox_time::time_millis")]"#));
    assert!(contents.contains(r#"#[serde(with = "__avrox_time::timestamp_millis")]"#));
    assert!(contents.contains(r#"#[serde(with = "__avrox_time::timestamp_micros_option")]"#));
    assert!(contents.contains("mod __avrox_time {"));
    assert!(contents.contains("pub(crate) mod timestamp_nanos {"));
    assert!(!contents.contains("pub struct TimestampMillis"));
    assert!(!contents.contains("chrono"));
}

#[test]
fn chrono_mode_uses_bare_chrono_types() {
    let contents = contents_of_time(TIME_SCHEMA, RustTime::Chrono);
    assert!(contents.contains("pub date: chrono::NaiveDate,"));
    assert!(contents.contains("pub time_millis: chrono::NaiveTime,"));
    assert!(contents.contains("pub timestamp: chrono::DateTime<chrono::Utc>,"));
    assert!(contents.contains("pub local_nanos: chrono::NaiveDateTime,"));
    assert!(contents.contains("pub optional: Option<chrono::DateTime<chrono::Utc>>,"));
    assert!(contents.contains("pub enum DateTimeOrString {"));
    assert!(contents.contains("DateTime(chrono::DateTime<chrono::Utc>)"));
    assert!(contents.contains(r#"#[serde(with = "chrono::serde::ts_milliseconds")]"#));
    assert!(contents.contains(r#"#[serde(with = "chrono::serde::ts_microseconds_option")]"#));
    assert!(contents.contains(r#"#[serde(with = "chrono::naive::serde::ts_nanoseconds")]"#));
    assert!(contents.contains(r#"#[serde(with = "__avrox_time::date")]"#));
    assert!(contents.contains("mod __avrox_time {"));
    assert!(contents.contains("pub(crate) mod time_millis {"));
    assert!(!contents.contains("pub struct TimestampMillis"));
    assert!(!contents.contains("pub struct Date"));
    assert!(!contents.contains("std::time"));
}

#[test]
fn jiff_mode_uses_bare_jiff_types() {
    let contents = contents_of_time(TIME_SCHEMA, RustTime::Jiff);
    assert!(contents.contains("pub date: jiff::civil::Date,"));
    assert!(contents.contains("pub time_millis: jiff::civil::Time,"));
    assert!(contents.contains("pub timestamp: jiff::Timestamp,"));
    assert!(contents.contains("pub local_nanos: jiff::civil::DateTime,"));
    assert!(contents.contains("pub optional: Option<jiff::Timestamp>,"));
    assert!(contents.contains("pub enum TimestampOrString {"));
    assert!(contents.contains("Timestamp(jiff::Timestamp)"));
    assert!(contents.contains(r#"#[serde(with = "__avrox_time::timestamp_millis")]"#));
    assert!(contents.contains(r#"#[serde(with = "__avrox_time::timestamp_micros_option")]"#));
    assert!(contents.contains(r#"#[serde(with = "__avrox_time::local_timestamp_nanos")]"#));
    assert!(contents.contains(r#"#[serde(with = "__avrox_time::date")]"#));
    assert!(contents.contains("mod __avrox_time {"));
    assert!(contents.contains("pub(crate) mod local_timestamp_nanos {"));
    assert!(!contents.contains("pub struct TimestampMillis"));
    assert!(!contents.contains("pub struct Date"));
    assert!(!contents.contains("chrono"));
    assert!(!contents.contains("std::time"));
}

#[test]
fn jiff_nested_logical_types_use_wrappers() {
    let contents = contents_of_time(
        r#"{"type": "record", "name": "N", "fields": [
            {"name": "dates", "type": {"type": "array", "items": {
                "type": "int", "logicalType": "date"
            }}},
            {"name": "times", "type": {"type": "map", "values": {
                "type": "long", "logicalType": "local-timestamp-micros"
            }}}
        ]}"#,
        RustTime::Jiff,
    );
    assert!(contents.contains("pub struct Date(pub jiff::civil::Date);"));
    assert!(contents.contains("pub dates: Vec<Date>,"));
    assert!(contents.contains("pub struct LocalTimestampMicros(pub jiff::civil::DateTime);"));
    assert!(contents.contains("pub times: HashMap<String, LocalTimestampMicros>,"));
    assert!(!contents.contains(r#"#[serde(with = "__avrox_time::date")]"#));
}

#[test]
fn time_modes_reject_colliding_type_names() {
    let timestamp = r#"{"type": "record", "name": "TimestampMillis", "fields": [
        {"name": "ts", "type": {"type": "long", "logicalType": "timestamp-millis"}}
    ]}"#;
    let files = generate_with_time(timestamp, RustTime::StdTime);
    assert_eq!(files.len(), 1);
    let files = generate_with_time(timestamp, RustTime::Chrono);
    assert_eq!(files.len(), 1);

    let nested = r#"{"type": "record", "name": "TimestampMillis", "fields": [
        {"name": "ts", "type": {"type": "array", "items": {
            "type": "long", "logicalType": "timestamp-millis"
        }}}
    ]}"#;
    assert!(generate_err_time(nested, RustTime::StdTime).contains("type name `TimestampMillis`"));
    assert!(generate_err_time(nested, RustTime::Chrono).contains("type name `TimestampMillis`"));

    assert!(
        generate_err_time(
            r#"{"type": "record", "name": "Time", "fields": []}"#,
            RustTime::StdTime
        )
        .contains("type name `Time`")
    );
    let files = generate_with_time(
        r#"{"type": "record", "name": "Date", "fields": []}"#,
        RustTime::Chrono,
    );
    assert_eq!(files.len(), 1);

    let nested_date = r#"{"type": "record", "name": "Date", "fields": [
        {"name": "dates", "type": {"type": "array", "items": {
            "type": "int", "logicalType": "date"
        }}}
    ]}"#;
    assert!(generate_err_time(nested_date, RustTime::Chrono).contains("type name `Date`"));
    let files = generate_with_time(nested_date, RustTime::StdTime);
    assert_eq!(files.len(), 1);
}

#[test]
fn chrono_nested_logical_types_use_wrappers() {
    let contents = contents_of_time(
        r#"{"type": "record", "name": "N", "fields": [
            {"name": "dates", "type": {"type": "array", "items": {
                "type": "int", "logicalType": "date"
            }}},
            {"name": "times", "type": {"type": "map", "values": {
                "type": "long", "logicalType": "timestamp-micros"
            }}}
        ]}"#,
        RustTime::Chrono,
    );
    assert!(contents.contains("pub struct Date(pub chrono::NaiveDate);"));
    assert!(contents.contains("pub dates: Vec<Date>,"));
    assert!(contents.contains("pub struct TimestampMicros(pub chrono::DateTime<chrono::Utc>);"));
    assert!(contents.contains("pub times: HashMap<String, TimestampMicros>,"));
    assert!(!contents.contains(r#"#[serde(with = "__avrox_time::date")]"#));
}

#[test]
fn std_time_nested_logical_types_use_wrappers() {
    let contents = contents_of_time(
        r#"{"type": "record", "name": "N", "fields": [
            {"name": "dates", "type": {"type": "array", "items": {
                "type": "int", "logicalType": "date"
            }}},
            {"name": "times", "type": {"type": "map", "values": {
                "type": "long", "logicalType": "timestamp-micros"
            }}}
        ]}"#,
        RustTime::StdTime,
    );
    assert!(contents.contains("pub dates: Vec<i32>,"));
    assert!(contents.contains("pub struct TimestampMicros(pub std::time::SystemTime);"));
    assert!(contents.contains("pub times: HashMap<String, TimestampMicros>,"));
    assert!(!contents.contains(r#"#[serde(with = "__avrox_time::timestamp_micros")]"#));
}

#[test]
fn chrono_union_enum_uses_helpers_in_module_layout() {
    let files = generate_with(
        r#"{"type": "record", "name": "U", "fields": [
            {"name": "d", "type": [
                {"type": "int", "logicalType": "date"},
                "string"
            ]}
        ]}"#,
        Layout::Module,
        RustOptions {
            time: RustTime::Chrono,
            ..RustOptions::default()
        },
    );
    let mod_rs = module_file(&files, "mod.rs");
    assert!(mod_rs.contains("mod __avrox_time {"));
    assert!(mod_rs.contains("pub(crate) mod date {"));
    assert!(mod_rs.contains("pub enum NaiveDateOrString {"));
    assert!(mod_rs.contains(r#"#[serde(with = "__avrox_time::date")]"#));
    assert!(mod_rs.contains("NaiveDate(chrono::NaiveDate)"));
}

#[test]
fn chrono_module_layout_uses_local_helpers() {
    let files = generate_with(
        TIME_SCHEMA,
        Layout::Module,
        RustOptions {
            time: RustTime::Chrono,
            ..RustOptions::default()
        },
    );
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["mod.rs", "t.rs"]);
    let mod_rs = module_file(&files, "mod.rs");
    assert!(mod_rs.contains("pub use t::T;"));
    assert!(mod_rs.contains("pub enum DateTimeOrString {"));
    assert!(!mod_rs.contains("pub mod time;"));
    let record = module_file(&files, "t.rs");
    assert!(record.contains("mod __avrox_time {"));
    assert!(record.contains("pub(crate) mod date {"));
    assert!(record.contains("pub date: chrono::NaiveDate,"));
    assert!(record.contains(r#"#[serde(with = "__avrox_time::date")]"#));
    assert!(record.contains(r#"#[serde(with = "chrono::serde::ts_milliseconds")]"#));
    assert!(!record.contains("pub struct Date"));
}

#[test]
fn std_module_layout_gets_a_bytes_file() {
    let files = generate_with(
        r#"{"type": "record", "name": "R", "fields": [{"name": "b", "type": "bytes"}]}"#,
        Layout::Module,
        RustOptions {
            types: RustTypes::Std,
            ..RustOptions::default()
        },
    );
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["mod.rs", "bytes.rs", "r.rs"]);
    assert!(module_file(&files, "mod.rs").contains("pub mod bytes;"));
    assert!(module_file(&files, "mod.rs").contains("pub use bytes::Bytes;"));
    assert!(module_file(&files, "bytes.rs").contains("pub struct Bytes(pub Vec<u8>);"));
    let record = module_file(&files, "r.rs");
    assert!(record.contains("use super::Bytes;"));
    assert!(record.contains("pub b: Bytes,"));
    assert!(!record.contains("serde_bytes"));
}

#[test]
fn generates_nothing_for_unnamed_primitive_roots() {
    assert_eq!(generate_ok(r#""int""#), [] as [GeneratedFile; 0]);
    assert_eq!(
        generate_ok(r#"{"type": "array", "items": "long"}"#),
        [] as [GeneratedFile; 0]
    );
}

#[test]
fn names_files_after_the_root_type() {
    let files = generate_ok(
        r#"{"type": "record", "name": "UserProfile", "namespace": "com.example",
            "fields": []}"#,
    );
    assert_eq!(files[0].path, "user_profile.rs");

    let files = generate_ok(
        r#"[
            {"type": "record", "name": "A", "fields": []},
            "null",
            "string"
        ]"#,
    );
    assert_eq!(files[0].path, "schema.rs");
    assert!(contents(&files).contains("pub enum AOrNullOrString {"));
}

#[test]
fn generates_module_layout() {
    let files = generate_module(
        r#"{"type": "record", "name": "Order", "fields": [
            {"name": "id", "type": "long"},
            {"name": "customer", "type": {
                "type": "record", "name": "Customer",
                "fields": [{"name": "name", "type": "string"}]
            }},
            {"name": "status", "type": {
                "type": "enum", "name": "Status", "symbols": ["NEW"]
            }},
            {"name": "payment", "type": ["null", "Customer", "string"]},
            {"name": "weight", "type": "bytes"},
            {"name": "tags", "type": {"type": "map", "values": "string"}},
            {"name": "digest", "type": {"type": "fixed", "name": "Digest", "size": 4}}
        ]}"#,
    );
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "mod.rs",
            "order.rs",
            "customer.rs",
            "status.rs",
            "digest.rs"
        ]
    );

    let mod_rs = module_file(&files, "mod.rs");
    assert!(mod_rs.contains("pub mod order;"));
    assert!(mod_rs.contains("pub mod customer;"));
    assert!(mod_rs.contains("pub use order::Order;"));
    assert!(mod_rs.contains("pub use customer::Customer;"));
    assert!(mod_rs.contains("pub use status::Status;"));
    assert!(
        mod_rs.contains("pub enum NullOrCustomerOrString {"),
        "unexpected mod.rs:\n{mod_rs}"
    );
    assert!(mod_rs.contains("use serde::{Deserialize, Serialize};"));
    assert!(!mod_rs.contains("use super::"));

    let order = module_file(&files, "order.rs");
    assert!(
        order.contains("use super::{Customer, Digest, NullOrCustomerOrString, Status};"),
        "unexpected imports in order.rs:\n{order}"
    );
    assert!(order.contains("use serde_bytes::ByteBuf;"));
    assert!(order.contains("use std::collections::HashMap;"));
    assert!(order.contains("pub weight: ByteBuf,"));
    assert!(order.contains("pub digest: Digest,"));
    assert!(!order.contains("use super::Order"));

    let customer = module_file(&files, "customer.rs");
    assert!(customer.contains("pub struct Customer {"));
    assert!(!customer.contains("use super::"), "no unused imports");

    let digest = module_file(&files, "digest.rs");
    assert!(digest.contains("pub type Digest = ByteArray<4>;"));
    assert!(digest.contains("use serde_bytes::ByteArray;"));
    assert!(!digest.contains("use serde::{"));
}

#[test]
fn module_layout_with_root_union_only() {
    let files = generate_module(
        r#"[
            {"type": "record", "name": "A", "fields": []},
            "null",
            "string"
        ]"#,
    );
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["mod.rs", "a.rs"]);
    let mod_rs = module_file(&files, "mod.rs");
    assert!(mod_rs.contains("pub mod a;"));
    assert!(mod_rs.contains("pub use a::A;"));
    assert!(mod_rs.contains("pub enum AOrNullOrString {"));
}

#[test]
fn module_layout_without_named_types() {
    assert_eq!(generate_module(r#""int""#), [] as [GeneratedFile; 0]);
    assert_eq!(
        generate_module(r#"{"type": "array", "items": "long"}"#),
        [] as [GeneratedFile; 0]
    );
    let files = generate_module(r#"["int", "string"]"#);
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["mod.rs"]);
    assert!(module_file(&files, "mod.rs").contains("pub enum IntOrString {"));
}

#[test]
fn module_layout_self_reference_is_not_imported() {
    let files = generate_module(
        r#"{"type": "record", "name": "LongList", "fields": [
            {"name": "value", "type": "long"},
            {"name": "next", "type": ["null", "LongList"]}
        ]}"#,
    );
    let list = module_file(&files, "long_list.rs");
    assert!(!list.contains("use super::"));
    assert!(list.contains("pub next: Option<Box<LongList>>,"));

    let mod_rs = module_file(&files, "mod.rs");
    assert!(!mod_rs.contains("pub enum OptionOfLongList"));
}

#[test]
fn rejects_colliding_type_names() {
    assert_eq!(
        generate_err(
            r#"{"type": "record", "name": "a.Foo", "fields": [
                {"name": "x", "type": {"type": "record", "name": "b.Foo", "fields": []}}
            ]}"#
        ),
        "unsupported schema: multiple types map to Rust type name `Foo` (e.g. `b.Foo`); \
         generating types with colliding names from different namespaces is not supported yet"
    );
}

#[test]
fn rejects_reserved_type_names() {
    assert_eq!(
        generate_err(r#"{"type": "record", "name": "option", "fields": []}"#),
        "unsupported schema: type name `Option` (from type `option`) collides with a name \
         used by the generated code"
    );
}

const DERIVE_SCHEMA: &str = r#"{"type": "record", "name": "R", "fields": [
    {"name": "e", "type": {"type": "enum", "name": "E", "symbols": ["A"]}},
    {"name": "u", "type": ["int", "string"]}
]}"#;

#[test]
fn adds_requested_derives_to_generated_data_types() {
    let files = generate_with_derives(DERIVE_SCHEMA, &["Hash", "derive_more::Display"]);
    let contents = contents(&files);
    let code: String = contents
        .lines()
        .filter(|line| !line.trim_start().starts_with("//!"))
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(
        code.matches(
            "#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Hash, derive_more::Display)]"
        )
        .count(),
        2,
        "records and union enums should get both derives:\n{contents}"
    );
    assert_eq!(
        code.matches("derive_more::Display").count(),
        3,
        "the enum should only get the missing derive:\n{contents}"
    );
    assert_eq!(
        code.matches("Hash").count(),
        3,
        "the enum's built-in Hash should not be duplicated:\n{contents}"
    );
}

#[test]
fn ignores_derives_that_are_already_present() {
    let files = generate_with_derives(DERIVE_SCHEMA, &["Hash", "std::fmt::Debug"]);
    let contents = contents(&files);
    assert!(
        !contents.contains("Hash, Hash"),
        "duplicate short derive:\n{contents}"
    );
    assert!(
        !contents.contains("Debug, Debug"),
        "duplicate qualified derive:\n{contents}"
    );
}

#[test]
fn rejects_invalid_derives() {
    let error = generate_err_derives(DERIVE_SCHEMA, &["not a path"]);
    assert!(
        error.starts_with("invalid setting: invalid derive `not a path`:"),
        "unexpected error: {error}"
    );
}

#[test]
fn generates_serde_defaults_for_fields_with_schema_defaults() {
    let contents = contents_of(
        r#"{"type": "record", "name": "R", "fields": [
            {"name": "a", "type": "int", "default": 42},
            {"name": "required", "type": "string"},
            {"name": "maybe", "type": ["null", "long"], "default": null},
            {"name": "mapping", "type": {"type": "map", "values": "int"}, "default": {"x": 1}},
            {"name": "choice", "type": ["int", "string"], "default": 7},
            {"name": "nested", "type": {
                "type": "record", "name": "N", "fields": [
                    {"name": "x", "type": "long", "default": 5}
                ]
            }, "default": {}}
        ]}"#,
    );
    assert!(contents.contains(r#"#[serde(default = "default_r_a")]"#));
    assert!(!contents.contains("default_r_required"));
    assert!(contents.contains(r#"#[serde(default = "default_r_maybe")]"#));
    assert!(contents.contains(r#"#[serde(default = "default_r_mapping")]"#));
    assert!(contents.contains(r#"#[serde(default = "default_r_choice")]"#));
    assert!(contents.contains(r#"#[serde(default = "default_r_nested")]"#));
    assert!(contents.contains(r#"#[serde(default = "default_n_x")]"#));
    assert!(contents.contains("fn default_r_a() -> i32"));
    assert!(contents.contains("42i32"));
    assert!(
        contents.contains("Option::<i64>::None")
            || contents.contains("fn default_r_maybe() -> Option<i64> {\n    None")
    );
    assert!(contents.contains("IntOrString::Int(7i32)"));
    assert!(contents.contains("N {"));
    assert!(contents.contains("x: 5i64"));
}

#[test]
fn default_functions_import_types_used_only_by_default_values() {
    let files = generate_module(
        r#"{"type": "record", "name": "Outer", "fields": [
            {"name": "nested", "type": {
                "type": "record", "name": "N", "fields": [
                    {"name": "e", "type": {
                        "type": "enum", "name": "E", "symbols": ["A", "B"]
                    }}
                ]
            }, "default": {"e": "B"}}
        ]}"#,
    );
    let outer = module_file(&files, "outer.rs");
    assert!(
        outer.contains("use super::{E, N};"),
        "unexpected imports in outer.rs:\n{outer}"
    );
    assert!(outer.contains("N {"));
    assert!(outer.contains("e: E::B"));
    assert!(outer.contains("fn default_outer_nested() -> N"));
}

#[test]
fn std_type_defaults_use_generated_representations() {
    let contents = contents_of_std(
        r#"{"type": "record", "name": "R", "fields": [
            {"name": "payload", "type": "bytes", "default": "\u0001\u00FF"},
            {"name": "digest", "type": {"type": "fixed", "name": "Digest", "size": 2},
             "default": "ab"},
            {"name": "mapping", "type": {"type": "map", "values": "int"}, "default": {"x": 1}}
        ]}"#,
    );
    assert!(contents.contains("Bytes::from(vec![1u8, 255u8])"));
    assert!(contents.contains("Digest([97u8, 98u8])"));
    assert!(contents.contains("HashMap::from([(String::from(\"x\"), 1i32)])"));
}

#[test]
fn time_defaults_follow_the_selected_representation() {
    let schema = r#"{"type": "record", "name": "T", "fields": [
        {"name": "date", "type": {"type": "int", "logicalType": "date"}, "default": 1},
        {"name": "timeMillis", "type": {"type": "int", "logicalType": "time-millis"},
         "default": 1500},
        {"name": "timestamp", "type": {"type": "long", "logicalType": "timestamp-millis"},
         "default": 1234}
    ]}"#;

    let chrono = contents_of_time(schema, RustTime::Chrono);
    assert!(chrono.contains("chrono::NaiveDate::from_epoch_days(1i32)"));
    assert!(chrono.contains("from_num_seconds_from_midnight_opt(1u32, 500000000u32)"));
    assert!(chrono.contains("from_timestamp_millis(1234i64)"));

    let jiff = contents_of_time(schema, RustTime::Jiff);
    assert!(jiff.contains("jiff::civil::Date::constant(1970, 1, 1)"));
    assert!(jiff.contains("jiff::civil::Time::new(0i8, 0i8, 1i8, 500000000i32)"));
    assert!(jiff.contains("jiff::Timestamp::from_millisecond(1234i64)"));

    let std_time = contents_of_time(schema, RustTime::StdTime);
    assert!(std_time.contains("std::time::Duration::from_millis(1500u64)"));
    assert!(std_time.contains("std::time::UNIX_EPOCH"));
    assert!(std_time.contains("checked_add(std::time::Duration::from_millis(1234u64))"));

    let primitives = contents_of_time(schema, RustTime::Primitives);
    assert!(primitives.contains("fn default_t_date() -> i32"));
    assert!(primitives.contains("1i32"));
    assert!(!primitives.contains("chrono"));
}

#[test]
fn logical_type_defaults_match_the_generated_rust_types() {
    let contents = contents_of(
        r#"{"type": "record", "name": "R", "fields": [
            {"name": "id", "type": {"type": "string", "logicalType": "uuid"},
             "default": "550e8400-e29b-41d4-a716-446655440000"},
            {"name": "fixedId", "type": {
                "type": "fixed", "name": "Id", "size": 16, "logicalType": "uuid"
            }, "default": "0123456789abcdef"},
            {"name": "amount", "type": {
                "type": "bytes", "logicalType": "decimal", "precision": 4, "scale": 2
            }, "default": "\u0001\u0024"},
            {"name": "ids", "type": {
                "type": "array", "items": {"type": "string", "logicalType": "uuid"}
            }, "default": ["550e8400-e29b-41d4-a716-446655440000"]}
        ]}"#,
    );
    assert!(contents.contains("apache_avro::Uuid::parse_str"));
    assert!(contents.contains("apache_avro::Uuid::from_bytes"));
    assert!(contents.contains("apache_avro::Decimal::new(vec![1u8, 36u8])"));
    assert!(contents.contains("Uuid(apache_avro::Uuid::parse_str"));
}
