use crate::Result;
/// Small bounded recursive descent parser. Distances normalize to meters;
/// arithmetic supports explicit units on terms (e.g. `1 m/4`, `250 mm`).
#[derive(Clone, Copy)]
pub enum Quantity {
    Distance,
    Angle,
    Scalar,
    Percent,
    /// A multiplier, with an optional percent unit (0.5 and 50% agree).
    ScaleFactor,
}
pub fn parse(text: &str) -> Result<f64> {
    parse_quantity(text, Quantity::Distance)
}
pub fn parse_quantity(text: &str, quantity: Quantity) -> Result<f64> {
    parse_strict(text, quantity).or_else(|e| typed_after_shown(text, quantity).ok_or(e))
}

/// #671: a number typed after a field's shown value and unit (`0 m` then
/// `1`, so `0 m1`) replaces the value, in the shown unit unless it brings
/// its own (`0 m5 cm` is 5 cm). Only tried when the whole text isn't an
/// expression, so `1 m/4` and `3' 6"` read as before.
fn typed_after_shown(text: &str, quantity: Quantity) -> Option<f64> {
    let t = text.trim();
    let is_number = |c: char| c.is_ascii_digit() || c == '.';
    let number_end = t
        .char_indices()
        .find(|&(i, c)| !(is_number(c) || (i == 0 && matches!(c, '-' | '+'))))?
        .0;
    let after = t[number_end..].trim_start();
    let is_unit = |c: char| c.is_alphabetic() || !c.is_ascii() || matches!(c, '%' | '\'' | '"');
    let unit_len = after.find(|c: char| !is_unit(c)).unwrap_or(after.len());
    if number_end == 0 || unit_len == 0 {
        return None;
    }
    let (unit, rest) = after.split_at(unit_len);
    let rest = rest.trim_start();
    if !rest.starts_with(is_number) {
        return None;
    }
    let shown_len = t.len() - rest.len();
    parse_strict(&t[..shown_len], quantity).ok()?;
    let brings_unit = rest.trim_end().ends_with(is_unit);
    if brings_unit {
        parse_strict(rest, quantity).ok()
    } else {
        parse_strict(&format!("{rest} {unit}"), quantity).ok()
    }
}

