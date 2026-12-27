#![forbid(unsafe_code)]
//! Instant Search Bar foundation: `SearchProvider` trait, fuzzy subsequence scorer,
//! ranked entry search, and safe inline arithmetic evaluator.

use velvet_core::models::{SearchCategory, SearchItem};

pub trait SearchProvider {
    fn id(&self) -> &str;
    fn search(&self, query: &str, limit: usize) -> Vec<SearchItem>;
}

/// Candidate item indexed by Start Menu / command providers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchEntry {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub category: SearchCategory,
}

/// Ranks `entries` against `query` using fuzzy scoring plus optional inline math evaluation.
pub fn rank_entries(query: &str, entries: &[SearchEntry], limit: usize) -> Vec<SearchItem> {
    let trimmed = query.trim();
    let mut results = Vec::new();

    if let Some(val) = eval_math(trimmed) {
        let formatted = if (val - val.round()).abs() < 1e-9 {
            format!("{}", val.round() as i64)
        } else {
            format!("{val:.4}")
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_string()
        };
        results.push(SearchItem {
            id: format!("calc:{formatted}"),
            title: format!("= {formatted}"),
            subtitle: format!("Calculator · {trimmed}"),
            category: SearchCategory::Calculator,
            score: 10_000,
        });
    }

    if trimmed.is_empty() {
        for entry in entries.iter().take(limit) {
            results.push(SearchItem {
                id: entry.id.clone(),
                title: entry.title.clone(),
                subtitle: entry.subtitle.clone(),
                category: entry.category,
                score: 1,
            });
        }
        results.truncate(limit);
        return results;
    }

    for entry in entries {
        if let Some(score) = fuzzy_score(trimmed, &entry.title) {
            results.push(SearchItem {
                id: entry.id.clone(),
                title: entry.title.clone(),
                subtitle: entry.subtitle.clone(),
                category: entry.category,
                score,
            });
        }
    }

    results.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.title.cmp(&b.title)));
    results.truncate(limit);
    results
}

/// Scores how well `query` matches `candidate` as a case-insensitive subsequence.
///
/// Higher is better; rewards exact prefix matches, word boundaries, and consecutive runs.
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<u32> {
    let q: Vec<char> = query.trim().chars().flat_map(char::to_lowercase).collect();
    if q.is_empty() {
        return None;
    }
    let c: Vec<char> = candidate.chars().flat_map(char::to_lowercase).collect();

    let mut qi = 0_usize;
    let mut score = 0_u32;
    let mut streak = 0_u32;

    for (ci, ch) in c.iter().enumerate() {
        if *ch == q[qi] {
            streak += 1;
            score += 10 + streak * 5;
            if ci == 0 {
                score += 20;
            } else if matches!(c[ci - 1], ' ' | '-' | '_' | '.' | '\\' | '/') {
                score += 12;
            }
            qi += 1;
            if qi == q.len() {
                let length_penalty = c.len().saturating_sub(q.len()).min(20) as u32;
                return Some(score.saturating_sub(length_penalty));
            }
        } else {
            streak = 0;
        }
    }
    None
}

/// Safe, recursion-bounded inline arithmetic evaluator (`+ - * / ( )`).
pub fn eval_math(expr: &str) -> Option<f64> {
    let trimmed = expr.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return None;
    }
    let tokens = tokenize(trimmed)?;
    if tokens.is_empty() {
        return None;
    }
    let mut parser = Parser { tokens, pos: 0 };
    let val = parser.parse_expr(0)?;
    (parser.pos == parser.tokens.len() && val.is_finite()).then_some(val)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Plus,
    Minus,
    Star,
    Slash,
    LParen,
    RParen,
}

