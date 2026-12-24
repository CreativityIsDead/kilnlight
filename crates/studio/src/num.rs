//! Lenient numbers at the parse boundary: drawing coordinates, widths and pose values may be written with a
//! fraction. They are rounded half away from zero here, so everything after parsing stays integer.

use serde::de::{Deserialize, Deserializer, Error, Visitor};
use std::fmt;
use std::marker::PhantomData;

/// Largest size a fractional number may have. Integers are limited by their type and the range checks.
const HUGE: f64 = 1_000_000.0;

/// An integer, or a container of integers, that may be written with fractions.
pub(crate) trait Rounded: Sized {
    fn rounded<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error>;
}

/// For `#[serde(deserialize_with = "crate::num::round")]`.
pub(crate) fn round<'de, D: Deserializer<'de>, T: Rounded>(d: D) -> Result<T, D::Error> {
    T::rounded(d)
}

struct Whole<T>(PhantomData<T>);

impl<T: TryFrom<i64>> Whole<T> {
    fn fit<E: Error>(v: i64) -> Result<T, E> {
        T::try_from(v).map_err(|_| E::custom(format!("number {v} is out of range")))
    }
}

impl<T: TryFrom<i64>> Visitor<'_> for Whole<T> {
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a number")
    }

    fn visit_i64<E: Error>(self, v: i64) -> Result<T, E> {
        Self::fit(v)
    }

    fn visit_u64<E: Error>(self, v: u64) -> Result<T, E> {
        Self::fit(i64::try_from(v).map_err(|_| E::custom(format!("number {v} is out of range")))?)
    }

    fn visit_f64<E: Error>(self, v: f64) -> Result<T, E> {
        if !v.is_finite() || v.abs() > HUGE {
            return Err(E::custom(format!("number {v} is out of range")));
        }
        Self::fit(v.round() as i64)
    }
}

macro_rules! whole {
    ($($t:ty),*) => {$(
        impl Rounded for $t {
            fn rounded<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                d.deserialize_any(Whole::<$t>(PhantomData))
            }
        }
    )*};
}
whole!(i16, u16, i32, u32, i64);

/// One element of a list.
struct One<T>(T);

impl<'de, T: Rounded> Deserialize<'de> for One<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        T::rounded(d).map(One)
    }
}

impl<T: Rounded> Rounded for Option<T> {
    fn rounded<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Option::<One<T>>::deserialize(d)?.map(|v| v.0))
    }
}

impl<T: Rounded> Rounded for Vec<T> {
    fn rounded<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Vec::<One<T>>::deserialize(d)?.into_iter().map(|v| v.0).collect())
    }
}

impl<T: Rounded, const N: usize> Rounded for [T; N] {
    fn rounded<'de, D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Vec::<T>::rounded(d)?;
        let len = v.len();
        v.try_into().map_err(|_| D::Error::custom(format!("expected {N} numbers, got {len}")))
    }
}
