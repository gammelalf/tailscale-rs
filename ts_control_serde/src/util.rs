//! Serde helpers for control types.

use alloc::{string::{String, ToString}, vec::Vec};
use core::fmt::Write;

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{
    Deserialize, Deserializer, Serializer,
    de::{
        DeserializeOwned,
        value::{BytesDeserializer, SeqDeserializer, StrDeserializer},
    },
};

/// Deserialize from a string field containing base64 by first decoding the base64, then
/// invoking a [`BytesDeserializer`] to produce a `T`.
pub fn deserialize_base64_string<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let str = <&'de str>::deserialize(deserializer)?;

    if str.is_empty() {
        Ok(None)
    } else {
        let bytes = STANDARD
            .decode(str.as_bytes())
            .map_err(|e| serde::de::Error::custom(e.to_string()))?;
        Ok(Some(T::deserialize(BytesDeserializer::new(&bytes))?))
    }
}

/// Deserialize a comma-delimited string field as `Vec<T>`.
pub fn deserialize_string_list<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    let str = <&'de str>::deserialize(deserializer)?;
    if str.is_empty() {
        Ok(Vec::new())
    } else {
        Ok(Vec::<T>::deserialize(SeqDeserializer::new(str.split(',')))?)
    }
}

/// Deserialize a string field as `Option<T>` by treating the empty string as `None`.
pub fn deserialize_string_option<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    let str = <&'de str>::deserialize(deserializer)?;
    if str.is_empty() {
        Ok(None)
    } else {
        Ok(Some(T::deserialize(StrDeserializer::new(str))?))
    }
}

/// Serialize a `Vec<T>` as a comma-delimited string field. Inverse of
/// [`deserialize_string_list`].
pub fn serialize_string_list<S, T>(value: &[T], serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
    T: core::fmt::Display,
{
    let mut out = String::new();
    for (i, v) in value.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write!(&mut out, "{v}").map_err(serde::ser::Error::custom)?;
    }
    serializer.serialize_str(&out)
}

/// Serialize an `Option<T>` as a string field by writing `None` as the empty string. Inverse
/// of [`deserialize_string_option`].
pub fn serialize_string_option<S, T>(
    value: &Option<T>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
    T: core::fmt::Display,
{
    match value {
        Some(v) => {
            let mut out = String::new();
            write!(&mut out, "{v}").map_err(serde::ser::Error::custom)?;
            serializer.serialize_str(&out)
        }
        None => serializer.serialize_str(""),
    }
}

/// Serialize an `Option<T>` to a base64-encoded string field. `None` is written as the
/// empty string. Inverse of [`deserialize_base64_string`].
pub fn serialize_base64_string<S, T>(
    value: &Option<T>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
    T: AsRef<[u8]>,
{
    match value {
        Some(v) => {
            let s = STANDARD.encode(v.as_ref());
            serializer.serialize_str(&s)
        }
        None => serializer.serialize_str(""),
    }
}

/// Produce a deserializer for an optional value of type `$value`. The deserializer for the
/// `$repr` type is run first, then the `$filter_map` fn is used to produce an optional
/// value for the inner `$value` type.
///
/// Intended to be used with types where some range of values is used to indicate
/// optionality, e.g. the empty string, zero, negative numbers, or an explicit sentinel.
///
/// # Examples
///
/// ```rust
/// # use ts_control_serde::mk_option_deserializer;
///
/// mk_option_deserializer!(usize_gt_2, usize, Inner, |val| (val > 2).then_some(Inner(val)));
///
/// #[derive(serde::Deserialize)]
/// struct MyStruct {
///     #[serde(deserialize_with = "usize_gt_2")]
///     value: Option<Inner>
/// }
///
/// #[derive(Debug, PartialEq, serde::Deserialize)]
/// struct Inner(usize);
///
/// let deserialized = serde_json::from_str::<MyStruct>(r#"{"value": 1}"#).unwrap();
/// assert_eq!(deserialized.value, None);
///
/// let deserialized = serde_json::from_str::<MyStruct>(r#"{"value": 4}"#).unwrap();
/// assert_eq!(deserialized.value, Some(Inner(4)));
/// ```
#[macro_export]
macro_rules! mk_option_deserializer {
    ($(#[$meta:meta])* $vis:vis $name:ident, $repr:ty, $value:ty, $filter_map:expr) => {
        $(#[$meta])*
        $vis fn $name<'de, D>(d: D) -> core::result::Result<core::option::Option<$value>, D::Error>
        where
            D: ::serde::Deserializer<'de>,
        {
            use ::serde::Deserialize;

            let v = <$repr>::deserialize(d)?;
            Ok($filter_map(v))
        }
    }
}

crate::mk_option_deserializer!(
    /// Deserialize a derp region id into an optional
    /// [`DerpRegionId`][crate::DerpRegionId]. Zero values are treated as `None`.
    pub derp_region_id, u32, crate::DerpRegionId, |id| {
    core::num::NonZeroU32::new(id).map(crate::DerpRegionId::from)
});

/// Sibling of [`mk_option_deserializer!`]: produce a function suitable for use as
/// `serialize_with`, that maps an `Option<$value>` to the underlying `$repr` via
/// `$to_repr`, then serializes the resulting `$repr` value.
#[macro_export]
macro_rules! mk_option_serializer {
    ($(#[$meta:meta])* $vis:vis $name:ident, $repr:ty, $value:ty, $to_repr:expr) => {
        $(#[$meta])*
        $vis fn $name<S>(
            value: &::core::option::Option<$value>,
            serializer: S,
        ) -> ::core::result::Result<S::Ok, S::Error>
        where
            S: ::serde::Serializer,
        {
            use ::serde::Serialize;
            let v: $repr = $to_repr(value);
            v.serialize(serializer)
        }
    }
}

crate::mk_option_serializer!(
    /// Serialize an optional [`DerpRegionId`][crate::DerpRegionId] as `u32`; `None`
    /// becomes `0`. Inverse of [`derp_region_id`].
    pub derp_region_id_ser, u32, crate::DerpRegionId, |id: &Option<crate::DerpRegionId>| {
    id.map(u32::from).unwrap_or(0)
});

/// Report whether the value is the default for its type.
///
/// Avoid using this function to check large types, as it must actually construct the empty
/// value to perform the check.
pub fn is_default<T>(t: &T) -> bool
where
    T: Default + PartialEq,
{
    t == &T::default()
}
