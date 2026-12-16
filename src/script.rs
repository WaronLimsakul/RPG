//! # RPG Scripting language parser
//! Everything related to sourcing the script

use std::{
    fmt::Display,
    fs::File,
    io::{self, BufRead, BufReader},
    iter::Peekable,
    result,
    str::Chars,
};

use macroquad::math::Vec2;

use crate::{Dim, Shape, State};

#[derive(Debug)]
pub enum ScriptError {
    IO(io::Error),                // IO error
    Expect(&'static str, String), // Parse error: expect A got B
    Require(&'static str),        // Require something, but not provided
    Invalid(&'static str),        // Invalid input
    Lex(char),                    // Invalid character
    Msg(String),                  // Custom message
}

pub type Result<T> = result::Result<T, ScriptError>;

/// Command allowed in RPG script
// change this -> change source(), command parser
#[derive(Debug, PartialEq)]
enum Command {
    Obj(ObjCmd),           // Object declaration command
    Set(SettingCmd),       // Setting command
    ObjSet(ObjSettingCmd), // Object setting command
}

/// Game setting statement
#[derive(Debug, PartialEq)]
struct SettingCmd {
    what: Setting, // what to set
    value: f32,
}

/// Object declartion statement
#[derive(Debug, PartialEq)]
struct ObjCmd {
    id: String,
    shape: Shape,
    mass: f32,
    dim: Dim,
    pos: (f32, f32), // (x,y) co-ordinate?
}

/// Object setting statement
#[derive(Debug, PartialEq)]
struct ObjSettingCmd {
    id: String,       // object id
    what: ObjSetting, // what to set
    value: f32,
    value2: f32, // in case we need 2 values to capture
}

/// Source the script from file
pub fn source(f: &str) -> Result<State> {
    let src = File::open(f).map_err(|e| ScriptError::IO(e))?;
    let buff_src = BufReader::new(src);

    let mut state = State::new();
    for line in buff_src.lines() {
        let line = line.map_err(|e| ScriptError::IO(e))?;
        match Parser::parse_line(line.as_str())? {
            Some(cmd) => match cmd {
                Command::Obj(ObjCmd {
                    id,
                    shape,
                    mass,
                    dim,
                    pos,
                }) => state
                    .objs
                    .push(crate::Object::new(id, shape, pos.0, pos.1, mass, dim)),
                Command::Set(SettingCmd { what, value }) => match what {
                    Setting::Time => state.time_step = value,
                    Setting::Gravity => state.gravity = value,
                },
                Command::ObjSet(ObjSettingCmd {
                    id,
                    what,
                    value,
                    value2,
                }) => match what {
                    ObjSetting::Speed => {
                        // find obj by its id
                        let obj = state
                            .objs
                            .iter_mut()
                            .find(|obj| &obj.id == &id)
                            .ok_or_else(|| ScriptError::Msg(format!("Can't find object {}", id)))?;
                        obj.vel = Vec2::new(value, value2);
                    }
                },
            },
            None => continue, // skip comment or empty line
        }
    }

    Ok(state)
}

impl Display for ScriptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use ScriptError::*;
        match self {
            IO(io_err) => write!(f, "IO Err: {}", io_err),
            Expect(expected, got) => write!(f, "Expect {}, got {}", expected, got),
            Require(req) => write!(f, "Require {}", req),
            Invalid(what) => write!(f, "Invalid {}", what),
            Msg(msg) => write!(f, "{}", msg),
            Lex(ch) => write!(f, "Invalid lexed character {}", ch),
        }
    }
}

//// TODO: after this part is parser ////

struct Parser<'a> {
    lexer: Lexer<'a>,
}

impl<'a> Parser<'a> {
    /// Create new parser and use it to parse a line
    pub fn parse_line(line: &'a str) -> Result<Option<Command>> {
        Self::new(line).parse_line_internal()
    }

    fn new(line: &'a str) -> Self {
        Self {
            lexer: Lexer::new(line),
        }
    }

