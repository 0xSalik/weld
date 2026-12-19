//! Query language shared by issues/PRs/projects/builds (PROMPT §5.4).
//!
//! Grammar (subset covering observed examples):
//!   query   := or_expr [ "order by" quoted [asc|desc] ]
//!   or_expr := and_expr ("or" and_expr)*
//!   and_expr:= unary ("and" unary)*          (implicit and also allowed)
//!   unary   := "not" unary | "(" or_expr ")" | pred
//!   pred    := quoted ("is"|"is not"|"contains"|"before"|"after") value
//!            | "children" "of" quoted | "forks" "of" quoted
//!            | "mine" | "current" | bareword
//! Errors carry a character position for UI hints/autocomplete.

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Pred {
        field: String,
        op: String,
        value: String,
    },
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Not(Box<Expr>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Query {
    pub expr: Option<Expr>,
    pub order_by: Option<(String, bool)>, // (field, desc)
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Word(String),
    Str(String),
    LParen,
    RParen,
}

fn tokenize(input: &str) -> Result<Vec<(Tok, usize)>, String> {
    let chars: Vec<char> = input.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '(' {
            toks.push((Tok::LParen, i));
            i += 1;
        } else if c == ')' {
            toks.push((Tok::RParen, i));
            i += 1;
        } else if c == '"' {
            let start = i;
            i += 1;
            let mut s = String::new();
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 1;
                }
                s.push(chars[i]);
                i += 1;
            }
            if i >= chars.len() {
                return Err(format!("unterminated string at position {start}"));
            }
            i += 1;
            toks.push((Tok::Str(s), start));
        } else {
            let start = i;
            let mut s = String::new();
            while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '(' && chars[i] != ')'
            {
                s.push(chars[i]);
                i += 1;
            }
            toks.push((Tok::Word(s), start));
        }
    }
    Ok(toks)
}

