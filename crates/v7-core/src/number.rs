//! Decimal numbers in configuration values ("12.5", "0.85", "1e-3").
//!
//! `str::parse::<f64>` brings core's general decimal-to-float conversion: a
//! 10 KB table and the code around it, for inputs no configuration holds.
//! This accepts the same text and converts it with two exact steps.
//!
//! A number of up to 15 significant digits whose power of ten is within
//! 10^22 has both parts exact as `f64`, so their product or quotient is the
//! correctly rounded result, the same value core returns. Longer or more
//! extreme numbers are still accepted and may differ from core's result in
//! the last binary digit.

/// The value of `text`, with the grammar of `str::parse::<f64>`: an optional
/// sign, then `inf`, `infinity` or `nan` in any case, or digits with an
/// optional point and an optional exponent (`1`, `1.`, `.5`, `2.5e-3`).
#[must_use]
pub fn float(text: &str) -> Option<f64> {
    let (negative, rest) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let value = if rest.eq_ignore_ascii_case("inf") || rest.eq_ignore_ascii_case("infinity") {
        f64::INFINITY
    } else if rest.eq_ignore_ascii_case("nan") {
        f64::NAN
    } else {
        decimal(rest)?
    };
    Some(if negative { -value } else { value })
}
/// [`float`] rounded to `f32`.
#[must_use]
pub fn float32(text: &str) -> Option<f32> {
    // Rounding to the nearest `f32` is the conversion wanted here.
    #[allow(clippy::cast_possible_truncation)]
    float(text).map(|value| value as f32)
}
/// Unsigned digits with an optional point and exponent.
fn decimal(text: &str) -> Option<f64> {
    let (number, exponent) = match text.find(['e', 'E']) {
        Some(at) => (text.get(..at)?, Some(text.get(at + 1..)?)),
        None => (text, None),
    };
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    if whole.is_empty() && fraction.is_empty() {
        return None;
    }
    // Up to 19 significant digits fit a u64; later ones only move the scale.
    let (mut digits, mut scale, mut kept) = (0_u64, 0_i32, 0_u32);
    for (byte, fractional) in whole
        .bytes()
        .map(|b| (b, false))
        .chain(fraction.bytes().map(|b| (b, true)))
    {
        if !byte.is_ascii_digit() {
            return None;
        }
        if kept < 19 {
            digits = digits * 10 + u64::from(byte - b'0');
            kept += u32::from(digits != 0);
            scale -= i32::from(fractional);
        } else {
            scale += i32::from(!fractional);
        }
    }
    if let Some(exponent) = exponent {
        let unsigned = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
        if unsigned.is_empty() || !unsigned.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        // Past any finite value either way; the scaling below saturates.
        let value = unsigned.parse::<i32>().map_or(10_000, |v| v.min(10_000));
        scale += if exponent.starts_with('-') {
            -value
        } else {
            value
        };
    }
    // Exact below 2^53.
    #[allow(clippy::cast_precision_loss)]
    let mut value = digits as f64;
    // 10^22 is the largest power of ten an f64 holds exactly.
    while scale != 0 && value != 0.0 && value.is_finite() {
        let step = scale.unsigned_abs().min(22);
        let power = (0..step).fold(1.0_f64, |power, _| power * 10.0);
        if scale > 0 {
            value *= power;
            scale -= step.cast_signed();
        } else {
            value /= power;
            scale += step.cast_signed();
        }
    }
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::{float, float32};
    #[test]
    fn matches_core_for_configuration_values() {
        for text in [
            "0",
            "1",
            "12",
            "12.5",
            "0.85",
            ".5",
            "1.",
            "007.250",
            "-3.75",
            "+2",
            "1e3",
            "2.5e-3",
            "1E2",
            "0.1",
            "0.2",
            "0.3",
            "0.7",
            "1.15",
            "100",
            "128",
            "0.001",
            "33.333",
            "1e22",
            "1e-22",
            "123456789012345",
            "0.000001",
            "-0",
            "0e5",
            "1e+2",
            "9.75",
            "13.3",
            "0.95",
        ] {
            let (ours, core) = (float(text).unwrap(), text.parse::<f64>().unwrap());
            assert_eq!(ours.to_bits(), core.to_bits(), "{text}");
            let (ours, core) = (float32(text).unwrap(), text.parse::<f32>().unwrap());
            assert_eq!(ours.to_bits(), core.to_bits(), "{text}");
        }
    }
    #[test]
    fn matches_core_for_every_short_decimal() {
        // Every value of up to four digits at every scale a setting uses.
        for digits in 0..10_000_u32 {
            for places in 0..5 {
                let text = alloc_free(digits, places);
                let text = core::str::from_utf8(&text.0[..text.1]).unwrap();
                assert_eq!(
                    float(text).unwrap().to_bits(),
                    text.parse::<f64>().unwrap().to_bits(),
                    "{text}"
                );
                assert_eq!(
                    float32(text).unwrap().to_bits(),
                    text.parse::<f32>().unwrap().to_bits(),
                    "{text}"
                );
            }
        }
    }
    #[test]
    fn reads_back_every_ratio_a_session_file_writes() {
        extern crate alloc;
        // Session files store split ratios with `{}`; a fixed pseudo-random
        // walk over (0, 1) plus the plain fractions.
        let mut state = 0x9e37_79b9_u32;
        for index in 0..200_000_u32 {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            #[allow(clippy::cast_precision_loss)]
            let ratio = if index < 1000 {
                index as f32 / 1000.0
            } else {
                (state >> 8) as f32 / 16_777_216.0
            };
            let text = alloc::format!("{ratio}");
            assert_eq!(float32(&text).unwrap().to_bits(), ratio.to_bits(), "{text}");
        }
    }
    /// `digits` with `places` of them after the point, such as "12.34".
    fn alloc_free(digits: u32, places: usize) -> ([u8; 12], usize) {
        let mut text = [b'0'; 12];
        let mut rest = digits;
        let mut at = 12;
        for index in 0..6 {
            if index == places && places > 0 {
                at -= 1;
                text[at] = b'.';
            }
            at -= 1;
            text[at] = b'0' + u8::try_from(rest % 10).unwrap();
            rest /= 10;
        }
        text.copy_within(at.., 0);
        (text, 12 - at)
    }
    #[test]
    fn accepts_and_rejects_what_core_does() {
        for text in [
            "", ".", "e5", "1e", "1e+", "+", "-", "1.2.3", " 1", "1 ", "1_0", "0x10", "1,5", "in",
            "infinit", "nan1", "--1", "+-1", "1e5.5", "١",
        ] {
            assert!(text.parse::<f64>().is_err(), "{text}");
            assert_eq!(float(text), None, "{text}");
        }
        for text in [
            "inf",
            "-inf",
            "+infinity",
            "INF",
            "Infinity",
            "1e999",
            "-1e999",
        ] {
            assert_eq!(float(text), text.parse::<f64>().ok(), "{text}");
        }
        assert!(float("nan").unwrap().is_nan() && float("-NaN").unwrap().is_nan());
        assert_eq!(float("1e-999"), Some(0.0));
        assert_eq!(float("0e999"), Some(0.0));
        // Long inputs stay within one unit in the last place.
        for text in [
            "3.14159265358979323846264338327950288",
            "123456789012345678901234567890",
        ] {
            let (ours, core) = (float(text).unwrap(), text.parse::<f64>().unwrap());
            assert!(ours.to_bits().abs_diff(core.to_bits()) <= 1, "{text}");
        }
    }
}
