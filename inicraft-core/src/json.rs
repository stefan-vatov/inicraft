use std::{collections::BTreeMap, fmt};

pub(crate) type Object = BTreeMap<String, Value>;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Value {
    Object(Object),
    String(String),
    Number(String),
    Bool(bool),
    Null,
}

#[derive(Debug)]
pub(crate) enum Error {
    Syntax {
        offset: usize,
        message: &'static str,
    },
    Conversion {
        path: String,
        message: &'static str,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax { offset, message } => {
                write!(f, "invalid JSON at byte {offset}: {message}")
            }
            Self::Conversion { path, message } => write!(f, "{message} at {path}"),
        }
    }
}

pub(crate) fn member_path(parent: &str, key: &str) -> String {
    if !key.is_empty()
        && key
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'))
    {
        format!("{parent}.{key}")
    } else {
        let mut path = format!("{parent}[");
        write_string(&mut path, key);
        path.push(']');
        path
    }
}

pub(crate) fn decode(input: &str) -> Result<Object, Error> {
    let mut parser = Parser {
        rest: input,
        length: input.len(),
    };
    parser.skip_whitespace();
    if !parser.rest.starts_with('{') {
        return Err(Error::Conversion {
            path: "$".into(),
            message: "JSON root must be an object",
        });
    }
    let object = parser.object("$", 0)?;
    parser.skip_whitespace();
    if !parser.rest.is_empty() {
        return Err(parser.syntax("unexpected text after the root object"));
    }
    Ok(object)
}

struct Parser<'a> {
    rest: &'a str,
    length: usize,
}

