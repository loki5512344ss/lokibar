//! Arithmetic typed into the launcher.

struct Parser<'a> {
    rest: &'a [u8],
    depth: u8,
}

impl Parser<'_> {
    fn peek(&mut self) -> Option<u8> {
        while let [b' ', rest @ ..] = self.rest {
            self.rest = rest;
        }
        self.rest.first().copied()
    }

    fn take(&mut self, wanted: u8) -> bool {
        let found = self.peek() == Some(wanted);
        if found {
            self.rest = &self.rest[1..];
        }
        found
    }

    fn sum(&mut self) -> Option<f64> {
        let mut value = self.product()?;
        loop {
            if self.take(b'+') {
                value += self.product()?;
            } else if self.take(b'-') {
                value -= self.product()?;
            } else {
                return Some(value);
            }
        }
    }

    fn product(&mut self) -> Option<f64> {
        let mut value = self.power()?;
        loop {
            if self.take(b'*') {
                value *= self.power()?;
            } else if self.take(b'/') {
                value /= self.power()?;
            } else if self.take(b'%') {
                value %= self.power()?;
            } else {
                return Some(value);
            }
        }
    }

    fn power(&mut self) -> Option<f64> {
        let base = self.atom()?;
        if self.take(b'^') {
            return Some(base.powf(self.power()?));
        }
        Some(base)
    }

    fn atom(&mut self) -> Option<f64> {
        // Deeply nested input must not overflow the stack.
        self.depth = self.depth.checked_add(1)?;
        if self.depth > 40 {
            return None;
        }
        let value = if self.take(b'-') {
            -self.atom()?
        } else if self.take(b'(') {
            let inner = self.sum()?;
            self.take(b')').then_some(inner)?
        } else {
            self.number()?
        };
        self.depth -= 1;
        Some(value)
    }

    fn number(&mut self) -> Option<f64> {
        self.peek()?;
        let end = self
            .rest
            .iter()
            .position(|c| !(c.is_ascii_digit() || *c == b'.'))
            .unwrap_or(self.rest.len());
        let (digits, rest) = self.rest.split_at(end);
        self.rest = rest;
        std::str::from_utf8(digits).ok()?.parse().ok()
    }
}

/// The value of an expression; a bare number is not one.
pub fn eval(text: &str) -> Option<f64> {
    let text = text.replace(',', ".");
    let operator = text
        .trim_start_matches('-')
        .contains(['+', '-', '*', '/', '%', '^']);
    if !operator || !text.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let mut parser = Parser {
        rest: text.as_bytes(),
        depth: 0,
    };
    let value = parser.sum()?;
    (parser.peek().is_none() && value.is_finite()).then_some(value)
}

/// Up to six decimals, without trailing zeros.
pub fn format(value: f64) -> String {
    let text = format!("{value:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}