struct Parser {
    toks: Vec<(Tok, usize)>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos).map(|(t, _)| t)
    }
    fn peek_pos(&self) -> usize {
        self.toks.get(self.pos).map(|(_, p)| *p).unwrap_or(0)
    }
    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).map(|(t, _)| t.clone());
        if t.is_some() {
            self.pos += 1;
        }
        t
    }
    fn word_is(&self, w: &str) -> bool {
        matches!(self.peek(), Some(Tok::Word(s)) if s.eq_ignore_ascii_case(w))
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_and()?;
        while self.word_is("or") {
            self.next();
            let rhs = self.parse_and()?;
            lhs = Expr::Or(Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_unary()?;
        loop {
            if self.word_is("and") {
                self.next();
                let rhs = self.parse_unary()?;
                lhs = Expr::And(Box::new(lhs), Box::new(rhs));
            } else if matches!(self.peek(), Some(Tok::Word(_)) | Some(Tok::Str(_)))
                && !self.word_is("order")
                && !self.word_is("or")
            {
                // implicit AND between adjacent predicates
                let rhs = self.parse_unary()?;
                lhs = Expr::And(Box::new(lhs), Box::new(rhs));
            } else {
                break;
            }
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        if self.word_is("not") {
            self.next();
            return self.parse_unary().map(|e| Expr::Not(Box::new(e)));
        }
        if matches!(self.peek(), Some(Tok::LParen)) {
            self.next();
            let e = self.parse_or()?;
            match self.next() {
                Some(Tok::RParen) => return Ok(e),
                _ => return Err(format!("expected ')' at position {}", self.peek_pos())),
            }
        }
        self.parse_pred()
    }

    fn parse_value(&mut self) -> Result<String, String> {
        match self.next() {
            Some(Tok::Str(s)) | Some(Tok::Word(s)) => Ok(s),
            _ => Err(format!("expected value at position {}", self.peek_pos())),
        }
    }

    fn parse_pred(&mut self) -> Result<Expr, String> {
        match self.peek().cloned() {
            Some(Tok::Str(field)) => {
                self.next();
                // operator
                let op = if self.word_is("is") {
                    self.next();
                    if self.word_is("not") {
                        self.next();
                        "is not".to_string()
                    } else {
                        "is".to_string()
                    }
                } else if self.word_is("contains") {
                    self.next();
                    "contains".to_string()
                } else if self.word_is("before") {
                    self.next();
                    "before".to_string()
                } else if self.word_is("after") {
                    self.next();
                    "after".to_string()
                } else {
                    return Err(format!(
                        "expected operator after field at position {}",
                        self.peek_pos()
                    ));
                };
                let value = self.parse_value()?;
                Ok(Expr::Pred { field, op, value })
            }
            Some(Tok::Word(w)) => {
                let low = w.to_ascii_lowercase();
                if low == "mine" || low == "current" {
                    self.next();
                    return Ok(Expr::Pred {
                        field: "__macro".into(),
                        op: "is".into(),
                        value: low,
                    });
                }
                if low == "children" || low == "forks" {
                    self.next();
                    if !self.word_is("of") {
                        return Err(format!("expected 'of' at position {}", self.peek_pos()));
                    }
                    self.next();
                    let v = self.parse_value()?;
                    return Ok(Expr::Pred {
                        field: format!("__{low}"),
                        op: "is".into(),
                        value: v,
                    });
                }
                if low == "order" {
                    return Err(format!(
                        "unexpected 'order' at position {}",
                        self.peek_pos()
                    ));
                }
                self.next();
                Ok(Expr::Pred {
                    field: "*".into(),
                    op: "contains".into(),
                    value: w,
                })
            }
            _ => Err(format!(
                "expected predicate at position {}",
                self.peek_pos()
            )),
        }
    }
}

/// Parse a query string. Empty input matches everything.
pub fn parse(input: &str) -> Result<Query, String> {
    let toks = tokenize(input)?;
    if toks.is_empty() {
        return Ok(Query {
            expr: None,
            order_by: None,
        });
    }
    let mut p = Parser { toks, pos: 0 };
    let expr = p.parse_or()?;
    let mut order_by = None;
    if p.word_is("order") {
        p.next();
        if !p.word_is("by") {
            return Err(format!(
                "expected 'by' after 'order' at position {}",
                p.peek_pos()
            ));
        }
        p.next();
        let field = p.parse_value()?;
        let desc = if p.word_is("desc") {
            p.next();
            true
        } else if p.word_is("asc") {
            p.next();
            false
        } else {
            false
        };
        order_by = Some((field, desc));
    }
    if p.pos < p.toks.len() {
        return Err(format!(
            "unexpected trailing input at position {}",
            p.peek_pos()
        ));
    }
    Ok(Query {
        expr: Some(expr),
        order_by,
    })
}

/// Evaluate against a field map (field name -> value). `*` searches all values.
pub fn matches(
    expr: &Expr,
    fields: &std::collections::HashMap<String, String>,
    current_user: Option<&str>,
) -> bool {
    match expr {
        Expr::And(a, b) => matches(a, fields, current_user) && matches(b, fields, current_user),
        Expr::Or(a, b) => matches(a, fields, current_user) || matches(b, fields, current_user),
        Expr::Not(a) => !matches(a, fields, current_user),
        Expr::Pred { field, op, value } => {
            if field == "__macro" {
                return match value.as_str() {
                    "mine" => current_user
                        .map(|u| fields.get("Author").map(|a| a == u).unwrap_or(false))
                        .unwrap_or(false),
                    _ => true, // "current" iteration etc: treated as pass-through in P4
                };
            }
            if field.starts_with("__") {
                // children/forks handled by callers via field presence; here compare parent fields
                let key = "Parent";
                return fields
                    .get(key)
                    .map(|v| v.eq_ignore_ascii_case(value))
                    .unwrap_or(false);
            }
            let haystack: Vec<String> = if field == "*" {
                fields.values().cloned().collect()
            } else {
                match fields.get(field).or_else(|| {
                    fields
                        .iter()
                        .find(|(k, _)| k.eq_ignore_ascii_case(field))
                        .map(|(_, v)| v)
                }) {
                    Some(v) => vec![v.clone()],
                    None => vec![String::new()],
                }
            };
            haystack.iter().any(|h| match op.as_str() {
                "is" => h.eq_ignore_ascii_case(value),
                "is not" => !h.eq_ignore_ascii_case(value),
                "contains" => h.to_ascii_lowercase().contains(&value.to_ascii_lowercase()),
                "before" => h.as_str() < value.as_str(),
                "after" => h.as_str() > value.as_str(),
                _ => false,
            })
        }
    }
}

pub fn query_matches(
    q: &Query,
    fields: &std::collections::HashMap<String, String>,
    current_user: Option<&str>,
) -> bool {
    match &q.expr {
        None => true,
        Some(e) => matches(e, fields, current_user),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn fields(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn observed_examples_parse_and_match() {
        let q = parse(r#""State" is "Open""#).unwrap();
        assert!(query_matches(&q, &fields(&[("State", "Open")]), None));
        assert!(!query_matches(&q, &fields(&[("State", "Closed")]), None));

        let q = parse(r##""Job" is "Release" and successful"##).unwrap();
        assert!(query_matches(
            &q,
            &fields(&[("Job", "Release"), ("Status", "successful build")]),
            None
        ));
        assert!(!query_matches(
            &q,
            &fields(&[("Job", "CI"), ("Status", "successful")]),
            None
        ));

        let q = parse(r##"children of "weld" order by "Last Activity Date" desc"##).unwrap();
        assert_eq!(q.order_by, Some(("Last Activity Date".into(), true)));
        assert!(query_matches(&q, &fields(&[("Parent", "weld")]), None));

        let q = parse(r##""Path" is "weld""##).unwrap();
        assert!(query_matches(&q, &fields(&[("Path", "weld")]), None));
    }

    #[test]
    fn operators_logic_and_errors() {
        let q = parse(r##""Title" contains "bug" and not "State" is "Closed""##).unwrap();
        assert!(query_matches(
            &q,
            &fields(&[("Title", "A Bug here"), ("State", "Open")]),
            None
        ));
        assert!(!query_matches(
            &q,
            &fields(&[("Title", "A Bug here"), ("State", "Closed")]),
            None
        ));

        let q =
            parse(r##"("State" is "Open" or "State" is "Committed") and "Labels" contains "bug""##)
                .unwrap();
        assert!(query_matches(
            &q,
            &fields(&[("State", "Committed"), ("Labels", "bug, ui")]),
            None
        ));

        let q = parse("mine").unwrap();
        assert!(query_matches(
            &q,
            &fields(&[("Author", "alice")]),
            Some("alice")
        ));
        assert!(!query_matches(
            &q,
            &fields(&[("Author", "bob")]),
            Some("alice")
        ));

        assert!(parse(r#""State" is"#).is_err());
        assert!(parse(r#""State" is "Open""#).is_ok());
        assert!(parse("\"unterminated").is_err());
        assert!(parse("").unwrap().expr.is_none());
    }
}
