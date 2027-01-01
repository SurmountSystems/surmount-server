//! FDO dlopen note JSON: array of {feature, description, priority, soname}.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteEntry {
    pub feature: String,
    pub description: String,
    pub priority: String,
    pub soname: Vec<String>,
}

pub fn parse_fdo_json(raw: &[u8]) -> Result<Vec<NoteEntry>, String> {
    let text = std::str::from_utf8(raw).map_err(|_| "FDO note JSON is not UTF-8".to_string())?;
    let mut p = Parser { s: text, i: 0 };
    p.skip_ws();
    if p.peek() == Some('[') {
        p.parse_array()
    } else if p.peek() == Some('{') {
        Ok(vec![p.parse_object()?])
    } else {
        Err("FDO note JSON must be an array or object".to_string())
    }
}

struct Parser<'a> {
    s: &'a str,
    i: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<char> {
        self.s[self.i..].chars().next()
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if !c.is_ascii_whitespace() {
                break;
            }
            self.i += c.len_utf8();
        }
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.i += c.len_utf8();
        Some(c)
    }

    fn eat(&mut self, want: char) -> Result<(), String> {
        self.skip_ws();
        match self.bump() {
            Some(c) if c == want => Ok(()),
            other => Err(format!("expected {want:?}, got {other:?}")),
        }
    }

    fn parse_array(&mut self) -> Result<Vec<NoteEntry>, String> {
        self.eat('[')?;
        let mut out = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(']') {
                self.bump();
                break;
            }
            out.push(self.parse_object()?);
            self.skip_ws();
            if self.peek() == Some(',') {
                self.bump();
                continue;
            }
            self.eat(']')?;
            break;
        }
        Ok(out)
    }

    fn parse_object(&mut self) -> Result<NoteEntry, String> {
        self.eat('{')?;
        let mut entry = NoteEntry {
            feature: String::new(),
            description: String::new(),
            priority: String::new(),
            soname: Vec::new(),
        };
        loop {
            self.skip_ws();
            if self.peek() == Some('}') {
                self.bump();
                break;
            }
            let key = self.parse_string()?;
            self.eat(':')?;
            self.skip_ws();
            match key.as_str() {
                "feature" => entry.feature = self.parse_string()?,
                "description" => entry.description = self.parse_string()?,
                "priority" => entry.priority = self.parse_string()?,
                "soname" => {
                    if self.peek() == Some('[') {
                        entry.soname = self.parse_string_array()?;
                    } else {
                        entry.soname = vec![self.parse_string()?];
                    }
                }
                _ => self.skip_value()?,
            }
            self.skip_ws();
            if self.peek() == Some(',') {
                self.bump();
                continue;
            }
            self.eat('}')?;
            break;
        }
        Ok(entry)
    }

    fn parse_string_array(&mut self) -> Result<Vec<String>, String> {
        self.eat('[')?;
        let mut out = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(']') {
                self.bump();
                break;
            }
            out.push(self.parse_string()?);
            self.skip_ws();
            if self.peek() == Some(',') {
                self.bump();
                continue;
            }
            self.eat(']')?;
            break;
        }
        Ok(out)
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.skip_ws();
        self.eat('"')?;
        let mut out = String::new();
        loop {
            let c = self.bump().ok_or("unterminated string")?;
            match c {
                '"' => break,
                '\\' => {
                    let e = self.bump().ok_or("unterminated escape")?;
                    match e {
                        '"' | '\\' | '/' => out.push(e),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let mut hex = String::new();
                            for _ in 0..4 {
                                let h = self.bump().ok_or("bad unicode escape")?;
                                hex.push(h);
                            }
                            let code = u32::from_str_radix(&hex, 16)
                                .map_err(|_| "bad unicode escape".to_string())?;
                            if let Some(ch) = char::from_u32(code) {
                                out.push(ch);
                            }
                        }
                        other => out.push(other),
                    }
                }
                other => out.push(other),
            }
        }
        Ok(out)
    }

    fn skip_value(&mut self) -> Result<(), String> {
        self.skip_ws();
        match self.peek() {
            Some('"') => {
                self.parse_string()?;
            }
            Some('{') => {
                self.bump();
                let mut depth = 1;
                while depth > 0 {
                    match self.bump().ok_or("unterminated object")? {
                        '"' => {
                            self.i -= 1;
                            self.parse_string()?;
                        }
                        '{' => depth += 1,
                        '}' => depth -= 1,
                        _ => {}
                    }
                }
            }
            Some('[') => {
                self.bump();
                let mut depth = 1;
                while depth > 0 {
                    match self.bump().ok_or("unterminated array")? {
                        '"' => {
                            self.i -= 1;
                            self.parse_string()?;
                        }
                        '[' => depth += 1,
                        ']' => depth -= 1,
                        _ => {}
                    }
                }
            }
            Some('t') => self.eat_ident("true")?,
            Some('f') => self.eat_ident("false")?,
            Some('n') => self.eat_ident("null")?,
            Some('-') | Some('0'..='9') => {
                self.bump();
                while matches!(self.peek(), Some('0'..='9' | '.' | 'e' | 'E' | '+' | '-')) {
                    self.bump();
                }
            }
            other => return Err(format!("unexpected value {other:?}")),
        }
        Ok(())
    }

    fn eat_ident(&mut self, ident: &str) -> Result<(), String> {
        for c in ident.chars() {
            if self.bump() != Some(c) {
                return Err(format!("expected {ident}"));
            }
        }
        Ok(())
    }
}