    // valid grammar:
    // - Setting statement: <SETTING> ...
    // - Declare statement: LET <id> = ...
    // - Object setting statement: <id> <OBJ_SETTING> ...
    fn parse_line_internal(&mut self) -> Result<Option<Command>> {
        let first = self.lexer.peek()?;
        if first.is_none() {
            return Ok(None);
        }

        let first = first.unwrap();
        match first.ttype {
            TType::Comment => Ok(None),
            TType::Setting(_) => Ok(Some(self.parse_setting()?)),
            TType::KeyWord(KeyWord::Let) => Ok(Some(self.parse_decl()?)),
            TType::ID => Ok(Some(self.parse_obj_setting()?)),
            _ => Err(ScriptError::Expect("Setting or Declaration", first.content)),
        }
    }

    /// Parse setting statement: <SETTING> EQ <NUMBER> SEMI
    fn parse_setting(&mut self) -> Result<Command> {
        let what = match self.next()?.ttype {
            TType::Setting(setting) => setting,
            _ => unreachable!("Non setting in parse_setting"),
        };

        let eq = self.next()?;
        if eq.ttype != TType::Punc(Punc::Eq) {
            return Err(ScriptError::Expect("'='", eq.content));
        }

        let value = self.parse_number()?;

        let semi = self.next()?;
        if semi.ttype != TType::Punc(Punc::Semi) {
            return Err(ScriptError::Expect("';'", semi.content));
        }

        Ok(Command::Set(SettingCmd { what, value }))
    }

    /// Parse obj declaration statement:
    /// LET <ID> EQ <SHAPE> <OTHER_ATTRS> SEMI
    fn parse_decl(&mut self) -> Result<Command> {
        debug_assert_eq!(self.peek()?.ttype, TType::KeyWord(KeyWord::Let));
        self.next()?; // let

        // name of the object
        let id = self.next()?;
        if id.ttype != TType::ID {
            return Err(ScriptError::Expect("object name", id.content));
        }

        let eq = self.next()?; // '='
        if eq.ttype != TType::Punc(Punc::Eq) {
            return Err(ScriptError::Expect("'='", eq.content));
        }

        // define shape first
        let shape_token = self.next()?;
        let shape = match shape_token.ttype {
            TType::Attr(Attr::Shape(s)) => s,
            _ => {
                return Err(ScriptError::Expect("object shape", shape_token.content));
            }
        };

        // Then other attributes
        let mut mass = None;
        let mut dim: Option<Dim> = None;
        let mut pos = None;

        loop {
            let pre_attr = self.next()?;
            // End attribute list with ';'
            if pre_attr.ttype == TType::Punc(Punc::Semi) {
                break;
            }
            match pre_attr.ttype {
                TType::KeyWord(KeyWord::At) => {
                    pos = Some(self.parse_coord()?);
                }
                TType::Attr(Attr::Mass) => {
                    mass = Some(self.parse_positive_number()?);
                }
                TType::Attr(Attr::Width) => {
                    dim = match dim {
                        None => Some(Dim::WH(self.parse_positive_number()?, -1.)),
                        Some(Dim::WH(_, h)) => Some(Dim::WH(self.parse_positive_number()?, h)),
                        Some(Dim::R(_)) => {
                            return Err(ScriptError::Invalid("Radius doesn't go with width"));
                        }
                    };
                }
                TType::Attr(Attr::Height) => {
                    dim = match dim {
                        None => Some(Dim::WH(self.parse_positive_number()?, -1.)),
                        Some(Dim::WH(w, _)) => Some(Dim::WH(w, self.parse_positive_number()?)),
                        Some(Dim::R(_)) => {
                            return Err(ScriptError::Invalid("Radius doesn't go with height"));
                        }
                    };
                }
                TType::Attr(Attr::Radius) => {
                    dim = match dim {
                        None => Some(Dim::R(self.parse_positive_number()?)),
                        _ => return Err(ScriptError::Invalid("Radius already provided")),
                    };
                }
                _ => {
                    return Err(ScriptError::Expect(
                        "Object attribute or ';'",
                        pre_attr.content,
                    ));
                }
            }
        }

        if mass.is_none() {
            return Err(ScriptError::Require("Object mass"));
        }
        if pos.is_none() {
            return Err(ScriptError::Require("Object position"));
        }
        if dim.is_none() {
            return Err(ScriptError::Require("Object dimension"));
        }

        let mass = mass.unwrap();
        let pos = pos.unwrap();
        let dim = dim.unwrap();
        match (&dim, &shape) {
            (Dim::R(_), Shape::Ball) => (),
            (Dim::WH(_, _), Shape::Box) => (),
            _ => {
                return Err(ScriptError::Require("Shape and dimension not compatible"));
            }
        }

        // NOTE: don't have to check ending with ';', already consume in the loop

        Ok(Command::Obj(ObjCmd {
            id: id.content,
            shape,
            mass,
            dim,
            pos,
        }))
    }

