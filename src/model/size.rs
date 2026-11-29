//! Sizes for `--width`, `--height` and `gui split --sizes`.

use nu_protocol::shell_error::generic::GenericError;
use nu_protocol::{ShellError, Value};
use serde::{Deserialize, Serialize};

/// A length along one axis.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Size {
    /// Logical pixels: `200` or `"200px"`.
    Px(f32),
    /// Percent of the parent: `"30%"`.
    Percent(f32),
    /// A share of the space left over: `"1fr"`, `"2fr"`.
    Fr(f32),
}

impl Size {
    /// Parse an int, a float, or a string like `200`, `200px`, `30%` or `2fr`.
    pub fn from_value(value: &Value) -> Result<Self, ShellError> {
        let span = value.span();
        let bad = |got: &str| {
            ShellError::Generic(
                GenericError::new("Invalid size", format!("'{got}' is not a size"), span)
                    .with_help("use pixels (200 or '200px'), a percent ('30%') or a share ('1fr')"),
            )
        };
        let size = match value {
            Value::Int { val, .. } => Size::Px(*val as f32),
            Value::Float { val, .. } => Size::Px(*val as f32),
            Value::String { val, .. } => {
                let text = val.trim();
                let number = |s: &str| s.trim().parse::<f32>().map_err(|_| bad(val));
                if let Some(n) = text.strip_suffix('%') {
                    Size::Percent(number(n)?)
                } else if let Some(n) = text.strip_suffix("fr") {
                    Size::Fr(number(n)?)
                } else if let Some(n) = text.strip_suffix("px") {
                    Size::Px(number(n)?)
                } else {
                    Size::Px(number(text)?)
                }
            }
            other => return Err(bad(&other.to_abbreviated_string(&Default::default()))),
        };
        let amount = match size {
            Size::Px(n) | Size::Percent(n) | Size::Fr(n) => n,
        };
        if !amount.is_finite() || amount < 0.0 {
            return Err(bad(&format!("{amount}")));
        }
        Ok(size)
    }

    /// Parse a list of sizes.
    pub fn list_from_value(value: &Value) -> Result<Vec<Self>, ShellError> {
        value.as_list()?.iter().map(Self::from_value).collect()
    }

    /// Fraction of `total` pixels this size takes once fixed sizes are
    /// subtracted. Used to turn split sizes into pixel widths.
    pub fn resolve(sizes: &[Size], count: usize, total: f32) -> Vec<f32> {
        let mut sizes: Vec<Size> = sizes.iter().copied().take(count).collect();
        while sizes.len() < count {
            sizes.push(Size::Fr(1.0));
        }
        let fixed: f32 = sizes
            .iter()
            .map(|s| match s {
                Size::Px(n) => *n,
                Size::Percent(p) => total * p / 100.0,
                Size::Fr(_) => 0.0,
            })
            .sum();
        let shares: f32 = sizes
            .iter()
            .map(|s| if let Size::Fr(n) = s { *n } else { 0.0 })
            .sum();
        let left = (total - fixed).max(0.0);
        sizes
            .iter()
            .map(|s| match s {
                Size::Px(n) => *n,
                Size::Percent(p) => total * p / 100.0,
                Size::Fr(n) if shares > 0.0 => left * n / shares,
                Size::Fr(_) => 0.0,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_each_unit() {
        let s = |v: &str| Size::from_value(&Value::test_string(v));
        assert_eq!(s("30%").ok(), Some(Size::Percent(30.0)));
        assert_eq!(s("2fr").ok(), Some(Size::Fr(2.0)));
        assert_eq!(s("200px").ok(), Some(Size::Px(200.0)));
        assert_eq!(s("200").ok(), Some(Size::Px(200.0)));
        assert_eq!(
            Size::from_value(&Value::test_int(40)).ok(),
            Some(Size::Px(40.0))
        );
        assert!(s("wide").is_err());
        assert!(s("-3fr").is_err());
    }

    #[test]
    fn resolves_mixed_sizes() {
        let px = Size::resolve(&[Size::Px(100.0), Size::Fr(1.0), Size::Fr(3.0)], 3, 500.0);
        assert_eq!(px, vec![100.0, 100.0, 300.0]);
        // Missing sizes are one share each.
        let px = Size::resolve(&[Size::Percent(50.0)], 2, 400.0);
        assert_eq!(px, vec![200.0, 200.0]);
    }
}
