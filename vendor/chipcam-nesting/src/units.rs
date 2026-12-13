//! Lengths as typed in a form: a number in the form's units, a fraction, or with its own unit.

pub const MM_PER_IN: f64 = 25.4;

/// The form's unit for bare numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Mm,
    In,
}

impl Unit {
    pub fn parse(s: &str) -> Option<Unit> {
        match s.trim().to_ascii_lowercase().as_str() {
            "mm" | "millimetre" | "millimeter" | "millimetres" | "millimeters" => Some(Unit::Mm),
            "in" | "inch" | "inches" | "\"" => Some(Unit::In),
            _ => None,
        }
    }
    pub fn mm(self) -> f64 {
        match self {
            Unit::Mm => 1.0,
            Unit::In => MM_PER_IN,
        }
    }
}

fn number(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    // "1 1/2", "3/4", "1-1/2", "12.5"
    let neg = s.starts_with('-');
    let s = s.trim_start_matches('-');
    let parts: Vec<&str> = s.split(|c: char| c.is_whitespace() || c == '-').filter(|p| !p.is_empty()).collect();
    let frac = |p: &str| -> Option<f64> {
        if let Some((a, b)) = p.split_once('/') {
            let (a, b): (f64, f64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
            if b == 0.0 {
                return None;
            }
            Some(a / b)
        } else {
            p.parse::<f64>().ok()
        }
    };
    let v = match parts.as_slice() {
        [one] => frac(one)?,
        [whole, f] if f.contains('/') => whole.parse::<f64>().ok()? + frac(f)?,
        _ => return None,
    };
    Some(if neg { -v } else { v })
}

/// A length in mm. The unit given is the one for a bare number.
pub fn parse_length(text: &str, default: Unit) -> Result<f64, String> {
    let lower = text.trim().to_ascii_lowercase();
    let bad = || format!("{text:?} is not a length (try 48, 3/4, 1 1/2 in or 12 mm)");
    let (body, mm_per) = if let Some(b) = lower.strip_suffix("mm") {
        (b, 1.0)
    } else if let Some(b) = lower.strip_suffix("cm") {
        (b, 10.0)
    } else if let Some(b) = lower.strip_suffix("inches").or_else(|| lower.strip_suffix("inch")).or_else(|| lower.strip_suffix("in")) {
        (b, MM_PER_IN)
    } else if let Some(b) = lower.strip_suffix('"') {
        (b, MM_PER_IN)
    } else if let Some(b) = lower.strip_suffix("ft").or_else(|| lower.strip_suffix('\'')) {
        (b, 12.0 * MM_PER_IN)
    } else {
        (lower.as_str(), default.mm())
    };
    let v = number(body).ok_or_else(bad)?;
    if !v.is_finite() {
        return Err(bad());
    }
    Ok(v * mm_per)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }
    #[test]
    fn lengths() {
        assert!(close(parse_length("48", Unit::In).unwrap(), 1219.2));
        assert!(close(parse_length("96 in", Unit::Mm).unwrap(), 2438.4));
        assert!(close(parse_length("3/4", Unit::In).unwrap(), 19.05));
        assert!(close(parse_length("1 1/2 in", Unit::Mm).unwrap(), 38.1));
        assert!(close(parse_length("1-1/2\"", Unit::Mm).unwrap(), 38.1));
        assert!(close(parse_length("12 mm", Unit::In).unwrap(), 12.0));
        assert!(close(parse_length("12.7", Unit::Mm).unwrap(), 12.7));
        assert!(close(parse_length("8ft", Unit::Mm).unwrap(), 2438.4));
        assert!(close(parse_length("1.2 cm", Unit::Mm).unwrap(), 12.0));
        assert!(close(parse_length("-2", Unit::Mm).unwrap(), -2.0));
        assert!(parse_length("abc", Unit::In).is_err());
        assert!(parse_length("1/0", Unit::In).is_err());
        assert!(parse_length("", Unit::In).is_err());
        assert_eq!(Unit::parse("IN"), Some(Unit::In));
    }
}