    /// Parse object setting command: <id> <OBJ_SETTING> <value>;
    fn parse_obj_setting(&mut self) -> Result<Command> {
        debug_assert_eq!(self.peek()?.ttype, TType::ID);
        let id = self.next()?.content;

        let setting = self.next()?;
        match setting.ttype {
            TType::ObjSetting(ObjSetting::Speed) => {
                let (vx, vy) = self.parse_coord()?;

                let semi = self.next()?;
                if semi.ttype != TType::Punc(Punc::Semi) {
                    return Err(ScriptError::Expect(
                        "end of object setting command",
                        semi.content,
                    ));
                }

                return Ok(Command::ObjSet(ObjSettingCmd {
                    id,
                    what: ObjSetting::Speed,
                    value: vx,
                    value2: vy,
                }));
            }
            _ => {
                return Err(ScriptError::Expect(
                    "Object setting keyword",
                    setting.content,
                ));
            }
        }
    }

    /// Parse co-ordinate: LPAREN <NUMBER> COMMA <NUMBER> RPAREN
    fn parse_coord(&mut self) -> Result<(f32, f32)> {
        let lparen = self.next()?;
        if lparen.ttype != TType::Punc(Punc::LParen) {
            return Err(ScriptError::Expect("'('", lparen.content));
        }

        let x_pos = self.parse_number()?;

        let comma = self.next()?;
        if comma.ttype != TType::Punc(Punc::Comma) {
            return Err(ScriptError::Expect("','", comma.content));
        }

        let y_pos = self.parse_number()?;

        let rparen = self.next()?;
        if rparen.ttype != TType::Punc(Punc::RParen) {
            return Err(ScriptError::Expect("')'", rparen.content));
        }

        Ok((x_pos, y_pos))
    }

    /// Parse number: can be
    /// - negative: NEG <POSITIVE_NUMBER>
    /// - positive: <POSITIVE>_NUMBER
    fn parse_number(&mut self) -> Result<f32> {
        let first = self.peek()?;
        let negative = first.ttype == TType::Punc(Punc::Neg);
        if negative {
            self.next()?; // NEG
            let positive_value = self.parse_positive_number()?;
            Ok(-positive_value)
        } else {
            let positive_value = self.parse_positive_number()?;
            Ok(positive_value)
        }
    }

    /// Parse positive number: can be
    /// - int: <INT>
    /// - float: <INT> DOT <INT>
    /// - 0.something: DOT <INT>
    fn parse_positive_number(&mut self) -> Result<f32> {
        // Check if dot first
        let mut dot = self.peek()?.ttype == TType::Punc(Punc::Dot);

        // must be: <INT> or <INT> DOT <INT>
        // so peel first <INT> out
        let mut int = 0;
        if !dot {
            let int_token = self.next()?;
            if let TType::Int(int_val) = int_token.ttype {
                int = int_val
            } else {
                return Err(ScriptError::Expect("Number", int_token.content));
            }
        }

        // Check dot again after peel the first int
        dot = dot || self.peek()?.ttype == TType::Punc(Punc::Dot);
        // must be: DOT <INT>
        // so peel the decimal part out
        let mut decimal = 0.0;
        if dot {
            self.next()?; // DOT
            // must be <INT>
            let int_token = self.next()?;
            if let TType::Int(int) = int_token.ttype {
                // checked_ilog10 use zero-indexed, have to +1
                let num_digits = int.checked_ilog10().unwrap_or(0) + 1;
                decimal = (int as f32) / 10_f32.powi(num_digits as i32);
            } else {
                return Err(ScriptError::Expect("Number", int_token.content));
            }
        }

        Ok((int as f32) + decimal)
    }

    /// Get next token and expect to have it, otherwise Err
    fn next(&mut self) -> Result<Token> {
        match self.lexer.next()? {
            Some(token) => Ok(token),
            None => Err(ScriptError::Expect("Some token", "none".to_owned())),
        }
    }

