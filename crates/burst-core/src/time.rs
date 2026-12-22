//! Instants as the API reads and writes them.
//!
//! REST responses write an instant in UTC with a `+00:00` offset; serialized
//! structs (events, exports) write it with `Z`. Either way the fraction of a
//! second has 0, 3, 6 or 9 digits: as few groups of three as hold every
//! non-zero digit. Clients and other replicas read these strings, so the
//! format must not change.

use jiff::{Timestamp, tz::Offset};

/// Digits of the fraction of a second to write for `ts`.
fn precision(ts: Timestamp) -> usize {
    let nanos = ts.subsec_nanosecond().unsigned_abs();
    if nanos == 0 {
        0
    } else if nanos.is_multiple_of(1_000_000) {
        3
    } else if nanos.is_multiple_of(1_000) {
        6
    } else {
        9
    }
}

/// `ts` in RFC 3339 with a `+00:00` offset, as REST responses write it.
pub fn rfc3339(ts: impl Into<Timestamp>) -> String {
    let ts = ts.into();
    format!("{:.*}", precision(ts), ts.display_with_offset(Offset::UTC))
}

/// `ts` in RFC 3339 with `Z`, as serialized structs write it.
pub fn rfc3339_z(ts: Timestamp) -> String {
    format!("{:.*}", precision(ts), ts)
}

/// Reads an RFC 3339 date-time: `YYYY-MM-DD`, then `T`, `t` or a space, then
/// `hh:mm:ss`, an optional fraction, and `Z`, `z` or `±hh:mm`. Fraction
/// digits past the ninth are dropped.
pub fn parse_rfc3339(s: &str) -> Option<Timestamp> {
    let b = s.as_bytes();
    let digits = |from: usize, to: usize| {
        b.get(from..to)
            .is_some_and(|d| d.iter().all(u8::is_ascii_digit))
    };
    let at = |i: usize, c: u8| b.get(i) == Some(&c);
    let date_time = digits(0, 4)
        && at(4, b'-')
        && digits(5, 7)
        && at(7, b'-')
        && digits(8, 10)
        && matches!(b.get(10), Some(b'T' | b't' | b' '))
        && digits(11, 13)
        && at(13, b':')
        && digits(14, 16)
        && at(16, b':')
        && digits(17, 19);
    if !date_time {
        return None;
    }
    let mut i = 19;
    let mut fraction = 19..19;
    if at(i, b'.') {
        let start = i + 1;
        i = start;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if i == start {
            return None;
        }
        fraction = start..i;
    }
    let offset = match b.get(i) {
        Some(b'Z' | b'z') => i + 1 == b.len(),
        Some(b'+' | b'-') => {
            i + 6 == b.len() && digits(i + 1, i + 3) && at(i + 3, b':') && digits(i + 4, i + 6)
        }
        _ => false,
    };
    if !offset {
        return None;
    }
    if fraction.len() > 9 {
        let kept = fraction.start + 9;
        return format!("{}{}", &s[..kept], &s[fraction.end..]).parse().ok();
    }
    s.parse().ok()
}

/// Serde for a [`Timestamp`] field, written with `Z` and read as RFC 3339:
/// `#[serde(with = "burst_core::time::utc")]`.
pub mod utc {
    use jiff::Timestamp;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(ts: &Timestamp, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&super::rfc3339_z(*ts))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Timestamp, D::Error> {
        let s = <std::borrow::Cow<'de, str>>::deserialize(deserializer)?;
        super::parse_rfc3339(&s)
            .ok_or_else(|| serde::de::Error::custom(format!("not an RFC 3339 date-time: {s:?}")))
    }

    /// The same for an `Option<Timestamp>` field; pair it with
    /// `#[serde(default)]` so a missing field reads as `None`.
    pub mod option {
        use jiff::Timestamp;
        use serde::{Deserialize, Deserializer, Serializer};

        pub fn serialize<S: Serializer>(
            ts: &Option<Timestamp>,
            serializer: S,
        ) -> Result<S::Ok, S::Error> {
            match ts {
                Some(ts) => super::serialize(ts, serializer),
                None => serializer.serialize_none(),
            }
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(
            deserializer: D,
        ) -> Result<Option<Timestamp>, D::Error> {
            let s = <Option<std::borrow::Cow<'de, str>>>::deserialize(deserializer)?;
            s.map(|s| {
                super::super::parse_rfc3339(&s).ok_or_else(|| {
                    serde::de::Error::custom(format!("not an RFC 3339 date-time: {s:?}"))
                })
            })
            .transpose()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    #[test]
    fn rest_strings_use_an_offset_and_groups_of_three_digits() {
        assert_eq!(
            rfc3339(at("2026-09-24T15:00:00Z")),
            "2026-09-24T15:00:00+00:00"
        );
        assert_eq!(
            rfc3339(at("2026-09-24T15:00:00.5Z")),
            "2026-09-24T15:00:00.500+00:00"
        );
        assert_eq!(
            rfc3339(at("2026-09-24T15:00:00.12Z")),
            "2026-09-24T15:00:00.120+00:00"
        );
        assert_eq!(
            rfc3339(at("2026-09-24T15:00:00.1234Z")),
            "2026-09-24T15:00:00.123400+00:00"
        );
        assert_eq!(
            rfc3339(at("2026-09-24T15:00:00.123456789Z")),
            "2026-09-24T15:00:00.123456789+00:00"
        );
        assert_eq!(
            rfc3339(at("2026-09-24T17:00:00+02:00")),
            "2026-09-24T15:00:00+00:00"
        );
    }

    #[test]
    fn serialized_strings_use_z() {
        assert_eq!(
            rfc3339_z(at("2026-09-24T15:00:00Z")),
            "2026-09-24T15:00:00Z"
        );
        assert_eq!(
            rfc3339_z(at("2026-09-24T15:00:00.123456Z")),
            "2026-09-24T15:00:00.123456Z"
        );
        assert_eq!(
            rfc3339_z(at("2026-09-24T15:00:00.000001Z")),
            "2026-09-24T15:00:00.000001Z"
        );
    }

    #[test]
    fn reads_rfc3339_only() {
        for ok in [
            "2026-09-24T15:00:00Z",
            "2026-09-24t15:00:00z",
            "2026-09-24 15:00:00Z",
            "2026-09-24T17:00:00+02:00",
            "2026-09-24T15:00:00.5Z",
        ] {
            assert!(parse_rfc3339(ok).is_some(), "{ok}");
        }
        for refused in [
            "2026-09-24T15:00Z",
            "2026-09-24T15:00:00",
            "20260924T150000Z",
            "2026-09-24T15:00:00+0200",
            "2026-09-24T15:00:00Z[Europe/Paris]",
            "+002026-09-24T15:00:00Z",
            "2026-09-24T15:00:00.Z",
            "2026-09-24T15:00:00Z ",
        ] {
            assert_eq!(parse_rfc3339(refused), None, "{refused}");
        }
        assert_eq!(
            parse_rfc3339("2026-09-24T15:00:00.1234567899Z"),
            Some(at("2026-09-24T15:00:00.123456789Z"))
        );
    }
}