impl Parser<'_> {
    fn object(&mut self, path: &str, depth: usize) -> Result<Object, Error> {
        self.expect("{")?;
        let mut object = Object::new();
        self.skip_whitespace();
        if self.consume("}") {
            return Ok(object);
        }

        loop {
            self.skip_whitespace();
            let key = self.string()?;
            self.skip_whitespace();
            self.expect(":")?;
            self.skip_whitespace();
            let value = self.value(path, &key, depth)?;
            object.insert(key, value);
            self.skip_whitespace();
            if self.consume("}") {
                return Ok(object);
            }
            self.expect(",")?;
        }
    }

    fn value(&mut self, path: &str, key: &str, depth: usize) -> Result<Value, Error> {
        match self.rest.as_bytes().first() {
            Some(b'{') if depth == 2 => Err(Error::Conversion {
                path: member_path(path, key),
                message: "JSON object exceeds subsection depth",
            }),
            Some(b'{') => self
                .object(&member_path(path, key), depth + 1)
                .map(Value::Object),
            Some(b'[') => Err(Error::Conversion {
                path: member_path(path, key),
                message: "JSON arrays are unsupported",
            }),
            Some(b'"') => self.string().map(Value::String),
            Some(b'-' | b'0'..=b'9') => self.number().map(Value::Number),
            Some(b't') => self.expect("true").map(|()| Value::Bool(true)),
            Some(b'f') => self.expect("false").map(|()| Value::Bool(false)),
            Some(b'n') => self.expect("null").map(|()| Value::Null),
            _ => Err(self.syntax("expected a JSON value")),
        }
    }

    fn number(&mut self) -> Result<String, Error> {
        let start = self.rest;
        self.consume("-");
        if !self.consume("0") {
            self.digits()?;
        }
        if self.consume(".") {
            self.digits()?;
        }
        if self.consume("e") || self.consume("E") {
            if !self.consume("-") {
                self.consume("+");
            }
            self.digits()?;
        }
        // Keep the token verbatim, including integers outside machine range.
        Ok(start[..start.len() - self.rest.len()].to_owned())
    }

    fn digits(&mut self) -> Result<(), Error> {
        let digits_end = self.rest.trim_start_matches(|ch: char| ch.is_ascii_digit());
        if digits_end.len() == self.rest.len() {
            return Err(self.syntax("expected a decimal digit"));
        }
        self.rest = digits_end;
        Ok(())
    }

    fn string(&mut self) -> Result<String, Error> {
        self.expect("\"")?;
        let mut value = String::new();
        loop {
            match self.next_char() {
                Some('"') => return Ok(value),
                Some('\\') => value.push(self.escape()?),
                Some('\0'..='\u{1f}') => return Err(self.syntax("unescaped control in string")),
                Some(ch) => value.push(ch),
                None => return Err(self.syntax("unterminated string")),
            }
        }
    }

    fn escape(&mut self) -> Result<char, Error> {
        match self.next_char() {
            Some(ch @ ('"' | '\\' | '/')) => Ok(ch),
            Some('b') => Ok('\u{8}'),
            Some('f') => Ok('\u{c}'),
            Some('n') => Ok('\n'),
            Some('r') => Ok('\r'),
            Some('t') => Ok('\t'),
            Some('u') => self.unicode_escape(),
            _ => Err(self.syntax("invalid string escape")),
        }
    }

    fn unicode_escape(&mut self) -> Result<char, Error> {
        let first = self.hex_quad()?;
        let codepoint = match first {
            0xd800..=0xdbff => {
                self.expect("\\u")?;
                let second = self.hex_quad()?;
                if !(0xdc00..=0xdfff).contains(&second) {
                    return Err(self.syntax("expected a low surrogate"));
                }
                0x10000 + ((u32::from(first) - 0xd800) << 10) + (u32::from(second) - 0xdc00)
            }
            _ => u32::from(first),
        };
        char::from_u32(codepoint).ok_or_else(|| self.syntax("invalid Unicode scalar value"))
    }

    fn hex_quad(&mut self) -> Result<u16, Error> {
        let hex = self
            .rest
            .get(..4)
            .filter(|text| text.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .ok_or_else(|| self.syntax("expected four hexadecimal digits"))?;
        let value = u16::from_str_radix(hex, 16)
            .map_err(|_| self.syntax("expected four hexadecimal digits"))?;
        self.rest = &self.rest[4..];
        Ok(value)
    }

    fn next_char(&mut self) -> Option<char> {
        let ch = self.rest.chars().next()?;
        self.rest = &self.rest[ch.len_utf8()..];
        Some(ch)
    }

    fn skip_whitespace(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', '\t', '\r', '\n']);
    }

    fn consume(&mut self, prefix: &str) -> bool {
        match self.rest.strip_prefix(prefix) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn expect(&mut self, prefix: &'static str) -> Result<(), Error> {
        if self.consume(prefix) {
            Ok(())
        } else {
            Err(self.syntax(match prefix {
                "{" => "expected an object",
                ":" => "expected ':' after object key",
                "," => "expected ',' or '}' after object member",
                "\"" => "expected a quoted string",
                "\\u" => "expected a low surrogate escape",
                _ => "invalid literal",
            }))
        }
    }

    fn syntax(&self, message: &'static str) -> Error {
        Error::Syntax {
            offset: self.length - self.rest.len() + 1,
            message,
        }
    }
}

pub(crate) fn encode(object: &Object, pretty: bool) -> String {
    let mut output = String::new();
    write_object(&mut output, object, pretty, 0);
    output.push('\n');
    output
}

fn write_object(output: &mut String, object: &Object, pretty: bool, depth: usize) {
    output.push('{');
    for (index, (key, value)) in object.iter().enumerate() {
        if index != 0 {
            output.push(',');
        }
        if pretty {
            indent(output, depth + 1);
        }
        write_string(output, key);
        output.push(':');
        if pretty {
            output.push(' ');
        }
        match value {
            Value::Object(object) => write_object(output, object, pretty, depth + 1),
            Value::String(text) => write_string(output, text),
            Value::Number(number) => output.push_str(number),
            Value::Bool(true) => output.push_str("true"),
            Value::Bool(false) => output.push_str("false"),
            Value::Null => output.push_str("null"),
        }
    }
    if pretty && !object.is_empty() {
        indent(output, depth);
    }
    output.push('}');
}

fn indent(output: &mut String, depth: usize) {
    output.push('\n');
    for _ in 0..depth {
        output.push_str("  ");
    }
}

fn write_string(output: &mut String, text: &str) {
    const HEX: &[u8; 16] = b"0123456789abcdef";

    output.push('"');
    for ch in text.chars() {
        match ch {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\u{8}' => output.push_str("\\b"),
            '\u{c}' => output.push_str("\\f"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            '\0'..='\u{1f}' => {
                let byte = ch as usize;
                output.push_str("\\u00");
                output.push(char::from(HEX[byte >> 4]));
                output.push(char::from(HEX[byte & 0xf]));
            }
            _ => output.push(ch),
        }
    }
    output.push('"');
}