    /// Peek the next token and expect to have it, othwerise Err
    fn peek(&mut self) -> Result<Token> {
        match self.lexer.peek()? {
            Some(token) => Ok(token),
            None => Err(ScriptError::Expect("Some token", "none".to_owned())),
        }
    }
}

//// TODO: after this part is lexer ////

/// Command token
#[derive(Clone)]
struct Token {
    ttype: TType,
    content: String,
}

/// Token type
// Change this -> change Lexer::next()
#[derive(PartialEq, Debug, Clone)]
enum TType {
    // these are reserved
    KeyWord(KeyWord),
    Setting(Setting),       // physics setting
    ObjSetting(ObjSetting), // object setting: optional object attribute
    Attr(Attr),             // object attribute

    Punc(Punc),
    ID,
    Comment,  // # ..
    Int(u32), // consecutive number characters
}

/// All valid punctuation character
// Change this -> change Lexer::next(), Lexer::lex_punc()
#[derive(PartialEq, Debug, Clone)]
enum Punc {
    LParen, // '('
    RParen, // ')'
    Comma,  // ','
    Eq,     // '='
    Dot,    // '.'
    Neg,    // '-'
    Semi,   // ';'
}

/// All reserved keyword in RPG script
#[derive(PartialEq, Debug, Clone)]
enum KeyWord {
    Let,
    At,
}

/// Object attributes
// Change this -> change Lexer::lex_word(),
#[derive(PartialEq, Debug, Clone)]
enum Attr {
    Mass,
    Radius,
    Width,
    Height,
    Shape(Shape),
}

/// Physics setting
// Change this -> change Lexer::lex_word(),
#[derive(PartialEq, Debug, Clone)]
enum Setting {
    Gravity,
    Time,
}

/// Object setting
// Change this -> change Lexer::lex_word(),
#[derive(PartialEq, Debug, Clone)]
enum ObjSetting {
    Speed,
}

/// Lexer (parse_line's helper)
struct Lexer<'a> {
    cursor: Peekable<Chars<'a>>,
    cur_token: Option<Token>, // current token in case we peek but not consume yet
}

impl<'a> Lexer<'a> {
    /// Create new Lexer from source
    pub fn new(src: &'a str) -> Self {
        Self {
            cursor: src.chars().peekable(),
            cur_token: None,
        }
    }

    /// Get next token
    pub fn next(&mut self) -> Result<Option<Token>> {
        // in case we already compute when peek
        if self.cur_token.is_some() {
            return Ok(self.cur_token.take());
        }

        self.goto_bread();
        let first = self.cursor.peek();
        if first.is_none() {
            return Ok(None);
        }

        match first.unwrap() {
            '#' => {
                // Skip all the rest
                while self.cursor.next().is_some() {}
                return Ok(Some(Token {
                    ttype: TType::Comment,
                    content: "".to_string(),
                }));
            }
            '(' | ')' | ',' | '=' | '.' | '-' | ';' => Ok(Some(self.lex_punc())),
            'a'..='z' | 'A'..='Z' => Ok(Some(self.lex_word())),
            '0'..='9' => Ok(Some(self.lex_int())),
            ch => Err(ScriptError::Lex(*ch)),
        }
    }

    /// Peek the next token
    pub fn peek(&mut self) -> Result<Option<Token>> {
        if self.cur_token.is_none() {
            self.cur_token = self.next()?;
        }
        Ok(self.cur_token.clone())
    }

    /// Consume and return punctuation token
    /// requires: must be pointing at one
    fn lex_punc(&mut self) -> Token {
        let p = match self.cursor.next().unwrap() {
            '(' => Punc::LParen,
            ')' => Punc::RParen,
            ',' => Punc::Comma,
            '=' => Punc::Eq,
            '.' => Punc::Dot,
            '-' => Punc::Neg,
            ';' => Punc::Semi,
            ch => unreachable!("lex_punc: invalid char {ch}"),
        };
        Token {
            ttype: TType::Punc(p),
            content: "".to_string(),
        }
    }