fn parse_strict(text: &str, quantity: Quantity) -> Result<f64> {
    if text.len() > 256 {
        return Err("Expression is too long".into());
    }
    let mut p = Parser {
        s: text.as_bytes(),
        i: 0,
        depth: 0,
        quantity,
        units: crate::units::current(),
        saw_unit: false,
    };
    let mut v = p.expr()?;
    p.ws();
    if p.i != p.s.len() || !v.is_finite() {
        return Err(
            "Enter a finite number or expression with m, cm, mm, µm, km, in, ft, yd, mi or gu"
                .into(),
        );
    }
    // A distance typed with no unit at all is in the Default Unit; once any
    // term has a unit, plain numbers are factors (`1 m/4`).
    if matches!(quantity, Quantity::Distance) && !p.saw_unit {
        v *= p.units.default_unit.metres(&p.units);
    }
    Ok(v)
}
struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    depth: usize,
    quantity: Quantity,
    units: crate::units::DistanceUnits,
    saw_unit: bool,
}
impl Parser<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: u8) -> bool {
        self.ws();
        if self.s.get(self.i) == Some(&c) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn expr(&mut self) -> Result<f64> {
        let mut v = self.term()?;
        loop {
            if self.eat(b'+') {
                v += self.term()?;
            } else if self.eat(b'-') {
                v -= self.term()?;
            } else {
                break;
            }
        }
        Ok(v)
    }
    fn term(&mut self) -> Result<f64> {
        let mut v = self.atom()?;
        loop {
            if self.eat(b'*') {
                v *= self.atom()?;
            } else if self.eat(b'/') {
                let d = self.atom()?;
                if d == 0. {
                    return Err("Division by zero".into());
                }
                v /= d;
            } else {
                break;
            }
        }
        Ok(v)
    }
    fn atom(&mut self) -> Result<f64> {
        self.ws();
        if self.eat(b'-') {
            return Ok(-self.atom()?);
        }
        if self.eat(b'+') {
            return self.atom();
        }
        self.depth += 1;
        if self.depth > 32 {
            return Err("Expression nesting limit".into());
        }
        let mut v = if self.eat(b'(') {
            let n = self.expr()?;
            if !self.eat(b')') {
                return Err("Missing closing parenthesis".into());
            }
            n
        } else {
            let start = self.i;
            while self.i < self.s.len()
                && (self.s[self.i].is_ascii_digit() || self.s[self.i] == b'.')
            {
                self.i += 1;
            }
            if self.i == start {
                return Err("Expected a number".into());
            }
            std::str::from_utf8(&self.s[start..self.i])
                .map_err(|_| "Invalid text")?
                .parse::<f64>()
                .map_err(|_| "Invalid number")?
        };
        self.ws();
        let start = self.i;
        while self.i < self.s.len()
            && (self.s[self.i].is_ascii_alphabetic()
                || self.s[self.i] >= 128
                || self.s[self.i] == b'%')
        {
            self.i += 1;
        }
        // Feet and inch marks: 3' 6" (English units).
        if self.i == start && matches!(self.s.get(self.i), Some(b'\'' | b'"')) {
            self.i += 1;
        }
        let unit = std::str::from_utf8(&self.s[start..self.i]).map_err(|_| "Invalid unit")?;
        if matches!(self.quantity, Quantity::Distance) && !unit.is_empty() {
            self.saw_unit = true;
        }
        v *= match (self.quantity, unit) {
            (_, "") => 1.,
            (Quantity::Distance, "m") => 1.,
            (Quantity::Distance, "cm") => 0.01,
            (Quantity::Distance, "mm") => 0.001,
            (Quantity::Distance, "µm" | "um") => 1e-6,
            (Quantity::Distance, "km") => 1000.,
            (Quantity::Distance, "in" | "\"") => 0.0254,
            (Quantity::Distance, "mil") => 0.0000254,
            (Quantity::Distance, "ft" | "'") => 0.3048,
            (Quantity::Distance, "yd") => 0.9144,
            (Quantity::Distance, "mi") => 1609.344,
            (Quantity::Distance, "gu") => self.units.meters_per_game_unit,
            (Quantity::Percent, "%") => 1.,
            (Quantity::ScaleFactor, "%") => 0.01,
            (Quantity::Angle, "deg" | "°") => 1.,
            (Quantity::Angle, "rad") => 180. / std::f64::consts::PI,
            _ => return Err("Unit is incompatible with this field".into()),
        };
        // 3' 6": inches right after feet add to them.
        if unit == "'" {
            self.ws();
            if self.s.get(self.i).is_some_and(u8::is_ascii_digit) {
                v += self.atom()?;
            }
        }
        self.depth -= 1;
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #671: typing after the shown value and unit replaces the value.
    #[test]
    fn a_number_typed_after_the_unit_replaces_the_value() {
        let d = |t| parse_quantity(t, Quantity::Distance).unwrap();
        assert_eq!(d("0 m1"), 1.0);
        assert_eq!(d("0 m 2.5"), 2.5);
        assert!((d("0 m5 cm") - 0.05).abs() < 1e-12);
        assert!((d("12 mm3") - 0.003).abs() < 1e-12);
        assert_eq!(parse_quantity("0°45", Quantity::Angle).unwrap(), 45.0);
        assert_eq!(parse_quantity("100 %50", Quantity::Percent).unwrap(), 50.0);
        // Expressions read as before.
        assert_eq!(d("1 m/4"), 0.25);
        assert!((d("3' 6\"") - 1.0668).abs() < 1e-9);
        // Still refused: no shown unit, or nothing a number.
        assert!(parse_quantity("0 1", Quantity::Distance).is_err());
        assert!(parse_quantity("0 mx", Quantity::Distance).is_err());
        assert!(parse_quantity("0 m1x", Quantity::Distance).is_err());
    }
}
