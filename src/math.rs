//! Tiny recursive-descent arithmetic evaluator.
//! Supports + - * / ^, parentheses, unary +/- and postfix %.

#[derive(Clone, Debug)]
struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

pub fn is_math_candidate(input: &str) -> bool {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return false;
    }
    let mut has_digit = false;
    for c in trimmed.chars() {
        if c.is_ascii_digit() {
            has_digit = true;
        } else if !matches!(c, ' ' | '\t' | '+' | '-' | '*' | '/' | '%' | '^' | '(' | ')' | '.' | ',') {
            return false;
        }
    }
    has_digit
}

pub fn eval(input: &str) -> Option<f64> {
    if !is_math_candidate(input) {
        return None;
    }
    let normalized = input.replace(',', ".");
    let mut parser = Parser { bytes: normalized.as_bytes(), pos: 0 };
    let value = parser.expr()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return None;
    }
    if value.is_finite() {
        Some(value)
    } else {
        None
    }
}

pub fn format(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    if value.fract() == 0.0 && value.abs() < 1e15 {
        return format!("{}", value as i64);
    }
    let mut text = format!("{:.10}", value);
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    text
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b' ' | b'\t') {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn take(&mut self, expected: u8) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expr(&mut self) -> Option<f64> {
        let mut value = self.term()?;
        loop {
            match self.peek() {
                Some(b'+') => {
                    self.pos += 1;
                    value += self.term()?;
                }
                Some(b'-') => {
                    self.pos += 1;
                    value -= self.term()?;
                }
                _ => break,
            }
        }
        Some(value)
    }

    fn term(&mut self) -> Option<f64> {
        let mut value = self.power()?;
        loop {
            match self.peek() {
                Some(b'*') => {
                    self.pos += 1;
                    value *= self.power()?;
                }
                Some(b'/') => {
                    self.pos += 1;
                    let divisor = self.power()?;
                    if divisor == 0.0 {
                        return None;
                    }
                    value /= divisor;
                }
                _ => break,
            }
        }
        Some(value)
    }

    fn power(&mut self) -> Option<f64> {
        let base = self.unary()?;
        if self.take(b'^') {
            let exponent = self.power()?;
            Some(base.powf(exponent))
        } else {
            Some(base)
        }
    }

    fn unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(b'+') => {
                self.pos += 1;
                self.unary()
            }
            Some(b'-') => {
                self.pos += 1;
                Some(-self.unary()?)
            }
            _ => self.postfix(),
        }
    }

    fn postfix(&mut self) -> Option<f64> {
        let mut value = self.primary()?;
        while self.take(b'%') {
            value /= 100.0;
        }
        Some(value)
    }

    fn primary(&mut self) -> Option<f64> {
        if self.take(b'(') {
            let value = self.expr()?;
            if !self.take(b')') {
                return None;
            }
            return Some(value);
        }
        self.skip_ws();
        let start = self.pos;
        while let Some(byte) = self.bytes.get(self.pos) {
            if byte.is_ascii_digit() || *byte == b'.' {
                self.pos += 1;
            } else {
                break;
            }
        }
        if start == self.pos {
            return None;
        }
        std::str::from_utf8(&self.bytes[start..self.pos]).ok()?.parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arithmetic() {
        assert_eq!(eval("5*12"), Some(60.0));
        assert_eq!(eval("2+3*4"), Some(14.0));
        assert_eq!(eval("(2+3)*4"), Some(20.0));
        assert_eq!(eval("2^10"), Some(1024.0));
        assert_eq!(eval("50%"), Some(0.5));
        assert_eq!(eval("0.1+0.2"), Some(0.30000000000000004));
        assert_eq!(eval("5/0"), None);
        assert_eq!(eval("calc"), None);
        assert_eq!(eval("5*"), None);
    }
}