fn tokenize(s: &str) -> Option<Vec<Tok>> {
    let mut out = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            ' ' | '\t' => i += 1,
            '+' => {
                out.push(Tok::Plus);
                i += 1;
            }
            '-' => {
                out.push(Tok::Minus);
                i += 1;
            }
            '*' => {
                out.push(Tok::Star);
                i += 1;
            }
            '/' => {
                out.push(Tok::Slash);
                i += 1;
            }
            '(' => {
                out.push(Tok::LParen);
                i += 1;
            }
            ')' => {
                out.push(Tok::RParen);
                i += 1;
            }
            ch if ch.is_ascii_digit() || ch == '.' => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    i += 1;
                }
                let slice: String = chars[start..i].iter().collect();
                let n = slice.parse::<f64>().ok()?;
                out.push(Tok::Num(n));
            }
            _ => return None,
        }
    }
    Some(out)
}

struct Parser {
    tokens: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<Tok> {
        self.tokens.get(self.pos).copied()
    }

    fn parse_expr(&mut self, depth: u8) -> Option<f64> {
        if depth > 16 {
            return None;
        }
        let mut left = self.parse_term(depth + 1)?;
        while let Some(op @ (Tok::Plus | Tok::Minus)) = self.peek() {
            self.pos += 1;
            let right = self.parse_term(depth + 1)?;
            left = match op {
                Tok::Plus => left + right,
                Tok::Minus => left - right,
                _ => return None,
            };
        }
        Some(left)
    }

    fn parse_term(&mut self, depth: u8) -> Option<f64> {
        if depth > 16 {
            return None;
        }
        let mut left = self.parse_factor(depth + 1)?;
        while let Some(op @ (Tok::Star | Tok::Slash)) = self.peek() {
            self.pos += 1;
            let right = self.parse_factor(depth + 1)?;
            left = match op {
                Tok::Star => left * right,
                Tok::Slash => {
                    if right == 0.0 {
                        return None;
                    }
                    left / right
                }
                _ => return None,
            };
        }
        Some(left)
    }

    fn parse_factor(&mut self, depth: u8) -> Option<f64> {
        if depth > 16 {
            return None;
        }
        match self.peek()? {
            Tok::Num(n) => {
                self.pos += 1;
                Some(n)
            }
            Tok::Minus => {
                self.pos += 1;
                Some(-self.parse_factor(depth + 1)?)
            }
            Tok::LParen => {
                self.pos += 1;
                let v = self.parse_expr(depth + 1)?;
                if self.peek() != Some(Tok::RParen) {
                    return None;
                }
                self.pos += 1;
                Some(v)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_ranks_prefix_above_scattered_match() {
        let prefix = fuzzy_score("tm", "Task Manager").unwrap();
        let exact = fuzzy_score("task", "Task Manager").unwrap();
        let scattered = fuzzy_score("task", "That Async Stack Kernel").unwrap();
        assert!(exact > scattered);
        assert!(prefix > 0);
        assert_eq!(fuzzy_score("zzz", "Task Manager"), None);
    }

    #[test]
    fn rank_entries_combines_math_and_fuzzy_apps() {
        let entries = vec![
            SearchEntry {
                id: "app:notepad".to_string(),
                title: "Notepad".to_string(),
                subtitle: "App".to_string(),
                category: SearchCategory::App,
            },
            SearchEntry {
                id: "app:taskmgr".to_string(),
                title: "Task Manager".to_string(),
                subtitle: "System".to_string(),
                category: SearchCategory::App,
            },
        ];
        let math_hits = rank_entries("12 * 5", &entries, 5);
        assert_eq!(math_hits[0].category, SearchCategory::Calculator);
        assert_eq!(math_hits[0].title, "= 60");

        let app_hits = rank_entries("note", &entries, 5);
        assert_eq!(app_hits[0].title, "Notepad");
    }

    #[test]
    fn safe_math_evaluator() {
        assert_eq!(eval_math("(2 + 3) * 4"), Some(20.0));
        assert_eq!(eval_math("10 / 4"), Some(2.5));
        assert_eq!(eval_math("10 / 0"), None);
        assert_eq!(eval_math("hello world"), None);
    }
}