    /// Consume and return word token (can be keyword or id)
    /// requires: must be pointing at start of it
    fn lex_word(&mut self) -> Token {
        debug_assert!(matches!(self.cursor.peek().unwrap(), 'a'..='z' | 'A'..='Z'));

        // Get the content: first char always alphabet
        let mut content = String::from(self.cursor.next().unwrap());
        loop {
            // Have to peek and consume later, so we don't
            // accidentally consume what is not in this token.
            let next = self.cursor.peek();
            if next.is_none() {
                break;
            }
            let ch = next.unwrap();
            if !matches!(ch, 'a'..='z' | 'A'..='Z' | '0'..='9' | '_') {
                break;
            }
            content.push(self.cursor.next().unwrap());
        }

        // Match content to reserved keyword if possible
        let ttype = match content.to_lowercase().as_ref() {
            "gravity" => TType::Setting(Setting::Gravity),
            "time" => TType::Setting(Setting::Time),
            "let" => TType::KeyWord(KeyWord::Let),
            "at" => TType::KeyWord(KeyWord::At),
            "mass" => TType::Attr(Attr::Mass),
            "radius" => TType::Attr(Attr::Radius),
            "width" => TType::Attr(Attr::Width),
            "height" => TType::Attr(Attr::Height),
            "box" => TType::Attr(Attr::Shape(Shape::Box)),
            "ball" => TType::Attr(Attr::Shape(Shape::Ball)),
            "speed" => TType::ObjSetting(ObjSetting::Speed),
            _ => TType::ID,
        };

        Token { ttype, content }
    }

    /// Consume and return integer (consecutive number characters) token
    /// requires: must be pointing at start of it
    fn lex_int(&mut self) -> Token {
        debug_assert!(matches!(self.cursor.peek().unwrap(), '-' | '0'..='9'));

        // Init content with first char (so '-' not allowed anymore)
        let mut content = String::new();

        loop {
            // Have to peek and consume later, so we don't
            // accidentally consume what is not in this token.
            let next = self.cursor.peek();
            if next.is_none() {
                break;
            }
            let ch = next.unwrap();
            if !matches!(ch, '0'..='9') {
                break;
            }
            content.push(self.cursor.next().unwrap());
        }

        Token {
            ttype: TType::Int(u32::from_str_radix(content.as_ref(), 10).unwrap()),
            content,
        }
    }

    /// Go to closest non-whitespace char.
    /// Do nothing if already there.
    fn goto_bread(&mut self) {
        loop {
            let next = self.cursor.peek();
            if next.is_none() || !next.unwrap().is_whitespace() {
                break;
            }
            self.cursor.next();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::Object;
    use io::Write;

    #[test]
    fn test_src() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        writeln!(
            file,
            r"
            # This set gravity
            gravity = 8.0;

            # This set time-step
            time = 0.5;

            # Set up object
            let x = ball at (1, 2.5) mass 20 radius 10;
            let y = box at (5.1, 6) width 24.2 height 9 mass 2; 

            # That's it
            "
        )
        .unwrap();
        let state = source(file.path().to_str().unwrap()).unwrap();
        assert_eq!(
            state,
            State {
                time: 0.,
                time_step: 0.5,
                running: true,
                gravity: 8.,
                objs: vec![
                    Object::new("x".to_string(), Shape::Ball, 1., 2.5, 20., Dim::R(10.)),
                    Object::new("y".to_string(), Shape::Box, 5.1, 6., 2., Dim::WH(24.2, 9.)),
                ]
            }
        );
    }

    #[test]
    fn test_parse_decl() {
        let mut parser = Parser::new("let x = ball at (1, -20) mass 10.2 radius 2.4;");
        assert_eq!(
            parser.parse_decl().unwrap(),
            Command::Obj(ObjCmd {
                id: "x".to_owned(),
                shape: Shape::Ball,
                mass: 10.2,
                dim: Dim::R(2.4),
                pos: (1., -20.),
            })
        );
    }

    #[test]
    fn test_parse_setting() {
        let mut parser = Parser::new("gravity = 9.8;");
        assert_eq!(
            parser.parse_setting().unwrap(),
            Command::Set(SettingCmd {
                what: Setting::Gravity,
                value: 9.8
            })
        )
    }

    #[test]
    fn test_parse_number() {
        let mut parser = Parser::new("-12.456");
        assert_eq!(parser.parse_number().unwrap(), -12.456);

        let mut parser = Parser::new(".456");
        assert_eq!(parser.parse_number().unwrap(), 0.456);

        let mut parser = Parser::new("-100;"); // there will be something after anyway
        assert_eq!(parser.parse_number().unwrap(), -100.0);
    }
}
