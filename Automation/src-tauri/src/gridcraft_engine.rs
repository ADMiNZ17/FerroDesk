//! FerroDesk GridCraft Calculation & Range Transformation Engine.
//!
//! Clean-room pure-Rust formula evaluator, dependency-aware recalculator,
//! relative-reference fill-down shifter, and range transformer modeled on the
//! open-source **GridCraft** architecture by ArtCraft (`storytold/gridcraft`,
//! dual-licensed MIT OR Apache-2.0):
//!   - Official App: https://getartcraft.com/apps/gridcraft
//!   - Documentation Wiki: https://craft.wiki/apps/gridcraft/overview/
//!
//! Runs natively in Rust over Tauri IPC with zero `wgpu`/DirectX WebView2
//! driver conflicts and 0% idle GPU usage.

use chrono::{Datelike, Local, Timelike};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use crate::xlsx_studio::{XlsxCellEdit, XlsxWorkbookData};

const MAX_EVAL_DEPTH: usize = 256;
const MAX_RANGE_CELLS: usize = 500_000;
const EPS: f64 = 1e-12;

/* ============================================================================
   Public DTOs & Attribution Metadata
   ============================================================================ */

#[derive(Serialize, Clone, Debug)]
pub struct GridCraftMeta {
    pub engine_name: &'static str,
    pub license: &'static str,
    pub app_url: &'static str,
    pub wiki_url: &'static str,
    pub repo_url: &'static str,
    pub supported_functions: Vec<&'static str>,
}

/// Complete sorted list of Excel-compatible worksheet functions supported by the engine.
pub fn supported_functions() -> Vec<&'static str> {
    vec![
        "ABS",
        "AND",
        "AVERAGE",
        "AVERAGEIF",
        "AVERAGEIFS",
        "CEILING",
        "CONCAT",
        "CONCATENATE",
        "COUNT",
        "COUNTA",
        "COUNTBLANK",
        "COUNTIF",
        "COUNTIFS",
        "DATE",
        "DAY",
        "EXACT",
        "FIND",
        "FLOOR",
        "HLOOKUP",
        "IF",
        "IFERROR",
        "IFNA",
        "IFS",
        "INDEX",
        "INT",
        "ISBLANK",
        "ISERROR",
        "ISNA",
        "ISNUMBER",
        "ISTEXT",
        "LEFT",
        "LEN",
        "LOWER",
        "MATCH",
        "MAX",
        "MID",
        "MIN",
        "MOD",
        "MONTH",
        "N",
        "NOT",
        "NOW",
        "OR",
        "POWER",
        "PROPER",
        "REPLACE",
        "REPT",
        "RIGHT",
        "ROUND",
        "ROUNDDOWN",
        "ROUNDUP",
        "SEARCH",
        "SQRT",
        "SUBSTITUTE",
        "SUM",
        "SUMIF",
        "SUMIFS",
        "SUMPRODUCT",
        "T",
        "TEXT",
        "TEXTJOIN",
        "TODAY",
        "TRIM",
        "UPPER",
        "VALUE",
        "VLOOKUP",
        "XLOOKUP",
        "XOR",
        "YEAR",
    ]
}

pub fn get_gridcraft_meta() -> GridCraftMeta {
    GridCraftMeta {
        engine_name: "GridCraft-Compatible Pure-Rust Engine (FerroDesk Integration)",
        license: "MIT OR Apache-2.0 (ArtCraft / storytold/gridcraft)",
        app_url: "https://getartcraft.com/apps/gridcraft",
        wiki_url: "https://craft.wiki/apps/gridcraft/overview/",
        repo_url: "https://github.com/storytold/gridcraft",
        supported_functions: supported_functions(),
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct EvaluatedWorkbookResult {
    /// Key: "{sheet_index}:{CELL_REF}" -> computed display string
    pub values: HashMap<String, String>,
    pub evaluated_formulas: usize,
    pub error_count: usize,
    /// Optional map of "{sheet_index}:{CELL_REF}" -> error code for failed formula cells.
    #[serde(default)]
    pub errors: HashMap<String, String>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct FillRangeRequest {
    pub sheet_index: usize,
    pub source_cell_ref: String,
    pub source_value: String,
    pub is_formula: bool,
    pub target_start_row: usize,
    pub target_end_row: usize,
    pub col: usize,
}

/* ============================================================================
   Cell Address Helpers
   ============================================================================ */

pub fn col_index_to_letters(mut col: usize) -> String {
    let mut s = String::new();
    while col > 0 {
        let rem = (col - 1) % 26;
        s.push((b'A' + rem as u8) as char);
        col = (col - 1) / 26;
    }
    s.chars().rev().collect()
}

fn col_letters_to_index(letters: &str) -> Option<usize> {
    if letters.is_empty() || letters.len() > 3 || !letters.bytes().all(|b| b.is_ascii_uppercase()) {
        return None;
    }
    let mut col = 0usize;
    for b in letters.bytes() {
        col = col * 26 + (b - b'A' + 1) as usize;
    }
    if col == 0 || col > 16_384 {
        return None;
    }
    Some(col)
}

pub fn parse_cell_coords(raw: &str) -> Option<(usize, usize)> {
    let s = raw.trim().replace('$', "").to_uppercase();
    let split = s.find(|c: char| c.is_ascii_digit())?;
    let letters = &s[..split];
    let digits = &s[split..];
    let col = col_letters_to_index(letters)?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let row = digits.parse::<usize>().ok()?;
    if row == 0 || row > 1_048_576 {
        return None;
    }
    Some((col, row))
}

fn shift_formula_row_refs(formula: &str, row_delta: isize) -> String {
    let chars: Vec<char> = formula.chars().collect();
    let mut out = String::with_capacity(formula.len() + 8);
    let mut i = 0usize;
    let mut in_single_quote = false;
    let mut in_double_quote = false;

    while i < chars.len() {
        let ch = chars[i];
        if ch == '\'' && !in_double_quote {
            in_single_quote = !in_single_quote;
            out.push(ch);
            i += 1;
            continue;
        }
        if ch == '"' && !in_single_quote {
            in_double_quote = !in_double_quote;
            out.push(ch);
            i += 1;
            continue;
        }
        if in_single_quote || in_double_quote {
            out.push(ch);
            i += 1;
            continue;
        }

        // Potential cell reference: [$]LETTERS[$]DIGITS
        if ch == '$' || ch.is_ascii_alphabetic() {
            let prev_is_ident =
                i > 0 && (chars[i - 1].is_ascii_alphanumeric() || chars[i - 1] == '_');
            if !prev_is_ident {
                let start = i;
                let mut col_abs = false;
                if chars[i] == '$' {
                    col_abs = true;
                    i += 1;
                }
                let col_start = i;
                while i < chars.len() && chars[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let col_len = i - col_start;
                let mut row_abs = false;
                if i < chars.len() && chars[i] == '$' {
                    row_abs = true;
                    i += 1;
                }
                let row_start = i;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                let row_len = i - row_start;
                let next_is_paren_or_bang = i < chars.len()
                    && (chars[i] == '(' || chars[i] == '!' || chars[i].is_ascii_alphabetic());

                if col_len > 0 && col_len <= 3 && row_len > 0 && !next_is_paren_or_bang {
                    let row_str: String = chars[row_start..i].iter().collect();
                    if let Ok(r) = row_str.parse::<isize>() {
                        if col_abs {
                            out.push('$');
                        }
                        for c in &chars[col_start..col_start + col_len] {
                            out.push(*c);
                        }
                        if row_abs {
                            out.push('$');
                            out.push_str(&row_str);
                        } else {
                            let new_r = (r + row_delta).max(1);
                            out.push_str(&new_r.to_string());
                        }
                        continue;
                    }
                }
                // Not a cell ref; emit verbatim
                for c in &chars[start..i] {
                    out.push(*c);
                }
                continue;
            }
        }

        out.push(ch);
        i += 1;
    }

    out
}

pub fn fill_down_edits(req: &FillRangeRequest) -> Vec<XlsxCellEdit> {
    let Some((_, src_row)) = parse_cell_coords(&req.source_cell_ref) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let start_r = req.target_start_row.min(req.target_end_row);
    let end_r = req.target_start_row.max(req.target_end_row);
    let col_letters = col_index_to_letters(req.col);

    for r in start_r..=end_r {
        if r == src_row {
            continue;
        }
        let delta = r as isize - src_row as isize;
        let next_val = if req.is_formula {
            let bare = req.source_value.trim_start_matches('=');
            shift_formula_row_refs(bare, delta)
        } else {
            req.source_value.clone()
        };
        out.push(XlsxCellEdit {
            sheet_name: None,
            sheet_index: Some(req.sheet_index),
            cell_ref: format!("{col_letters}{r}"),
            value: next_val.clone(),
            formula: if req.is_formula { Some(next_val) } else { None },
            is_formula: req.is_formula,
            ..Default::default()
        });
    }
    out
}

/* ============================================================================
   Excel Value & Matrix Model
   ============================================================================ */

#[derive(Clone, Debug, PartialEq)]
enum Val {
    Num(f64),
    Text(String),
    Bool(bool),
    Empty,
    Err(String),
}

#[derive(Clone, Debug)]
struct Matrix {
    rows: usize,
    cols: usize,
    /// Row-major values (`rows * cols`)
    data: Vec<Val>,
}

impl Matrix {
    fn scalar(v: Val) -> Self {
        Self {
            rows: 1,
            cols: 1,
            data: vec![v],
        }
    }

    fn get(&self, r: usize, c: usize) -> Option<&Val> {
        if r < self.rows && c < self.cols {
            self.data.get(r * self.cols + c)
        } else {
            None
        }
    }
}

impl Val {
    fn err(code: &str) -> Self {
        Val::Err(code.to_string())
    }

    fn is_err(&self) -> Option<&str> {
        if let Val::Err(e) = self {
            Some(e.as_str())
        } else {
            None
        }
    }

    /// Coerce value to `f64` for arithmetic operators and numeric function arguments.
    fn to_num_strict(&self) -> Result<f64, String> {
        match self {
            Val::Num(n) => {
                if n.is_finite() {
                    Ok(normalize_zero(*n))
                } else {
                    Err("#NUM!".to_string())
                }
            }
            Val::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
            Val::Empty => Ok(0.0),
            Val::Text(s) => parse_excel_number_text(s).ok_or_else(|| "#VALUE!".to_string()),
            Val::Err(e) => Err(e.clone()),
        }
    }

    /// Coerce value to `bool` for logical conditions (IF, IFS, NOT, etc.).
    fn to_bool_strict(&self) -> Result<bool, String> {
        match self {
            Val::Bool(b) => Ok(*b),
            Val::Num(n) => Ok(n.abs() > 0.0),
            Val::Empty => Ok(false),
            Val::Text(s) => {
                let t = s.trim();
                if t.eq_ignore_ascii_case("TRUE") {
                    Ok(true)
                } else if t.eq_ignore_ascii_case("FALSE") {
                    Ok(false)
                } else {
                    Err("#VALUE!".to_string())
                }
            }
            Val::Err(e) => Err(e.clone()),
        }
    }

    /// Convert to Excel formula-level text (used by `&`, `CONCAT`, `LEN`, `LEFT`, etc.).
    fn to_formula_text(&self) -> Result<String, String> {
        match self {
            Val::Num(n) => Ok(format_general_number(*n)),
            Val::Text(s) => Ok(s.clone()),
            Val::Bool(b) => Ok(if *b { "TRUE" } else { "FALSE" }.to_string()),
            Val::Empty => Ok(String::new()),
            Val::Err(e) => Err(e.clone()),
        }
    }

    /// Convert to display text for `EvaluatedWorkbookResult.values`.
    fn to_display_text(&self) -> String {
        match self {
            Val::Num(n) => format_display_number(*n),
            Val::Text(s) => s.clone(),
            Val::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
            Val::Empty => String::new(),
            Val::Err(e) => e.clone(),
        }
    }
}

fn normalize_zero(n: f64) -> f64 {
    if n == 0.0 {
        0.0
    } else {
        n
    }
}

/// General Excel number-to-string conversion (no forced trailing `.00`).
fn format_general_number(n: f64) -> String {
    if !n.is_finite() {
        return "#NUM!".to_string();
    }
    let n = normalize_zero(n);
    if (n - n.round()).abs() < 1e-11 && n.abs() < 1e15 {
        return format!("{}", n.round() as i64);
    }
    let s = format!("{n:.10}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if trimmed == "-0" || trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Display number formatter for `EvaluatedWorkbookResult.values`.
/// Integers render without decimals; 1-2 decimal place numbers render with `.2` (currency-friendly
/// and compatible with existing GridCraft display expectations); higher-precision decimals render
/// cleanly without trailing zeros.
fn format_display_number(n: f64) -> String {
    if !n.is_finite() {
        return "#NUM!".to_string();
    }
    let n = normalize_zero(n);
    if (n - n.round()).abs() < 1e-9 && n.abs() < 1e15 {
        return format!("{}", n.round() as i64);
    }
    if (n * 100.0 - (n * 100.0).round()).abs() < 1e-7 && n.abs() < 1e13 {
        return format!("{n:.2}");
    }
    format_general_number(n)
}

fn parse_excel_number_text(raw: &str) -> Option<f64> {
    let mut s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let mut is_percent = false;
    if let Some(stripped) = s.strip_suffix('%') {
        is_percent = true;
        s = stripped.trim();
    }
    // Strip optional leading currency symbol like "$" or "RM"
    let s = if let Some(rest) = s.strip_prefix("RM").or_else(|| s.strip_prefix("rm")) {
        rest.trim()
    } else if let Some(rest) = s.strip_prefix('$') {
        rest.trim()
    } else {
        s
    };
    if s.is_empty() {
        return None;
    }
    let clean = s.replace(',', "");
    if let Ok(n) = clean.parse::<f64>() {
        if n.is_finite() {
            return Some(normalize_zero(if is_percent { n / 100.0 } else { n }));
        }
    }
    None
}

fn is_known_error_literal(s: &str) -> Option<&'static str> {
    match s.trim().to_ascii_uppercase().as_str() {
        "#DIV/0!" => Some("#DIV/0!"),
        "#N/A" => Some("#N/A"),
        "#VALUE!" => Some("#VALUE!"),
        "#REF!" => Some("#REF!"),
        "#NAME?" => Some("#NAME?"),
        "#NUM!" => Some("#NUM!"),
        "#NULL!" => Some("#NULL!"),
        "#CYCLE!" => Some("#CYCLE!"),
        _ => None,
    }
}

fn parse_literal_val(raw: &str) -> Val {
    if raw.is_empty() {
        return Val::Empty;
    }
    let s = raw.trim();
    if s.is_empty() {
        return Val::Text(raw.to_string());
    }
    if let Some(err) = is_known_error_literal(s) {
        return Val::Err(err.to_string());
    }
    if s.eq_ignore_ascii_case("true") {
        return Val::Bool(true);
    }
    if s.eq_ignore_ascii_case("false") {
        return Val::Bool(false);
    }
    // Preserve leading '+' (e.g. "+60123456789") and leading-zero identifiers (e.g. "0123456789")
    if s.starts_with('+') {
        return Val::Text(raw.to_string());
    }
    let unsigned = s.strip_prefix('-').unwrap_or(s);
    if unsigned.len() > 1 && unsigned.starts_with('0') && !unsigned.starts_with("0.") {
        return Val::Text(raw.to_string());
    }
    let num_clean = s.replace(',', "");
    if let Ok(n) = num_clean.parse::<f64>() {
        if n.is_finite() {
            return Val::Num(normalize_zero(n));
        }
    }
    Val::Text(raw.to_string())
}

fn parse_typed_cell_val(value: &str, cell_type: &str) -> Val {
    match cell_type.to_ascii_lowercase().as_str() {
        "empty" => {
            if value.is_empty() {
                Val::Empty
            } else {
                parse_literal_val(value)
            }
        }
        "string" | "str" | "s" | "inlinestr" => Val::Text(value.to_string()),
        "boolean" | "b" => {
            let t = value.trim();
            Val::Bool(t.eq_ignore_ascii_case("true") || t == "1")
        }
        "error" | "e" => Val::Err(value.trim().to_ascii_uppercase()),
        "number" | "n" => {
            if value.trim().is_empty() {
                Val::Empty
            } else if let Ok(n) = value.trim().replace(',', "").parse::<f64>() {
                if n.is_finite() {
                    Val::Num(normalize_zero(n))
                } else {
                    Val::Err("#NUM!".to_string())
                }
            } else {
                parse_literal_val(value)
            }
        }
        _ => parse_literal_val(value),
    }
}

/* ============================================================================
   Excel Comparison Semantics (Case-Insensitive Text, Type-Aware, Blank Coercion)
   ============================================================================ */

fn approx_eq(a: f64, b: f64) -> bool {
    let scale = a.abs().max(b.abs()).max(1.0);
    (a - b).abs() <= EPS * scale
}

fn compare_nums(a: f64, b: f64) -> Ordering {
    if approx_eq(a, b) {
        Ordering::Equal
    } else if a < b {
        Ordering::Less
    } else {
        Ordering::Greater
    }
}

/// Excel comparison order: Number < Text < Bool; Empty coerces to the other operand's zero-value.
fn excel_compare(left: &Val, right: &Val) -> Result<Ordering, String> {
    if let Some(e) = left.is_err() {
        return Err(e.to_string());
    }
    if let Some(e) = right.is_err() {
        return Err(e.to_string());
    }
    match (left, right) {
        (Val::Empty, Val::Empty) => Ok(Ordering::Equal),
        (Val::Empty, Val::Num(b)) => Ok(compare_nums(0.0, *b)),
        (Val::Num(a), Val::Empty) => Ok(compare_nums(*a, 0.0)),
        (Val::Empty, Val::Text(b)) => Ok("".cmp(&b.to_lowercase())),
        (Val::Text(a), Val::Empty) => Ok(a.to_lowercase().as_str().cmp("")),
        (Val::Empty, Val::Bool(b)) => Ok(false.cmp(b)),
        (Val::Bool(a), Val::Empty) => Ok(a.cmp(&false)),
        (Val::Num(a), Val::Num(b)) => Ok(compare_nums(*a, *b)),
        (Val::Text(a), Val::Text(b)) => Ok(a.to_lowercase().cmp(&b.to_lowercase())),
        (Val::Bool(a), Val::Bool(b)) => Ok(a.cmp(b)),
        // Cross-type order in Excel: Num < Text < Bool
        (Val::Num(_), Val::Text(_) | Val::Bool(_)) => Ok(Ordering::Less),
        (Val::Text(_), Val::Num(_)) => Ok(Ordering::Greater),
        (Val::Text(_), Val::Bool(_)) => Ok(Ordering::Less),
        (Val::Bool(_), Val::Num(_) | Val::Text(_)) => Ok(Ordering::Greater),
        (Val::Err(e), _) | (_, Val::Err(e)) => Err(e.clone()),
    }
}

/* ============================================================================
   Excel 1900 Date Serial System (Pure Integer Calendar Math)
   ============================================================================ */

/// Howard Hinnant's `days_from_civil`: days since 1970-01-01.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = (y - era * 400) as u64; // [0, 399]
    let mp = if m > 2 { m as u64 - 3 } else { m as u64 + 9 }; // [0, 11]
    let doy = (153 * mp + 2) / 5 + d as u64 - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    era * 146097 + doe as i64 - 719468
}

/// Howard Hinnant's `civil_from_days`: `(year, month, day)` from days since 1970-01-01.
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = (z - era * 146097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m as u32, d as u32)
}

/// Convert civil `(year, month, day)` to Excel 1900 serial date (with 1900-02-29 bug preserved).
fn ymd_to_excel_serial(y: i32, m: u32, d: u32) -> i64 {
    let days = days_from_civil(y as i64, m, d);
    // 1900-03-01 is days_from_civil(1900, 3, 1) == -25508, which is Excel serial 61.
    if days >= -25508 {
        days + 25569
    } else {
        days + 25568
    }
}

/// Convert Excel 1900 serial day (integer part) to `(year, month, day)`.
fn excel_serial_to_ymd(serial: i64) -> Option<(i32, u32, u32)> {
    if serial < 0 || serial > 2_958_465 {
        return None;
    }
    if serial == 0 {
        return Some((1900, 1, 0));
    }
    if serial == 60 {
        return Some((1900, 2, 29));
    }
    if serial < 60 {
        Some(civil_from_days(serial - 25568))
    } else {
        Some(civil_from_days(serial - 25569))
    }
}

/// Day of week for Excel serial: 0 = Sunday, 1 = Monday, ..., 6 = Saturday.
fn excel_serial_weekday(serial: i64) -> usize {
    // 1900-01-01 (serial 1) was Monday (1); 1970-01-01 (serial 25569) was Thursday (4).
    // Note: (25569 + 6) % 7 = 4 (Thursday). For serial >= 61: (serial + 6) % 7.
    // For serial < 60: (serial) % 7 (serial 1 -> Monday = 1).
    if serial >= 60 {
        ((serial + 6).rem_euclid(7)) as usize
    } else {
        (serial.rem_euclid(7)) as usize
    }
}

fn parse_date_string_to_serial(s: &str) -> Option<f64> {
    let t = s.trim();
    // YYYY-MM-DD or YYYY/MM/DD
    for sep in ['-', '/'] {
        let parts: Vec<&str> = t.split(sep).collect();
        if parts.len() == 3 {
            if let (Ok(a), Ok(b), Ok(c)) = (
                parts[0].trim().parse::<i32>(),
                parts[1].trim().parse::<u32>(),
                parts[2].trim().parse::<u32>(),
            ) {
                if parts[0].trim().len() == 4 && (1..=12).contains(&b) && (1..=31).contains(&c) {
                    return Some(ymd_to_excel_serial(a, b, c) as f64);
                }
                // DD/MM/YYYY or DD-MM-YYYY
                if parts[2].trim().len() == 4 && (1..=12).contains(&b) && (1..=31).contains(&(a as u32))
                {
                    return Some(ymd_to_excel_serial(c as i32, b, a as u32) as f64);
                }
            }
        }
    }
    None
}

fn val_to_date_serial(v: &Val) -> Result<f64, String> {
    match v {
        Val::Num(n) => {
            if *n < 0.0 || !n.is_finite() {
                Err("#NUM!".to_string())
            } else {
                Ok(*n)
            }
        }
        Val::Empty => Ok(0.0),
        Val::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
        Val::Text(s) => {
            if let Some(serial) = parse_date_string_to_serial(s) {
                Ok(serial)
            } else if let Some(n) = parse_excel_number_text(s) {
                if n < 0.0 {
                    Err("#NUM!".to_string())
                } else {
                    Ok(n)
                }
            } else {
                Err("#VALUE!".to_string())
            }
        }
        Val::Err(e) => Err(e.clone()),
    }
}

/* ============================================================================
   Wildcard & Criteria Engine (*IF / *IFS / SEARCH / VLOOKUP / MATCH)
   ============================================================================ */

#[derive(Clone, Debug)]
enum WildToken {
    Star,
    Question,
    Lit(char),
}

fn compile_wildcard(pattern: &str) -> Vec<WildToken> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '~' if i + 1 < chars.len() => {
                out.push(WildToken::Lit(chars[i + 1]));
                i += 2;
            }
            '*' => {
                if !matches!(out.last(), Some(WildToken::Star)) {
                    out.push(WildToken::Star);
                }
                i += 1;
            }
            '?' => {
                out.push(WildToken::Question);
                i += 1;
            }
            c => {
                out.push(WildToken::Lit(c));
                i += 1;
            }
        }
    }
    out
}

fn has_wildcard(pattern: &str) -> bool {
    pattern.contains('*') || pattern.contains('?') || pattern.contains('~')
}

/// Case-insensitive full-string wildcard match using $O(P \times T)$ DP.
fn wildcard_match_full(pattern: &str, text: &str) -> bool {
    let pat = compile_wildcard(&pattern.to_lowercase());
    let txt: Vec<char> = text.to_lowercase().chars().collect();
    let n = txt.len();
    let mut prev = vec![false; n + 1];
    prev[0] = true;
    for tok in &pat {
        let mut curr = vec![false; n + 1];
        match tok {
            WildToken::Star => {
                let mut any = false;
                for j in 0..=n {
                    if prev[j] {
                        any = true;
                    }
                    curr[j] = any;
                }
            }
            WildToken::Question => {
                for j in 1..=n {
                    curr[j] = prev[j - 1];
                }
            }
            WildToken::Lit(c) => {
                for j in 1..=n {
                    curr[j] = prev[j - 1] && txt[j - 1] == *c;
                }
            }
        }
        prev = curr;
    }
    prev[n]
}

/// Case-insensitive substring wildcard search (for `SEARCH`). Returns 1-based char index.
fn wildcard_search(pattern: &str, text: &str, start_1based: usize) -> Option<usize> {
    let txt: Vec<char> = text.to_lowercase().chars().collect();
    if start_1based == 0 || start_1based > txt.len() + 1 {
        return None;
    }
    let start_idx = start_1based - 1;
    let pat = compile_wildcard(&pattern.to_lowercase());
    if pat.is_empty() {
        return Some(start_1based);
    }

    for pos in start_idx..=txt.len() {
        // Check if `pat` matches any prefix of `txt[pos..]`
        let sub = &txt[pos..];
        let m = sub.len();
        let mut prev = vec![false; m + 1];
        prev[0] = true;
        for tok in &pat {
            let mut curr = vec![false; m + 1];
            match tok {
                WildToken::Star => {
                    let mut any = false;
                    for j in 0..=m {
                        if prev[j] {
                            any = true;
                        }
                        curr[j] = any;
                    }
                }
                WildToken::Question => {
                    for j in 1..=m {
                        curr[j] = prev[j - 1];
                    }
                }
                WildToken::Lit(c) => {
                    for j in 1..=m {
                        curr[j] = prev[j - 1] && sub[j - 1] == *c;
                    }
                }
            }
            prev = curr;
        }
        if prev.iter().any(|&ok| ok) {
            return Some(pos + 1);
        }
    }
    None
}

fn matches_criteria(cell: &Val, criteria: &Val) -> bool {
    match criteria {
        Val::Err(ce) => matches!(cell, Val::Err(e) if e.eq_ignore_ascii_case(ce)),
        Val::Bool(cb) => matches!(cell, Val::Bool(b) if b == cb),
        Val::Empty => matches!(cell, Val::Empty) || matches!(cell, Val::Text(s) if s.is_empty()),
        Val::Num(cn) => match cell {
            Val::Num(n) => approx_eq(*n, *cn),
            Val::Text(s) => parse_excel_number_text(s).map_or(false, |n| approx_eq(n, *cn)),
            _ => false,
        },
        Val::Text(raw) => {
            let (op, rhs) = if let Some(r) = raw.strip_prefix("<>") {
                ("<>", r)
            } else if let Some(r) = raw.strip_prefix("<=") {
                ("<=", r)
            } else if let Some(r) = raw.strip_prefix(">=") {
                (">=", r)
            } else if let Some(r) = raw.strip_prefix('<') {
                ("<", r)
            } else if let Some(r) = raw.strip_prefix('>') {
                (">", r)
            } else if let Some(r) = raw.strip_prefix('=') {
                ("=", r)
            } else {
                ("", raw.as_str())
            };

            let is_blank_cell =
                matches!(cell, Val::Empty) || matches!(cell, Val::Text(s) if s.is_empty());

            match op {
                "<>" => {
                    if rhs.is_empty() {
                        return !is_blank_cell;
                    }
                    !matches_criteria(cell, &Val::Text(format!("={rhs}")))
                }
                "=" | "" => {
                    if rhs.is_empty() {
                        return is_blank_cell;
                    }
                    if has_wildcard(rhs) {
                        return match cell {
                            Val::Text(s) => wildcard_match_full(rhs, s),
                            _ => false,
                        };
                    }
                    if let Some(err) = is_known_error_literal(rhs) {
                        return matches!(cell, Val::Err(e) if e.eq_ignore_ascii_case(err));
                    }
                    if rhs.eq_ignore_ascii_case("true") {
                        return matches!(cell, Val::Bool(true))
                            || matches!(cell, Val::Text(s) if s.eq_ignore_ascii_case("true"));
                    }
                    if rhs.eq_ignore_ascii_case("false") {
                        return matches!(cell, Val::Bool(false))
                            || matches!(cell, Val::Text(s) if s.eq_ignore_ascii_case("false"));
                    }
                    if let Some(rn) = parse_excel_number_text(rhs) {
                        return match cell {
                            Val::Num(n) => approx_eq(*n, rn),
                            Val::Text(s) => {
                                s.eq_ignore_ascii_case(rhs)
                                    || parse_excel_number_text(s)
                                        .map_or(false, |n| approx_eq(n, rn))
                            }
                            _ => false,
                        };
                    }
                    match cell {
                        Val::Text(s) => s.eq_ignore_ascii_case(rhs),
                        _ => false,
                    }
                }
                "<" | "<=" | ">" | ">=" => {
                    if let Some(rn) = parse_excel_number_text(rhs) {
                        let Val::Num(n) = cell else {
                            return false;
                        };
                        let ord = compare_nums(*n, rn);
                        match op {
                            "<" => ord == Ordering::Less,
                            "<=" => ord != Ordering::Greater,
                            ">" => ord == Ordering::Greater,
                            ">=" => ord != Ordering::Less,
                            _ => false,
                        }
                    } else {
                        let Val::Text(s) = cell else {
                            return false;
                        };
                        let ord = s.to_lowercase().cmp(&rhs.to_lowercase());
                        match op {
                            "<" => ord == Ordering::Less,
                            "<=" => ord != Ordering::Greater,
                            ">" => ord == Ordering::Greater,
                            ">=" => ord != Ordering::Less,
                            _ => false,
                        }
                    }
                }
                _ => false,
            }
        }
    }
}

/* ============================================================================
   TEXT() Number & Date Formatting Engine
   ============================================================================ */

const MONTH_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const MONTH_FULL: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAY_SHORT: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const WEEKDAY_FULL: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

fn split_format_sections(fmt: &str) -> Vec<String> {
    let mut sections = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut escaped = false;
    for ch in fmt.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && !in_quotes {
            cur.push(ch);
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            cur.push(ch);
            continue;
        }
        if ch == ';' && !in_quotes {
            sections.push(cur);
            cur = String::new();
        } else {
            cur.push(ch);
        }
    }
    sections.push(cur);
    sections
}

fn format_looks_like_datetime(fmt: &str) -> bool {
    let mut in_quotes = false;
    let mut escaped = false;
    let mut has_date_token = false;
    let mut has_num_placeholder = false;
    for ch in fmt.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && !in_quotes {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            continue;
        }
        if in_quotes {
            continue;
        }
        match ch.to_ascii_lowercase() {
            'y' | 'd' | 'h' | 's' | 'm' => has_date_token = true,
            '0' | '#' => has_num_placeholder = true,
            _ => {}
        }
    }
    has_date_token && !has_num_placeholder
}

fn format_datetime_section(serial: f64, fmt: &str) -> Result<String, String> {
    if !serial.is_finite() || serial < 0.0 {
        return Err("#VALUE!".to_string());
    }
    let day_serial = serial.floor() as i64;
    let frac = serial - serial.floor();
    let total_secs = (frac * 86400.0).round() as u32;
    let (day_serial, total_secs) = if total_secs >= 86400 {
        (day_serial + 1, 0)
    } else {
        (day_serial, total_secs)
    };
    let Some((year, month, day)) = excel_serial_to_ymd(day_serial) else {
        return Err("#VALUE!".to_string());
    };
    let hour24 = total_secs / 3600;
    let minute = (total_secs % 3600) / 60;
    let second = total_secs % 60;
    let wd = excel_serial_weekday(day_serial);

    let lower_fmt = fmt.to_ascii_lowercase();
    let use_12h = lower_fmt.contains("am/pm") || lower_fmt.contains("a/p");
    let hour12 = match hour24 % 12 {
        0 => 12,
        h => h,
    };

    let chars: Vec<char> = fmt.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let mut prev_was_hour = false;

    while i < chars.len() {
        let ch = chars[i];
        if ch == '"' {
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                out.push(chars[i]);
                i += 1;
            }
            if i < chars.len() {
                i += 1;
            }
            continue;
        }
        if ch == '\\' && i + 1 < chars.len() {
            out.push(chars[i + 1]);
            i += 2;
            continue;
        }

        // Check AM/PM or A/P
        let rem: String = chars[i..].iter().collect();
        let rem_lower = rem.to_ascii_lowercase();
        if rem_lower.starts_with("am/pm") {
            out.push_str(if hour24 < 12 { "AM" } else { "PM" });
            i += 5;
            prev_was_hour = false;
            continue;
        }
        if rem_lower.starts_with("a/p") {
            out.push_str(if hour24 < 12 { "A" } else { "P" });
            i += 3;
            prev_was_hour = false;
            continue;
        }

        let lc = ch.to_ascii_lowercase();
        if matches!(lc, 'y' | 'm' | 'd' | 'h' | 's') {
            let start = i;
            while i < chars.len() && chars[i].to_ascii_lowercase() == lc {
                i += 1;
            }
            let count = i - start;
            match lc {
                'y' => {
                    if count <= 2 {
                        out.push_str(&format!("{:02}", year.rem_euclid(100)));
                    } else {
                        out.push_str(&format!("{:04}", year));
                    }
                    prev_was_hour = false;
                }
                'd' => {
                    match count {
                        1 => out.push_str(&format!("{day}")),
                        2 => out.push_str(&format!("{day:02}")),
                        3 => out.push_str(WEEKDAY_SHORT[wd]),
                        _ => out.push_str(WEEKDAY_FULL[wd]),
                    }
                    prev_was_hour = false;
                }
                'h' => {
                    let h = if use_12h { hour12 } else { hour24 };
                    if count == 1 {
                        out.push_str(&format!("{h}"));
                    } else {
                        out.push_str(&format!("{h:02}"));
                    }
                    prev_was_hour = true;
                }
                's' => {
                    if count == 1 {
                        out.push_str(&format!("{second}"));
                    } else {
                        out.push_str(&format!("{second:02}"));
                    }
                    prev_was_hour = false;
                }
                'm' => {
                    // Check if next alphabetic token is 's' (seconds)
                    let mut j = i;
                    while j < chars.len() && !chars[j].is_ascii_alphabetic() {
                        j += 1;
                    }
                    let next_is_sec =
                        j < chars.len() && chars[j].to_ascii_lowercase() == 's';
                    if prev_was_hour || next_is_sec {
                        if count == 1 {
                            out.push_str(&format!("{minute}"));
                        } else {
                            out.push_str(&format!("{minute:02}"));
                        }
                        prev_was_hour = false;
                    } else {
                        let m_idx = (month as usize).saturating_sub(1).min(11);
                        match count {
                            1 => out.push_str(&format!("{month}")),
                            2 => out.push_str(&format!("{month:02}")),
                            3 => out.push_str(MONTH_SHORT[m_idx]),
                            4 => out.push_str(MONTH_FULL[m_idx]),
                            _ => out.push_str(&MONTH_FULL[m_idx][..1]),
                        }
                    }
                }
                _ => {}
            }
            continue;
        }

        out.push(ch);
        i += 1;
    }

    Ok(out)
}

fn format_numeric_section(value: f64, section: &str, prepend_minus: bool) -> String {
    let chars: Vec<char> = section.chars().collect();
    // Locate first and last numeric core token (0, #, ?, .)
    let mut in_quotes = false;
    let mut escaped = false;
    let mut first_num: Option<usize> = None;
    let mut last_num: Option<usize> = None;
    let mut percent_count = 0usize;

    for (idx, &ch) in chars.iter().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && !in_quotes {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            continue;
        }
        if in_quotes {
            continue;
        }
        if ch == '%' {
            percent_count += 1;
        }
        if matches!(ch, '0' | '#' | '?' | '.') {
            if first_num.is_none() {
                first_num = Some(idx);
            }
            last_num = Some(idx);
        }
    }

    let unquote_lit = |slice: &[char]| -> String {
        let mut s = String::new();
        let mut iq = false;
        let mut esc = false;
        let mut k = 0;
        while k < slice.len() {
            let c = slice[k];
            if esc {
                s.push(c);
                esc = false;
                k += 1;
                continue;
            }
            if c == '\\' && !iq {
                esc = true;
                k += 1;
                continue;
            }
            if c == '"' {
                iq = !iq;
                k += 1;
                continue;
            }
            if c == '_' && !iq && k + 1 < slice.len() {
                // Skip spacer `_)` -> emit space
                s.push(' ');
                k += 2;
                continue;
            }
            if c == '*' && !iq && k + 1 < slice.len() {
                k += 2;
                continue;
            }
            s.push(c);
            k += 1;
        }
        s
    };

    let (Some(start), Some(end)) = (first_num, last_num) else {
        return unquote_lit(&chars);
    };

    let prefix = unquote_lit(&chars[..start]);
    // Count trailing commas right after `end` (each divides by 1000)
    let mut after_end = end + 1;
    let mut scale_commas = 0usize;
    while after_end < chars.len() && chars[after_end] == ',' {
        scale_commas += 1;
        after_end += 1;
    }
    let suffix = unquote_lit(&chars[after_end..]);
    let core: String = chars[start..=end].iter().collect();

    let mut scaled = value.abs();
    for _ in 0..percent_count {
        scaled *= 100.0;
    }
    for _ in 0..scale_commas {
        scaled /= 1000.0;
    }

    let (int_pat, dec_pat) = match core.split_once('.') {
        Some((ip, dp)) => (ip, dp),
        None => (core.as_str(), ""),
    };

    let use_grouping = int_pat.contains(',');
    let min_int_digits = int_pat.chars().filter(|&c| c == '0').count();
    let max_dec_digits = dec_pat
        .chars()
        .filter(|&c| matches!(c, '0' | '#' | '?'))
        .count();
    let min_dec_digits = dec_pat.chars().filter(|&c| c == '0').count();

    let factor = 10_f64.powi(max_dec_digits as i32);
    let rounded = (scaled * factor + 1e-11).round() / factor;

    let formatted = format!("{rounded:.prec$}", prec = max_dec_digits);
    let (mut int_str, dec_str_raw) = match formatted.split_once('.') {
        Some((i_s, d_s)) => (i_s.to_string(), d_s.to_string()),
        None => (formatted, String::new()),
    };

    if int_str == "0" && min_int_digits == 0 && !dec_pat.is_empty() {
        int_str.clear();
    } else {
        while int_str.len() < min_int_digits {
            int_str.insert(0, '0');
        }
    }

    if use_grouping && int_str.len() > 3 {
        let mut grouped = String::with_capacity(int_str.len() + int_str.len() / 3);
        let len = int_str.len();
        for (idx, ch) in int_str.chars().enumerate() {
            if idx > 0 && (len - idx) % 3 == 0 {
                grouped.push(',');
            }
            grouped.push(ch);
        }
        int_str = grouped;
    }

    let mut dec_str = dec_str_raw;
    while dec_str.len() > min_dec_digits && dec_str.ends_with('0') {
        dec_str.pop();
    }

    let mut out = String::new();
    if prepend_minus && value < 0.0 && rounded > 0.0 {
        out.push('-');
    }
    out.push_str(&prefix);
    out.push_str(&int_str);
    if !dec_str.is_empty() {
        out.push('.');
        out.push_str(&dec_str);
    }
    out.push_str(&suffix);
    out
}

fn eval_text_format(val: &Val, fmt: &str) -> Val {
    if let Some(e) = val.is_err() {
        return Val::Err(e.to_string());
    }
    if fmt.is_empty() {
        return Val::Text(String::new());
    }
    let sections = split_format_sections(fmt);
    if sections.is_empty() {
        return Val::Text(String::new());
    }

    // Handle pure text values
    if let Val::Text(s) = val {
        if let Some(n) = parse_excel_number_text(s) {
            return eval_text_format(&Val::Num(n), fmt);
        }
        if format_looks_like_datetime(&sections[0]) {
            if let Some(serial) = parse_date_string_to_serial(s) {
                return match format_datetime_section(serial, &sections[0]) {
                    Ok(res) => Val::Text(res),
                    Err(e) => Val::Err(e),
                };
            }
        }
        if sections.len() >= 4 {
            return Val::Text(sections[3].replace('@', s));
        }
        if sections[0].contains('@') {
            return Val::Text(sections[0].replace('@', s));
        }
        return Val::Text(s.clone());
    }

    if let Val::Bool(b) = val {
        return Val::Text(if *b { "TRUE" } else { "FALSE" }.to_string());
    }

    let num = match val {
        Val::Num(n) => *n,
        Val::Empty => 0.0,
        _ => 0.0,
    };

    if format_looks_like_datetime(&sections[0]) {
        return match format_datetime_section(num, &sections[0]) {
            Ok(res) => Val::Text(res),
            Err(e) => Val::Err(e),
        };
    }

    let (sec, prepend_minus) = if num > 0.0 {
        (sections[0].as_str(), false)
    } else if num < 0.0 {
        if sections.len() >= 2 && !sections[1].is_empty() {
            (sections[1].as_str(), false)
        } else {
            (sections[0].as_str(), true)
        }
    } else if sections.len() >= 3 && !sections[2].is_empty() {
        (sections[2].as_str(), false)
    } else {
        (sections[0].as_str(), false)
    };

    Val::Text(format_numeric_section(num, sec, prepend_minus))
}

/* ============================================================================
   Lexer & AST Parser
   ============================================================================ */

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Num(f64),
    Str(String),
    Bool(bool),
    Err(String),
    Ident(String),
    QuotedSheet(String),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Percent,
    Amp,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    LParen,
    RParen,
    Comma,
    Colon,
    Bang,
}

fn tokenize(expr: &str) -> Result<Vec<Token>, String> {
    let chars: Vec<char> = expr.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }

        // String literal with "" escape
        if ch == '"' {
            i += 1;
            let mut s = String::new();
            while i < chars.len() {
                if chars[i] == '"' {
                    if i + 1 < chars.len() && chars[i + 1] == '"' {
                        s.push('"');
                        i += 2;
                    } else {
                        i += 1;
                        break;
                    }
                } else {
                    s.push(chars[i]);
                    i += 1;
                }
            }
            tokens.push(Token::Str(s));
            continue;
        }

        // Quoted sheet name: 'Travel & Mileage'! with '' escape
        if ch == '\'' {
            i += 1;
            let mut s = String::new();
            while i < chars.len() {
                if chars[i] == '\'' {
                    if i + 1 < chars.len() && chars[i + 1] == '\'' {
                        s.push('\'');
                        i += 2;
                    } else {
                        i += 1;
                        break;
                    }
                } else {
                    s.push(chars[i]);
                    i += 1;
                }
            }
            tokens.push(Token::QuotedSheet(s));
            continue;
        }

        // Error literal: #DIV/0!, #N/A, #VALUE!, #REF!, #NAME?, #NUM!, #NULL!, #CYCLE!
        if ch == '#' {
            let start = i;
            i += 1;
            while i < chars.len()
                && (chars[i].is_ascii_alphanumeric() || matches!(chars[i], '/' | '_' | '!' | '?'))
            {
                let c = chars[i];
                i += 1;
                if c == '!' || c == '?' {
                    break;
                }
            }
            let raw: String = chars[start..i].iter().collect();
            let err_code = is_known_error_literal(&raw).unwrap_or("#NAME?");
            tokens.push(Token::Err(err_code.to_string()));
            continue;
        }

        // Number literal (integer, decimal, scientific notation)
        if ch.is_ascii_digit()
            || (ch == '.' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit())
        {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            if i < chars.len() && chars[i] == '.' {
                i += 1;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
            }
            // Optional scientific exponent: e.g. 1.5e-3, 1E+6
            if i < chars.len() && matches!(chars[i], 'e' | 'E') {
                let save = i;
                i += 1;
                if i < chars.len() && matches!(chars[i], '+' | '-') {
                    i += 1;
                }
                let exp_start = i;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                if i == exp_start {
                    // Not a valid exponent; backtrack
                    i = save;
                }
            }
            let num_s: String = chars[start..i].iter().collect();
            let n = num_s
                .parse::<f64>()
                .map_err(|_| "#VALUE!".to_string())?;
            tokens.push(Token::Num(n));
            continue;
        }

        // Two-character operators
        if i + 1 < chars.len() {
            match (ch, chars[i + 1]) {
                ('<', '=') => {
                    tokens.push(Token::Le);
                    i += 2;
                    continue;
                }
                ('>', '=') => {
                    tokens.push(Token::Ge);
                    i += 2;
                    continue;
                }
                ('<', '>') => {
                    tokens.push(Token::Ne);
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }

        // Single-character operators and punctuation
        match ch {
            '+' => {
                tokens.push(Token::Plus);
                i += 1;
                continue;
            }
            '-' => {
                tokens.push(Token::Minus);
                i += 1;
                continue;
            }
            '*' => {
                tokens.push(Token::Star);
                i += 1;
                continue;
            }
            '/' => {
                tokens.push(Token::Slash);
                i += 1;
                continue;
            }
            '^' => {
                tokens.push(Token::Caret);
                i += 1;
                continue;
            }
            '%' => {
                tokens.push(Token::Percent);
                i += 1;
                continue;
            }
            '&' => {
                tokens.push(Token::Amp);
                i += 1;
                continue;
            }
            '=' => {
                tokens.push(Token::Eq);
                i += 1;
                continue;
            }
            '<' => {
                tokens.push(Token::Lt);
                i += 1;
                continue;
            }
            '>' => {
                tokens.push(Token::Gt);
                i += 1;
                continue;
            }
            '(' => {
                tokens.push(Token::LParen);
                i += 1;
                continue;
            }
            ')' => {
                tokens.push(Token::RParen);
                i += 1;
                continue;
            }
            ',' => {
                tokens.push(Token::Comma);
                i += 1;
                continue;
            }
            ':' => {
                tokens.push(Token::Colon);
                i += 1;
                continue;
            }
            '!' => {
                tokens.push(Token::Bang);
                i += 1;
                continue;
            }
            _ => {}
        }

        // Identifier / cell ref / function name / unquoted sheet name
        if ch.is_ascii_alphabetic() || ch == '_' || ch == '$' {
            let start = i;
            i += 1;
            while i < chars.len()
                && (chars[i].is_ascii_alphanumeric() || matches!(chars[i], '_' | '$' | '.'))
            {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect();
            // Only treat as Bool literal when not immediately followed by '(' or '!'
            let next_non_ws = chars[i..].iter().find(|c| !c.is_whitespace()).copied();
            if !matches!(next_non_ws, Some('(') | Some('!')) {
                if ident.eq_ignore_ascii_case("TRUE") {
                    tokens.push(Token::Bool(true));
                    continue;
                }
                if ident.eq_ignore_ascii_case("FALSE") {
                    tokens.push(Token::Bool(false));
                    continue;
                }
            }
            tokens.push(Token::Ident(ident));
            continue;
        }

        return Err("#VALUE!".to_string());
    }

    Ok(tokens)
}

#[derive(Clone, Debug)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Concat,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Debug)]
enum RangeSpec {
    Cells {
        c1: usize,
        r1: usize,
        c2: usize,
        r2: usize,
    },
    Cols {
        c1: usize,
        c2: usize,
    },
    Rows {
        r1: usize,
        r2: usize,
    },
}

#[derive(Clone, Debug)]
enum Expr {
    Num(f64),
    Str(String),
    Bool(bool),
    Err(String),
    EmptyArg,
    CellRef {
        sheet: Option<String>,
        cell_ref: String,
    },
    Range {
        sheet: Option<String>,
        spec: RangeSpec,
    },
    UnaryNeg(Box<Expr>),
    UnaryPos(Box<Expr>),
    Percent(Box<Expr>),
    Binary {
        op: BinOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Call {
        name: String,
        args: Vec<Expr>,
    },
}

struct AstParser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> AstParser<'a> {
    fn new(tokens: &'a [Token]) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn peek_at(&self, offset: usize) -> Option<&Token> {
        self.tokens.get(self.pos + offset)
    }

    fn bump(&mut self) -> Option<Token> {
        let t = self.tokens.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_comparison()
    }

    fn parse_comparison(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_concat()?;
        loop {
            let op = match self.peek() {
                Some(Token::Eq) => BinOp::Eq,
                Some(Token::Ne) => BinOp::Ne,
                Some(Token::Lt) => BinOp::Lt,
                Some(Token::Le) => BinOp::Le,
                Some(Token::Gt) => BinOp::Gt,
                Some(Token::Ge) => BinOp::Ge,
                _ => break,
            };
            self.pos += 1;
            let right = self.parse_concat()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_concat(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_add_sub()?;
        while matches!(self.peek(), Some(Token::Amp)) {
            self.pos += 1;
            let right = self.parse_add_sub()?;
            left = Expr::Binary {
                op: BinOp::Concat,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_add_sub(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_mul_div()?;
        loop {
            let op = match self.peek() {
                Some(Token::Plus) => BinOp::Add,
                Some(Token::Minus) => BinOp::Sub,
                _ => break,
            };
            self.pos += 1;
            let right = self.parse_mul_div()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_mul_div(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_power()?;
        loop {
            let op = match self.peek() {
                Some(Token::Star) => BinOp::Mul,
                Some(Token::Slash) => BinOp::Div,
                _ => break,
            };
            self.pos += 1;
            let right = self.parse_power()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    /// Excel precedence: unary `-`/`+` and postfix `%` bind tighter than `^`, and `^` is left-associative.
    fn parse_power(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_unary()?;
        while matches!(self.peek(), Some(Token::Caret)) {
            self.pos += 1;
            let right = self.parse_unary()?;
            left = Expr::Binary {
                op: BinOp::Pow,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        match self.peek() {
            Some(Token::Minus) => {
                self.pos += 1;
                Ok(Expr::UnaryNeg(Box::new(self.parse_unary()?)))
            }
            Some(Token::Plus) => {
                self.pos += 1;
                Ok(Expr::UnaryPos(Box::new(self.parse_unary()?)))
            }
            _ => self.parse_postfix(),
        }
    }

    fn parse_postfix(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_primary()?;
        while matches!(self.peek(), Some(Token::Percent)) {
            self.pos += 1;
            expr = Expr::Percent(Box::new(expr));
        }
        Ok(expr)
    }

    fn parse_ref_endpoint(&mut self, sheet: Option<String>, first: Token) -> Result<Expr, String> {
        // Check for range ':'
        if matches!(self.peek(), Some(Token::Colon)) {
            self.pos += 1;
            // Optional repeated sheet prefix after ':' (e.g. 'Sheet1'!A1:'Sheet1'!B5)
            if matches!(self.peek(), Some(Token::QuotedSheet(_)) | Some(Token::Ident(_)))
                && matches!(self.peek_at(1), Some(Token::Bang))
            {
                self.pos += 2;
            }
            let second = self.bump().ok_or_else(|| "#REF!".to_string())?;
            match (first, second) {
                (Token::Ident(a), Token::Ident(b)) => {
                    if let (Some((c1, r1)), Some((c2, r2))) =
                        (parse_cell_coords(&a), parse_cell_coords(&b))
                    {
                        return Ok(Expr::Range {
                            sheet,
                            spec: RangeSpec::Cells {
                                c1: c1.min(c2),
                                r1: r1.min(r2),
                                c2: c1.max(c2),
                                r2: r1.max(r2),
                            },
                        });
                    }
                    // Whole-column range: A:C or $A:$C
                    let ca = col_letters_to_index(&a.replace('$', "").to_ascii_uppercase());
                    let cb = col_letters_to_index(&b.replace('$', "").to_ascii_uppercase());
                    if let (Some(c1), Some(c2)) = (ca, cb) {
                        return Ok(Expr::Range {
                            sheet,
                            spec: RangeSpec::Cols {
                                c1: c1.min(c2),
                                c2: c1.max(c2),
                            },
                        });
                    }
                    return Err("#REF!".to_string());
                }
                (Token::Num(a), Token::Num(b)) => {
                    let r1 = a as usize;
                    let r2 = b as usize;
                    if r1 > 0 && r2 > 0 {
                        return Ok(Expr::Range {
                            sheet,
                            spec: RangeSpec::Rows {
                                r1: r1.min(r2),
                                r2: r1.max(r2),
                            },
                        });
                    }
                    return Err("#REF!".to_string());
                }
                _ => return Err("#REF!".to_string()),
            }
        }

        // Single cell reference
        if let Token::Ident(ref a) = first {
            if parse_cell_coords(a).is_some() {
                return Ok(Expr::CellRef {
                    sheet,
                    cell_ref: a.replace('$', "").to_ascii_uppercase(),
                });
            }
            if sheet.is_some() {
                return Err("#REF!".to_string());
            }
            return Ok(Expr::Err("#NAME?".to_string()));
        }

        Err("#REF!".to_string())
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        let tok = self.bump().ok_or_else(|| "#VALUE!".to_string())?;
        match tok {
            Token::LParen => {
                let inner = self.parse_expr()?;
                if matches!(self.peek(), Some(Token::RParen)) {
                    self.pos += 1;
                }
                Ok(inner)
            }
            Token::Num(n) => {
                // Check for whole-row range like 1:5
                if matches!(self.peek(), Some(Token::Colon)) {
                    return self.parse_ref_endpoint(None, Token::Num(n));
                }
                Ok(Expr::Num(n))
            }
            Token::Str(s) => Ok(Expr::Str(s)),
            Token::Bool(b) => Ok(Expr::Bool(b)),
            Token::Err(e) => Ok(Expr::Err(e)),
            Token::QuotedSheet(sheet_name) => {
                if !matches!(self.peek(), Some(Token::Bang)) {
                    return Err("#REF!".to_string());
                }
                self.pos += 1;
                let first = self.bump().ok_or_else(|| "#REF!".to_string())?;
                self.parse_ref_endpoint(Some(sheet_name), first)
            }
            Token::Ident(ident) => {
                // Unquoted cross-sheet reference: Sheet1!A1 or Sheet1!A1:B5
                if matches!(self.peek(), Some(Token::Bang)) {
                    self.pos += 1;
                    let first = self.bump().ok_or_else(|| "#REF!".to_string())?;
                    return self.parse_ref_endpoint(Some(ident), first);
                }

                // Function call: NAME(arg1, arg2, ...)
                if matches!(self.peek(), Some(Token::LParen)) {
                    self.pos += 1;
                    let mut args = Vec::new();
                    if matches!(self.peek(), Some(Token::RParen)) {
                        self.pos += 1;
                    } else {
                        loop {
                            if matches!(self.peek(), Some(Token::Comma)) {
                                args.push(Expr::EmptyArg);
                                self.pos += 1;
                                if matches!(self.peek(), Some(Token::RParen)) {
                                    args.push(Expr::EmptyArg);
                                    self.pos += 1;
                                    break;
                                }
                                continue;
                            }
                            if matches!(self.peek(), Some(Token::RParen)) {
                                self.pos += 1;
                                break;
                            }
                            args.push(self.parse_expr()?);
                            match self.peek() {
                                Some(Token::Comma) => {
                                    self.pos += 1;
                                    if matches!(self.peek(), Some(Token::RParen)) {
                                        args.push(Expr::EmptyArg);
                                        self.pos += 1;
                                        break;
                                    }
                                }
                                Some(Token::RParen) => {
                                    self.pos += 1;
                                    break;
                                }
                                _ => break,
                            }
                        }
                    }
                    return Ok(Expr::Call {
                        name: ident.to_ascii_uppercase(),
                        args,
                    });
                }

                // Cell reference or range
                self.parse_ref_endpoint(None, Token::Ident(ident))
            }
            _ => Err("#VALUE!".to_string()),
        }
    }
}

fn parse_formula_ast(expr: &str) -> Result<Expr, String> {
    let tokens = tokenize(expr)?;
    if tokens.is_empty() {
        return Ok(Expr::EmptyArg);
    }
    let mut parser = AstParser::new(&tokens);
    let ast = parser.parse_expr()?;
    if parser.pos < tokens.len() {
        return Err("#VALUE!".to_string());
    }
    Ok(ast)
}

/* ============================================================================
   Calculation Context & AST Evaluator
   ============================================================================ */

#[derive(Clone, Debug)]
enum CellSource {
    Formula(String),
    Literal(Val),
}

struct CalcContext {
    sheet_name_to_idx: HashMap<String, usize>,
    sheet_dims: HashMap<usize, (usize, usize)>,
    cells: HashMap<(usize, String), CellSource>,
    cache: HashMap<(usize, String), Val>,
    visiting: HashSet<(usize, String)>,
    depth: usize,
}

fn resolve_sheet_name(map: &HashMap<String, usize>, raw: &str) -> Option<usize> {
    let trimmed = raw.trim();
    let stripped = if trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 2 {
        trimmed[1..trimmed.len() - 1].replace("''", "'")
    } else {
        trimmed.to_string()
    };
    let lower = stripped.to_lowercase();
    if let Some(&idx) = map.get(&lower) {
        return Some(idx);
    }
    // Fallback if caller supplied XML-escaped sheet name (e.g. "Travel &amp; Mileage")
    if lower.contains("&amp;") {
        let decoded = lower.replace("&amp;", "&");
        if let Some(&idx) = map.get(&decoded) {
            return Some(idx);
        }
    }
    None
}

impl CalcContext {
    fn from_workbook(wb: &XlsxWorkbookData, edits: &[XlsxCellEdit]) -> Self {
        let mut sheet_name_to_idx = HashMap::new();
        let mut sheet_dims: HashMap<usize, (usize, usize)> = HashMap::new();
        let mut cells = HashMap::new();

        for sheet in &wb.sheets {
            sheet_name_to_idx.insert(sheet.name.to_lowercase(), sheet.index);
            let mut max_r = (sheet.max_row as usize).max(1);
            let mut max_c = (sheet.max_col as usize).max(1);
            for cell in &sheet.cells {
                let norm_ref = cell.cell_ref.trim().replace('$', "").to_ascii_uppercase();
                if let Some((c, r)) = parse_cell_coords(&norm_ref) {
                    max_r = max_r.max(r);
                    max_c = max_c.max(c);
                }
                let key = (sheet.index, norm_ref);
                if let Some(ref f) = cell.formula {
                    let clean = f.trim().trim_start_matches('=').trim().to_string();
                    if !clean.is_empty() {
                        cells.insert(key, CellSource::Formula(clean));
                        continue;
                    }
                }
                let val = parse_typed_cell_val(&cell.value, &cell.cell_type);
                cells.insert(key, CellSource::Literal(val));
            }
            sheet_dims.insert(sheet.index, (max_r, max_c));
        }

        // Overlay unsaved UI edits
        for edit in edits {
            let s_idx = edit
                .sheet_index
                .or_else(|| {
                    edit.sheet_name
                        .as_ref()
                        .and_then(|n| resolve_sheet_name(&sheet_name_to_idx, n))
                })
                .unwrap_or(0);
            let norm_ref = edit.cell_ref.trim().replace('$', "").to_ascii_uppercase();
            if let Some((c, r)) = parse_cell_coords(&norm_ref) {
                let entry = sheet_dims.entry(s_idx).or_insert((1, 1));
                entry.0 = entry.0.max(r);
                entry.1 = entry.1.max(c);
            }
            let key = (s_idx, norm_ref);
            let explicit_formula = edit
                .formula
                .as_deref()
                .map(str::trim)
                .filter(|f| !f.is_empty());
            let raw_f = explicit_formula.or_else(|| {
                if edit.is_formula || edit.value.trim_start().starts_with('=') {
                    let v = edit.value.trim();
                    if v.is_empty() { None } else { Some(v) }
                } else {
                    None
                }
            });
            if let Some(f) = raw_f {
                let clean = f.trim_start_matches('=').trim().to_string();
                if clean.is_empty() {
                    cells.insert(key, CellSource::Literal(Val::Empty));
                } else {
                    cells.insert(key, CellSource::Formula(clean));
                }
            } else {
                cells.insert(key, CellSource::Literal(parse_literal_val(&edit.value)));
            }
        }

        Self {
            sheet_name_to_idx,
            sheet_dims,
            cells,
            cache: HashMap::new(),
            visiting: HashSet::new(),
            depth: 0,
        }
    }

    fn resolve_sheet(&self, name: &Option<String>, current_sheet: usize) -> Option<usize> {
        match name {
            None => Some(current_sheet),
            Some(s) if s.trim().is_empty() => Some(current_sheet),
            Some(s) => resolve_sheet_name(&self.sheet_name_to_idx, s),
        }
    }

    fn eval_cell(&mut self, sheet_idx: usize, cell_ref: &str) -> Val {
        let key = (sheet_idx, cell_ref.trim().replace('$', "").to_ascii_uppercase());
        if let Some(cached) = self.cache.get(&key) {
            return cached.clone();
        }
        if !self.visiting.insert(key.clone()) {
            return Val::err("#CYCLE!");
        }
        if self.depth >= MAX_EVAL_DEPTH {
            self.visiting.remove(&key);
            return Val::err("#CYCLE!");
        }
        self.depth += 1;
        let val = match self.cells.get(&key).cloned() {
            Some(CellSource::Formula(expr)) => self.eval_formula_str(sheet_idx, &expr),
            Some(CellSource::Literal(v)) => v,
            None => Val::Empty,
        };
        self.depth -= 1;
        self.visiting.remove(&key);
        self.cache.insert(key, val.clone());
        val
    }

    fn eval_formula_str(&mut self, sheet_idx: usize, expr: &str) -> Val {
        let ast = match parse_formula_ast(expr) {
            Ok(a) => a,
            Err(e) => return Val::Err(e),
        };
        self.eval_expr(sheet_idx, &ast)
    }

    fn eval_range_matrix(
        &mut self,
        sheet_idx: usize,
        sheet: &Option<String>,
        spec: &RangeSpec,
    ) -> Result<Matrix, String> {
        let target_sheet = self
            .resolve_sheet(sheet, sheet_idx)
            .ok_or_else(|| "#REF!".to_string())?;
        let &(max_r, max_c) = self.sheet_dims.get(&target_sheet).unwrap_or(&(1, 1));
        let (c1, r1, c2, r2) = match *spec {
            RangeSpec::Cells { c1, r1, c2, r2 } => (c1, r1, c2, r2),
            RangeSpec::Cols { c1, c2 } => (c1, 1, c2, max_r),
            RangeSpec::Rows { r1, r2 } => (1, r1, max_c, r2),
        };
        let rows = r2 - r1 + 1;
        let cols = c2 - c1 + 1;
        if rows.saturating_mul(cols) > MAX_RANGE_CELLS {
            return Err("#NUM!".to_string());
        }
        let mut data = Vec::with_capacity(rows * cols);
        for r in r1..=r2 {
            for c in c1..=c2 {
                let cref = format!("{}{}", col_index_to_letters(c), r);
                data.push(self.eval_cell(target_sheet, &cref));
            }
        }
        Ok(Matrix { rows, cols, data })
    }

    /// Evaluate an expression to a 2D matrix (preserving ranges, single cells, or INDEX slices).
    fn eval_to_matrix(&mut self, sheet_idx: usize, expr: &Expr) -> Result<Matrix, String> {
        match expr {
            Expr::Range { sheet, spec } => self.eval_range_matrix(sheet_idx, sheet, spec),
            Expr::Call { name, args } if name == "INDEX" => {
                self.eval_index_matrix(sheet_idx, args)
            }
            _ => Ok(Matrix::scalar(self.eval_expr(sheet_idx, expr))),
        }
    }

    fn eval_expr(&mut self, sheet_idx: usize, expr: &Expr) -> Val {
        if self.depth >= MAX_EVAL_DEPTH {
            return Val::err("#CYCLE!");
        }
        match expr {
            Expr::Num(n) => Val::Num(normalize_zero(*n)),
            Expr::Str(s) => Val::Text(s.clone()),
            Expr::Bool(b) => Val::Bool(*b),
            Expr::Err(e) => Val::Err(e.clone()),
            Expr::EmptyArg => Val::Empty,
            Expr::CellRef { sheet, cell_ref } => match self.resolve_sheet(sheet, sheet_idx) {
                Some(idx) => self.eval_cell(idx, cell_ref),
                None => Val::err("#REF!"),
            },
            Expr::Range { sheet, spec } => {
                // Scalar context for a range: evaluate top-left cell
                match self.eval_range_matrix(sheet_idx, sheet, spec) {
                    Ok(m) => m.data.into_iter().next().unwrap_or(Val::Empty),
                    Err(e) => Val::Err(e),
                }
            }
            Expr::UnaryNeg(inner) => {
                let v = self.eval_expr(sheet_idx, inner);
                match v.to_num_strict() {
                    Ok(n) => Val::Num(normalize_zero(-n)),
                    Err(e) => Val::Err(e),
                }
            }
            Expr::UnaryPos(inner) => {
                let v = self.eval_expr(sheet_idx, inner);
                // Unary + propagates errors and keeps value (or converts numeric text)
                if v.is_err().is_some() {
                    return v;
                }
                v
            }
            Expr::Percent(inner) => {
                let v = self.eval_expr(sheet_idx, inner);
                match v.to_num_strict() {
                    Ok(n) => Val::Num(normalize_zero(n / 100.0)),
                    Err(e) => Val::Err(e),
                }
            }
            Expr::Binary { op, left, right } => self.eval_binary(sheet_idx, op, left, right),
            Expr::Call { name, args } => self.eval_function(sheet_idx, name, args),
        }
    }

    fn eval_binary(&mut self, sheet_idx: usize, op: &BinOp, left: &Expr, right: &Expr) -> Val {
        let lv = self.eval_expr(sheet_idx, left);
        if let Some(e) = lv.is_err() {
            return Val::Err(e.to_string());
        }
        let rv = self.eval_expr(sheet_idx, right);
        if let Some(e) = rv.is_err() {
            return Val::Err(e.to_string());
        }

        match op {
            BinOp::Concat => match (lv.to_formula_text(), rv.to_formula_text()) {
                (Ok(ls), Ok(rs)) => Val::Text(format!("{ls}{rs}")),
                (Err(e), _) | (_, Err(e)) => Val::Err(e),
            },
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                match excel_compare(&lv, &rv) {
                    Ok(ord) => Val::Bool(match op {
                        BinOp::Eq => ord == Ordering::Equal,
                        BinOp::Ne => ord != Ordering::Equal,
                        BinOp::Lt => ord == Ordering::Less,
                        BinOp::Le => ord != Ordering::Greater,
                        BinOp::Gt => ord == Ordering::Greater,
                        BinOp::Ge => ord != Ordering::Less,
                        _ => false,
                    }),
                    Err(e) => Val::Err(e),
                }
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Pow => {
                let a = match lv.to_num_strict() {
                    Ok(n) => n,
                    Err(e) => return Val::Err(e),
                };
                let b = match rv.to_num_strict() {
                    Ok(n) => n,
                    Err(e) => return Val::Err(e),
                };
                let res = match op {
                    BinOp::Add => a + b,
                    BinOp::Sub => a - b,
                    BinOp::Mul => a * b,
                    BinOp::Div => {
                        if b == 0.0 {
                            return Val::err("#DIV/0!");
                        }
                        a / b
                    }
                    BinOp::Pow => {
                        if a == 0.0 && b < 0.0 {
                            return Val::err("#DIV/0!");
                        }
                        a.powf(b)
                    }
                    _ => unreachable!(),
                };
                if !res.is_finite() {
                    Val::err("#NUM!")
                } else {
                    Val::Num(normalize_zero(res))
                }
            }
        }
    }

    /// Collect numeric values across scalar & range arguments per Excel rules:
    /// - Ranges: include only `Val::Num`; propagate `Val::Err`; ignore `Text`, `Bool`, `Empty`.
    /// - Direct scalar args: coerce `Num`, `Bool`, `Empty`(0), numeric `Text`; error on non-numeric `Text` and `Err`.
    fn collect_nums(&mut self, sheet_idx: usize, args: &[Expr]) -> Result<Vec<f64>, String> {
        let mut nums = Vec::new();
        for arg in args {
            match arg {
                Expr::EmptyArg => nums.push(0.0),
                Expr::Range { sheet, spec } => {
                    let mat = self.eval_range_matrix(sheet_idx, sheet, spec)?;
                    for v in mat.data {
                        match v {
                            Val::Num(n) => nums.push(n),
                            Val::Err(e) => return Err(e),
                            Val::Text(_) | Val::Bool(_) | Val::Empty => {}
                        }
                    }
                }
                Expr::CellRef { .. } => {
                    let v = self.eval_expr(sheet_idx, arg);
                    match v {
                        Val::Num(n) => nums.push(n),
                        Val::Err(e) => return Err(e),
                        Val::Text(_) | Val::Bool(_) | Val::Empty => {}
                    }
                }
                Expr::Call { name, args: sub } if name == "INDEX" => {
                    let mat = self.eval_index_matrix(sheet_idx, sub)?;
                    for v in mat.data {
                        match v {
                            Val::Num(n) => nums.push(n),
                            Val::Err(e) => return Err(e),
                            Val::Text(_) | Val::Bool(_) | Val::Empty => {}
                        }
                    }
                }
                _ => {
                    let v = self.eval_expr(sheet_idx, arg);
                    nums.push(v.to_num_strict()?);
                }
            }
        }
        Ok(nums)
    }

    fn eval_index_matrix(&mut self, sheet_idx: usize, args: &[Expr]) -> Result<Matrix, String> {
        if args.len() < 2 || args.len() > 3 {
            return Err("#VALUE!".to_string());
        }
        let mat = self.eval_to_matrix(sheet_idx, &args[0])?;
        let row_num = if matches!(args[1], Expr::EmptyArg) {
            0isize
        } else {
            self.eval_expr(sheet_idx, &args[1]).to_num_strict()?.trunc() as isize
        };
        let col_num_opt = if args.len() == 3 {
            if matches!(args[2], Expr::EmptyArg) {
                Some(0isize)
            } else {
                Some(self.eval_expr(sheet_idx, &args[2]).to_num_strict()?.trunc() as isize)
            }
        } else {
            None
        };

        // 1D horizontal array with single index: INDEX(A1:E1, 3) -> row 1, col 3
        let (r_idx, c_idx) = if col_num_opt.is_none() && mat.rows == 1 && mat.cols > 1 {
            (1isize, row_num)
        } else if col_num_opt.is_none() && mat.cols == 1 {
            (row_num, 1isize)
        } else {
            (row_num, col_num_opt.unwrap_or(0))
        };

        if r_idx < 0 || c_idx < 0 {
            return Err("#VALUE!".to_string());
        }
        if r_idx as usize > mat.rows || c_idx as usize > mat.cols {
            return Err("#REF!".to_string());
        }

        match (r_idx as usize, c_idx as usize) {
            (0, 0) => Ok(mat),
            (0, c) => {
                let mut col_data = Vec::with_capacity(mat.rows);
                for r in 0..mat.rows {
                    col_data.push(mat.get(r, c - 1).cloned().unwrap_or(Val::Empty));
                }
                Ok(Matrix {
                    rows: mat.rows,
                    cols: 1,
                    data: col_data,
                })
            }
            (r, 0) => {
                let mut row_data = Vec::with_capacity(mat.cols);
                for c in 0..mat.cols {
                    row_data.push(mat.get(r - 1, c).cloned().unwrap_or(Val::Empty));
                }
                Ok(Matrix {
                    rows: 1,
                    cols: mat.cols,
                    data: row_data,
                })
            }
            (r, c) => Ok(Matrix::scalar(
                mat.get(r - 1, c - 1).cloned().unwrap_or(Val::Empty),
            )),
        }
    }

    fn eval_function(&mut self, sheet_idx: usize, name: &str, args: &[Expr]) -> Val {
        match name {
            /* -------------------- Logical (Lazy / Short-Circuit) -------------------- */
            "IF" => {
                if args.is_empty() || args.len() > 3 {
                    return Val::err("#VALUE!");
                }
                let cond_val = self.eval_expr(sheet_idx, &args[0]);
                let cond = match cond_val.to_bool_strict() {
                    Ok(b) => b,
                    Err(e) => return Val::Err(e),
                };
                if cond {
                    match args.get(1) {
                        None => Val::Bool(true),
                        Some(Expr::EmptyArg) => Val::Num(0.0),
                        Some(e) => self.eval_expr(sheet_idx, e),
                    }
                } else {
                    match args.get(2) {
                        None => Val::Bool(false),
                        Some(Expr::EmptyArg) => Val::Num(0.0),
                        Some(e) => self.eval_expr(sheet_idx, e),
                    }
                }
            }

            "IFS" => {
                if args.len() < 2 || args.len() % 2 != 0 {
                    return Val::err("#VALUE!");
                }
                for pair in args.chunks_exact(2) {
                    let cond_val = self.eval_expr(sheet_idx, &pair[0]);
                    match cond_val.to_bool_strict() {
                        Ok(true) => {
                            return if matches!(pair[1], Expr::EmptyArg) {
                                Val::Num(0.0)
                            } else {
                                self.eval_expr(sheet_idx, &pair[1])
                            };
                        }
                        Ok(false) => continue,
                        Err(e) => return Val::Err(e),
                    }
                }
                Val::err("#N/A")
            }

            "IFERROR" => {
                if args.len() != 2 {
                    return Val::err("#VALUE!");
                }
                let primary = self.eval_expr(sheet_idx, &args[0]);
                if primary.is_err().is_some() {
                    if matches!(args[1], Expr::EmptyArg) {
                        Val::Empty
                    } else {
                        self.eval_expr(sheet_idx, &args[1])
                    }
                } else {
                    primary
                }
            }

            "IFNA" => {
                if args.len() != 2 {
                    return Val::err("#VALUE!");
                }
                let primary = self.eval_expr(sheet_idx, &args[0]);
                if matches!(&primary, Val::Err(e) if e.eq_ignore_ascii_case("#N/A")) {
                    if matches!(args[1], Expr::EmptyArg) {
                        Val::Empty
                    } else {
                        self.eval_expr(sheet_idx, &args[1])
                    }
                } else {
                    primary
                }
            }

            "AND" => self.eval_logical_agg(sheet_idx, args, LogicalMode::And),
            "OR" => self.eval_logical_agg(sheet_idx, args, LogicalMode::Or),
            "XOR" => self.eval_logical_agg(sheet_idx, args, LogicalMode::Xor),

            "NOT" => {
                if args.len() != 1 {
                    return Val::err("#VALUE!");
                }
                let v = self.eval_expr(sheet_idx, &args[0]);
                match v.to_bool_strict() {
                    Ok(b) => Val::Bool(!b),
                    Err(e) => Val::Err(e),
                }
            }

            /* -------------------- Math & Aggregation -------------------- */
            "SUM" => match self.collect_nums(sheet_idx, args) {
                Ok(nums) => Val::Num(normalize_zero(nums.iter().sum())),
                Err(e) => Val::Err(e),
            },

            "AVERAGE" | "AVG" => match self.collect_nums(sheet_idx, args) {
                Ok(nums) => {
                    if nums.is_empty() {
                        Val::err("#DIV/0!")
                    } else {
                        Val::Num(normalize_zero(nums.iter().sum::<f64>() / nums.len() as f64))
                    }
                }
                Err(e) => Val::Err(e),
            },

            "MIN" => match self.collect_nums(sheet_idx, args) {
                Ok(nums) => Val::Num(
                    nums.into_iter()
                        .reduce(f64::min)
                        .map(normalize_zero)
                        .unwrap_or(0.0),
                ),
                Err(e) => Val::Err(e),
            },

            "MAX" => match self.collect_nums(sheet_idx, args) {
                Ok(nums) => Val::Num(
                    nums.into_iter()
                        .reduce(f64::max)
                        .map(normalize_zero)
                        .unwrap_or(0.0),
                ),
                Err(e) => Val::Err(e),
            },

            "COUNT" => {
                let mut count = 0usize;
                for arg in args {
                    match arg {
                        Expr::Range { sheet, spec } => {
                            if let Ok(mat) = self.eval_range_matrix(sheet_idx, sheet, spec) {
                                for v in mat.data {
                                    if matches!(v, Val::Num(_)) {
                                        count += 1;
                                    }
                                }
                            }
                        }
                        Expr::CellRef { .. } => {
                            if matches!(self.eval_expr(sheet_idx, arg), Val::Num(_)) {
                                count += 1;
                            }
                        }
                        Expr::EmptyArg => {}
                        _ => {
                            let v = self.eval_expr(sheet_idx, arg);
                            if matches!(v, Val::Num(_) | Val::Bool(_))
                                || matches!(&v, Val::Text(s) if parse_excel_number_text(s).is_some())
                            {
                                count += 1;
                            }
                        }
                    }
                }
                Val::Num(count as f64)
            }

            "COUNTA" => {
                let mut count = 0usize;
                for arg in args {
                    match arg {
                        Expr::Range { sheet, spec } => {
                            if let Ok(mat) = self.eval_range_matrix(sheet_idx, sheet, spec) {
                                for v in mat.data {
                                    if !matches!(v, Val::Empty) {
                                        count += 1;
                                    }
                                }
                            }
                        }
                        Expr::EmptyArg => {}
                        _ => {
                            if !matches!(self.eval_expr(sheet_idx, arg), Val::Empty) {
                                count += 1;
                            }
                        }
                    }
                }
                Val::Num(count as f64)
            }

            "COUNTBLANK" => {
                if args.len() != 1 {
                    return Val::err("#VALUE!");
                }
                let mat = match self.eval_to_matrix(sheet_idx, &args[0]) {
                    Ok(m) => m,
                    Err(e) => return Val::Err(e),
                };
                let count = mat
                    .data
                    .iter()
                    .filter(|v| matches!(v, Val::Empty) || matches!(v, Val::Text(s) if s.is_empty()))
                    .count();
                Val::Num(count as f64)
            }

            "SUMIF" => self.eval_sum_or_avg_if(sheet_idx, args, false),
            "AVERAGEIF" => self.eval_sum_or_avg_if(sheet_idx, args, true),
            "SUMIFS" => self.eval_sum_or_avg_ifs(sheet_idx, args, false),
            "AVERAGEIFS" => self.eval_sum_or_avg_ifs(sheet_idx, args, true),
            "COUNTIF" => self.eval_countif(sheet_idx, args),
            "COUNTIFS" => self.eval_countifs(sheet_idx, args),
            "SUMPRODUCT" => self.eval_sumproduct(sheet_idx, args),

            "ROUND" => self.eval_round(sheet_idx, args, RoundMode::Nearest),
            "ROUNDUP" => self.eval_round(sheet_idx, args, RoundMode::AwayFromZero),
            "ROUNDDOWN" => self.eval_round(sheet_idx, args, RoundMode::TowardZero),

            "INT" => {
                if args.len() != 1 {
                    return Val::err("#VALUE!");
                }
                match self.eval_expr(sheet_idx, &args[0]).to_num_strict() {
                    Ok(n) => Val::Num(normalize_zero(n.floor())),
                    Err(e) => Val::Err(e),
                }
            }

            "ABS" => {
                if args.len() != 1 {
                    return Val::err("#VALUE!");
                }
                match self.eval_expr(sheet_idx, &args[0]).to_num_strict() {
                    Ok(n) => Val::Num(normalize_zero(n.abs())),
                    Err(e) => Val::Err(e),
                }
            }

            "MOD" => {
                if args.len() != 2 {
                    return Val::err("#VALUE!");
                }
                let n = match self.eval_expr(sheet_idx, &args[0]).to_num_strict() {
                    Ok(v) => v,
                    Err(e) => return Val::Err(e),
                };
                let d = match self.eval_expr(sheet_idx, &args[1]).to_num_strict() {
                    Ok(v) => v,
                    Err(e) => return Val::Err(e),
                };
                if d == 0.0 {
                    return Val::err("#DIV/0!");
                }
                let res = n - d * (n / d).floor();
                Val::Num(normalize_zero(if approx_eq(res, d) { 0.0 } else { res }))
            }

            "POWER" => {
                if args.len() != 2 {
                    return Val::err("#VALUE!");
                }
                let base = match self.eval_expr(sheet_idx, &args[0]).to_num_strict() {
                    Ok(v) => v,
                    Err(e) => return Val::Err(e),
                };
                let exp = match self.eval_expr(sheet_idx, &args[1]).to_num_strict() {
                    Ok(v) => v,
                    Err(e) => return Val::Err(e),
                };
                if base == 0.0 && exp < 0.0 {
                    return Val::err("#DIV/0!");
                }
                let res = base.powf(exp);
                if !res.is_finite() {
                    Val::err("#NUM!")
                } else {
                    Val::Num(normalize_zero(res))
                }
            }

            "SQRT" => {
                if args.len() != 1 {
                    return Val::err("#VALUE!");
                }
                let n = match self.eval_expr(sheet_idx, &args[0]).to_num_strict() {
                    Ok(v) => v,
                    Err(e) => return Val::Err(e),
                };
                if n < 0.0 {
                    Val::err("#NUM!")
                } else {
                    Val::Num(normalize_zero(n.sqrt()))
                }
            }

            "CEILING" => self.eval_ceiling_floor(sheet_idx, args, true),
            "FLOOR" => self.eval_ceiling_floor(sheet_idx, args, false),

            /* -------------------- Text Functions -------------------- */
            "CONCAT" | "CONCATENATE" => {
                let mut out = String::new();
                for arg in args {
                    match arg {
                        Expr::Range { sheet, spec } => {
                            let mat = match self.eval_range_matrix(sheet_idx, sheet, spec) {
                                Ok(m) => m,
                                Err(e) => return Val::Err(e),
                            };
                            for v in mat.data {
                                match v.to_formula_text() {
                                    Ok(s) => out.push_str(&s),
                                    Err(e) => return Val::Err(e),
                                }
                            }
                        }
                        Expr::EmptyArg => {}
                        _ => match self.eval_expr(sheet_idx, arg).to_formula_text() {
                            Ok(s) => out.push_str(&s),
                            Err(e) => return Val::Err(e),
                        },
                    }
                }
                Val::Text(out)
            }

            "TEXTJOIN" => {
                if args.len() < 3 {
                    return Val::err("#VALUE!");
                }
                let delim = match self.eval_expr(sheet_idx, &args[0]).to_formula_text() {
                    Ok(s) => s,
                    Err(e) => return Val::Err(e),
                };
                let ignore_empty = match self.eval_expr(sheet_idx, &args[1]).to_bool_strict() {
                    Ok(b) => b,
                    Err(e) => return Val::Err(e),
                };
                let mut parts = Vec::new();
                for arg in &args[2..] {
                    match arg {
                        Expr::Range { sheet, spec } => {
                            let mat = match self.eval_range_matrix(sheet_idx, sheet, spec) {
                                Ok(m) => m,
                                Err(e) => return Val::Err(e),
                            };
                            for v in mat.data {
                                match v.to_formula_text() {
                                    Ok(s) => {
                                        if !ignore_empty || !s.is_empty() {
                                            parts.push(s);
                                        }
                                    }
                                    Err(e) => return Val::Err(e),
                                }
                            }
                        }
                        Expr::EmptyArg => {
                            if !ignore_empty {
                                parts.push(String::new());
                            }
                        }
                        _ => match self.eval_expr(sheet_idx, arg).to_formula_text() {
                            Ok(s) => {
                                if !ignore_empty || !s.is_empty() {
                                    parts.push(s);
                                }
                            }
                            Err(e) => return Val::Err(e),
                        },
                    }
                }
                Val::Text(parts.join(&delim))
            }

            "LEFT" => {
                if args.is_empty() || args.len() > 2 {
                    return Val::err("#VALUE!");
                }
                let s = match self.eval_expr(sheet_idx, &args[0]).to_formula_text() {
                    Ok(v) => v,
                    Err(e) => return Val::Err(e),
                };
                let n = if args.len() == 2 && !matches!(args[1], Expr::EmptyArg) {
                    match self.eval_expr(sheet_idx, &args[1]).to_num_strict() {
                        Ok(v) if v >= 0.0 => v.trunc() as usize,
                        Ok(_) => return Val::err("#VALUE!"),
                        Err(e) => return Val::Err(e),
                    }
                } else {
                    1
                };
                Val::Text(s.chars().take(n).collect())
            }

            "RIGHT" => {
                if args.is_empty() || args.len() > 2 {
                    return Val::err("#VALUE!");
                }
                let s = match self.eval_expr(sheet_idx, &args[0]).to_formula_text() {
                    Ok(v) => v,
                    Err(e) => return Val::Err(e),
                };
                let n = if args.len() == 2 && !matches!(args[1], Expr::EmptyArg) {
                    match self.eval_expr(sheet_idx, &args[1]).to_num_strict() {
                        Ok(v) if v >= 0.0 => v.trunc() as usize,
                        Ok(_) => return Val::err("#VALUE!"),
                        Err(e) => return Val::Err(e),
                    }
                } else {
                    1
                };
                let chars: Vec<char> = s.chars().collect();
                let start = chars.len().saturating_sub(n);
                Val::Text(chars[start..].iter().collect())
            }

            "MID" => {
                if args.len() != 3 {
                    return Val::err("#VALUE!");
                }
                let s = match self.eval_expr(sheet_idx, &args[0]).to_formula_text() {
                    Ok(v) => v,
                    Err(e) => return Val::Err(e),
                };
                let start_num = match self.eval_expr(sheet_idx, &args[1]).to_num_strict() {
                    Ok(v) if v >= 1.0 => v.trunc() as usize,
                    Ok(_) => return Val::err("#VALUE!"),
                    Err(e) => return Val::Err(e),
                };
                let num_chars = match self.eval_expr(sheet_idx, &args[2]).to_num_strict() {
                    Ok(v) if v >= 0.0 => v.trunc() as usize,
                    Ok(_) => return Val::err("#VALUE!"),
                    Err(e) => return Val::Err(e),
                };
                Val::Text(s.chars().skip(start_num - 1).take(num_chars).collect())
            }

            "LEN" => {
                if args.len() != 1 {
                    return Val::err("#VALUE!");
                }
                match self.eval_expr(sheet_idx, &args[0]).to_formula_text() {
                    Ok(s) => Val::Num(s.chars().count() as f64),
                    Err(e) => Val::Err(e),
                }
            }

            "TRIM" => {
                if args.len() != 1 {
                    return Val::err("#VALUE!");
                }
                match self.eval_expr(sheet_idx, &args[0]).to_formula_text() {
                    Ok(s) => {
                        // Excel TRIM removes leading/trailing spaces and collapses internal runs of ASCII spaces to one.
                        let collapsed: Vec<&str> =
                            s.split(' ').filter(|part| !part.is_empty()).collect();
                        Val::Text(collapsed.join(" "))
                    }
                    Err(e) => Val::Err(e),
                }
            }

            "UPPER" => {
                if args.len() != 1 {
                    return Val::err("#VALUE!");
                }
                match self.eval_expr(sheet_idx, &args[0]).to_formula_text() {
                    Ok(s) => Val::Text(s.to_uppercase()),
                    Err(e) => Val::Err(e),
                }
            }

            "LOWER" => {
                if args.len() != 1 {
                    return Val::err("#VALUE!");
                }
                match self.eval_expr(sheet_idx, &args[0]).to_formula_text() {
                    Ok(s) => Val::Text(s.to_lowercase()),
                    Err(e) => Val::Err(e),
                }
            }

            "PROPER" => {
                if args.len() != 1 {
                    return Val::err("#VALUE!");
                }
                match self.eval_expr(sheet_idx, &args[0]).to_formula_text() {
                    Ok(s) => {
                        let mut out = String::with_capacity(s.len());
                        let mut cap_next = true;
                        for ch in s.chars() {
                            if ch.is_alphabetic() {
                                if cap_next {
                                    for uc in ch.to_uppercase() {
                                        out.push(uc);
                                    }
                                    cap_next = false;
                                } else {
                                    for lc in ch.to_lowercase() {
                                        out.push(lc);
                                    }
                                }
                            } else {
                                out.push(ch);
                                cap_next = true;
                            }
                        }
                        Val::Text(out)
                    }
                    Err(e) => Val::Err(e),
                }
            }

            "EXACT" => {
                if args.len() != 2 {
                    return Val::err("#VALUE!");
                }
                let a = match self.eval_expr(sheet_idx, &args[0]).to_formula_text() {
                    Ok(s) => s,
                    Err(e) => return Val::Err(e),
                };
                let b = match self.eval_expr(sheet_idx, &args[1]).to_formula_text() {
                    Ok(s) => s,
                    Err(e) => return Val::Err(e),
                };
                Val::Bool(a == b)
            }

            "SUBSTITUTE" => {
                if args.len() < 3 || args.len() > 4 {
                    return Val::err("#VALUE!");
                }
                let text = match self.eval_expr(sheet_idx, &args[0]).to_formula_text() {
                    Ok(s) => s,
                    Err(e) => return Val::Err(e),
                };
                let old_text = match self.eval_expr(sheet_idx, &args[1]).to_formula_text() {
                    Ok(s) => s,
                    Err(e) => return Val::Err(e),
                };
                let new_text = match self.eval_expr(sheet_idx, &args[2]).to_formula_text() {
                    Ok(s) => s,
                    Err(e) => return Val::Err(e),
                };
                if old_text.is_empty() {
                    return Val::Text(text);
                }
                if args.len() == 4 && !matches!(args[3], Expr::EmptyArg) {
                    let instance = match self.eval_expr(sheet_idx, &args[3]).to_num_strict() {
                        Ok(v) if v >= 1.0 => v.trunc() as usize,
                        Ok(_) => return Val::err("#VALUE!"),
                        Err(e) => return Val::Err(e),
                    };
                    let mut count = 0usize;
                    let mut out = String::with_capacity(text.len());
                    let mut rest = text.as_str();
                    while let Some(idx) = rest.find(&old_text) {
                        count += 1;
                        out.push_str(&rest[..idx]);
                        if count == instance {
                            out.push_str(&new_text);
                            out.push_str(&rest[idx + old_text.len()..]);
                            return Val::Text(out);
                        }
                        out.push_str(&old_text);
                        rest = &rest[idx + old_text.len()..];
                    }
                    out.push_str(rest);
                    Val::Text(out)
                } else {
                    Val::Text(text.replace(&old_text, &new_text))
                }
            }

            "REPLACE" => {
                if args.len() != 4 {
                    return Val::err("#VALUE!");
                }
                let old_text = match self.eval_expr(sheet_idx, &args[0]).to_formula_text() {
                    Ok(s) => s,
                    Err(e) => return Val::Err(e),
                };
                let start_num = match self.eval_expr(sheet_idx, &args[1]).to_num_strict() {
                    Ok(v) if v >= 1.0 => v.trunc() as usize,
                    Ok(_) => return Val::err("#VALUE!"),
                    Err(e) => return Val::Err(e),
                };
                let num_chars = match self.eval_expr(sheet_idx, &args[2]).to_num_strict() {
                    Ok(v) if v >= 0.0 => v.trunc() as usize,
                    Ok(_) => return Val::err("#VALUE!"),
                    Err(e) => return Val::Err(e),
                };
                let new_text = match self.eval_expr(sheet_idx, &args[3]).to_formula_text() {
                    Ok(s) => s,
                    Err(e) => return Val::Err(e),
                };
                let chars: Vec<char> = old_text.chars().collect();
                let start_idx = (start_num - 1).min(chars.len());
                let end_idx = (start_idx + num_chars).min(chars.len());
                let mut out: String = chars[..start_idx].iter().collect();
                out.push_str(&new_text);
                out.extend(&chars[end_idx..]);
                Val::Text(out)
            }

            "REPT" => {
                if args.len() != 2 {
                    return Val::err("#VALUE!");
                }
                let text = match self.eval_expr(sheet_idx, &args[0]).to_formula_text() {
                    Ok(s) => s,
                    Err(e) => return Val::Err(e),
                };
                let times = match self.eval_expr(sheet_idx, &args[1]).to_num_strict() {
                    Ok(v) if v >= 0.0 => v.trunc() as usize,
                    Ok(_) => return Val::err("#VALUE!"),
                    Err(e) => return Val::Err(e),
                };
                if text.chars().count().saturating_mul(times) > 32_767 {
                    return Val::err("#VALUE!");
                }
                Val::Text(text.repeat(times))
            }

            "FIND" => {
                if args.len() < 2 || args.len() > 3 {
                    return Val::err("#VALUE!");
                }
                let find_text = match self.eval_expr(sheet_idx, &args[0]).to_formula_text() {
                    Ok(s) => s,
                    Err(e) => return Val::Err(e),
                };
                let within_text = match self.eval_expr(sheet_idx, &args[1]).to_formula_text() {
                    Ok(s) => s,
                    Err(e) => return Val::Err(e),
                };
                let start_num = if args.len() == 3 && !matches!(args[2], Expr::EmptyArg) {
                    match self.eval_expr(sheet_idx, &args[2]).to_num_strict() {
                        Ok(v) if v >= 1.0 => v.trunc() as usize,
                        Ok(_) => return Val::err("#VALUE!"),
                        Err(e) => return Val::Err(e),
                    }
                } else {
                    1
                };
                let chars: Vec<char> = within_text.chars().collect();
                if start_num > chars.len() + 1 {
                    return Val::err("#VALUE!");
                }
                if find_text.is_empty() {
                    return Val::Num(start_num as f64);
                }
                let needle: Vec<char> = find_text.chars().collect();
                if needle.len() > chars.len() {
                    return Val::err("#VALUE!");
                }
                for i in (start_num - 1)..=(chars.len() - needle.len()) {
                    if chars[i..i + needle.len()] == needle[..] {
                        return Val::Num((i + 1) as f64);
                    }
                }
                Val::err("#VALUE!")
            }

            "SEARCH" => {
                if args.len() < 2 || args.len() > 3 {
                    return Val::err("#VALUE!");
                }
                let find_text = match self.eval_expr(sheet_idx, &args[0]).to_formula_text() {
                    Ok(s) => s,
                    Err(e) => return Val::Err(e),
                };
                let within_text = match self.eval_expr(sheet_idx, &args[1]).to_formula_text() {
                    Ok(s) => s,
                    Err(e) => return Val::Err(e),
                };
                let start_num = if args.len() == 3 && !matches!(args[2], Expr::EmptyArg) {
                    match self.eval_expr(sheet_idx, &args[2]).to_num_strict() {
                        Ok(v) if v >= 1.0 => v.trunc() as usize,
                        Ok(_) => return Val::err("#VALUE!"),
                        Err(e) => return Val::Err(e),
                    }
                } else {
                    1
                };
                match wildcard_search(&find_text, &within_text, start_num) {
                    Some(pos) => Val::Num(pos as f64),
                    None => Val::err("#VALUE!"),
                }
            }

            "VALUE" => {
                if args.len() != 1 {
                    return Val::err("#VALUE!");
                }
                let v = self.eval_expr(sheet_idx, &args[0]);
                match v {
                    Val::Num(n) => Val::Num(normalize_zero(n)),
                    Val::Empty => Val::Num(0.0),
                    Val::Err(e) => Val::Err(e),
                    Val::Bool(_) => Val::err("#VALUE!"),
                    Val::Text(s) => {
                        if let Some(n) = parse_excel_number_text(&s) {
                            Val::Num(n)
                        } else if let Some(serial) = parse_date_string_to_serial(&s) {
                            Val::Num(serial)
                        } else {
                            Val::err("#VALUE!")
                        }
                    }
                }
            }

            "TEXT" => {
                if args.len() != 2 {
                    return Val::err("#VALUE!");
                }
                let v = self.eval_expr(sheet_idx, &args[0]);
                if let Some(e) = v.is_err() {
                    return Val::Err(e.to_string());
                }
                let fmt = match self.eval_expr(sheet_idx, &args[1]).to_formula_text() {
                    Ok(s) => s,
                    Err(e) => return Val::Err(e),
                };
                eval_text_format(&v, &fmt)
            }

            /* -------------------- Date & Time Functions -------------------- */
            "TODAY" => {
                if !args.is_empty() {
                    return Val::err("#VALUE!");
                }
                let now = Local::now();
                let serial = ymd_to_excel_serial(now.year(), now.month(), now.day());
                Val::Num(serial as f64)
            }

            "NOW" => {
                if !args.is_empty() {
                    return Val::err("#VALUE!");
                }
                let now = Local::now();
                let serial = ymd_to_excel_serial(now.year(), now.month(), now.day()) as f64;
                let secs =
                    (now.hour() * 3600 + now.minute() * 60 + now.second()) as f64 / 86400.0;
                Val::Num(serial + secs)
            }

            "DATE" => {
                if args.len() != 3 {
                    return Val::err("#VALUE!");
                }
                let raw_y = match self.eval_expr(sheet_idx, &args[0]).to_num_strict() {
                    Ok(v) => v.trunc() as i64,
                    Err(e) => return Val::Err(e),
                };
                let raw_m = match self.eval_expr(sheet_idx, &args[1]).to_num_strict() {
                    Ok(v) => v.trunc() as i64,
                    Err(e) => return Val::Err(e),
                };
                let raw_d = match self.eval_expr(sheet_idx, &args[2]).to_num_strict() {
                    Ok(v) => v.trunc() as i64,
                    Err(e) => return Val::Err(e),
                };
                if raw_y < 0 || raw_y > 9999 {
                    return Val::err("#NUM!");
                }
                let y = if raw_y < 1900 { raw_y + 1900 } else { raw_y };
                let total_months = y * 12 + (raw_m - 1);
                let ny = total_months.div_euclid(12);
                let nm = (total_months.rem_euclid(12) + 1) as u32;
                let days = days_from_civil(ny, nm, 1) + (raw_d - 1);
                let serial = if days >= -25508 {
                    days + 25569
                } else {
                    days + 25568
                };
                if serial < 0 || serial > 2_958_465 {
                    return Val::err("#NUM!");
                }
                Val::Num(serial as f64)
            }

            "YEAR" | "MONTH" | "DAY" => {
                if args.len() != 1 {
                    return Val::err("#VALUE!");
                }
                let v = self.eval_expr(sheet_idx, &args[0]);
                let serial = match val_to_date_serial(&v) {
                    Ok(s) => s.floor() as i64,
                    Err(e) => return Val::Err(e),
                };
                let Some((y, m, d)) = excel_serial_to_ymd(serial) else {
                    return Val::err("#NUM!");
                };
                match name {
                    "YEAR" => Val::Num(y as f64),
                    "MONTH" => Val::Num(m as f64),
                    "DAY" => Val::Num(d as f64),
                    _ => unreachable!(),
                }
            }

            /* -------------------- Lookup & Reference -------------------- */
            "VLOOKUP" => self.eval_vlookup(sheet_idx, args),
            "HLOOKUP" => self.eval_hlookup(sheet_idx, args),
            "XLOOKUP" => self.eval_xlookup(sheet_idx, args),
            "INDEX" => match self.eval_index_matrix(sheet_idx, args) {
                Ok(m) => m.data.into_iter().next().unwrap_or(Val::Empty),
                Err(e) => Val::Err(e),
            },
            "MATCH" => self.eval_match(sheet_idx, args),

            /* -------------------- Information & Conversion -------------------- */
            "ISBLANK" => {
                if args.len() != 1 {
                    return Val::err("#VALUE!");
                }
                let v = self.eval_expr(sheet_idx, &args[0]);
                Val::Bool(matches!(v, Val::Empty))
            }
            "ISNUMBER" => {
                if args.len() != 1 {
                    return Val::err("#VALUE!");
                }
                let v = self.eval_expr(sheet_idx, &args[0]);
                Val::Bool(matches!(v, Val::Num(_)))
            }
            "ISTEXT" => {
                if args.len() != 1 {
                    return Val::err("#VALUE!");
                }
                let v = self.eval_expr(sheet_idx, &args[0]);
                Val::Bool(matches!(v, Val::Text(_)))
            }
            "ISERROR" => {
                if args.len() != 1 {
                    return Val::err("#VALUE!");
                }
                let v = self.eval_expr(sheet_idx, &args[0]);
                Val::Bool(matches!(v, Val::Err(_)))
            }
            "ISNA" => {
                if args.len() != 1 {
                    return Val::err("#VALUE!");
                }
                let v = self.eval_expr(sheet_idx, &args[0]);
                Val::Bool(matches!(v, Val::Err(e) if e.eq_ignore_ascii_case("#N/A")))
            }
            "N" => {
                if args.len() != 1 {
                    return Val::err("#VALUE!");
                }
                match self.eval_expr(sheet_idx, &args[0]) {
                    Val::Num(n) => Val::Num(normalize_zero(n)),
                    Val::Bool(b) => Val::Num(if b { 1.0 } else { 0.0 }),
                    Val::Err(e) => Val::Err(e),
                    Val::Text(_) | Val::Empty => Val::Num(0.0),
                }
            }
            "T" => {
                if args.len() != 1 {
                    return Val::err("#VALUE!");
                }
                match self.eval_expr(sheet_idx, &args[0]) {
                    Val::Text(s) => Val::Text(s),
                    Val::Err(e) => Val::Err(e),
                    Val::Num(_) | Val::Bool(_) | Val::Empty => Val::Text(String::new()),
                }
            }

            _ => Val::err("#NAME?"),
        }
    }

    fn eval_logical_agg(&mut self, sheet_idx: usize, args: &[Expr], mode: LogicalMode) -> Val {
        if args.is_empty() {
            return Val::err("#VALUE!");
        }
        let mut saw_any = false;
        let mut true_count = 0usize;

        for arg in args {
            match arg {
                Expr::EmptyArg => continue,
                Expr::Range { sheet, spec } => {
                    let mat = match self.eval_range_matrix(sheet_idx, sheet, spec) {
                        Ok(m) => m,
                        Err(e) => return Val::Err(e),
                    };
                    for v in mat.data {
                        match v {
                            Val::Bool(b) => {
                                saw_any = true;
                                if b {
                                    true_count += 1;
                                    if matches!(mode, LogicalMode::Or) {
                                        return Val::Bool(true);
                                    }
                                } else if matches!(mode, LogicalMode::And) {
                                    return Val::Bool(false);
                                }
                            }
                            Val::Num(n) => {
                                saw_any = true;
                                let b = n.abs() > 0.0;
                                if b {
                                    true_count += 1;
                                    if matches!(mode, LogicalMode::Or) {
                                        return Val::Bool(true);
                                    }
                                } else if matches!(mode, LogicalMode::And) {
                                    return Val::Bool(false);
                                }
                            }
                            Val::Err(e) => return Val::Err(e),
                            Val::Text(_) | Val::Empty => {}
                        }
                    }
                }
                Expr::CellRef { .. } => {
                    let v = self.eval_expr(sheet_idx, arg);
                    match v {
                        Val::Bool(b) => {
                            saw_any = true;
                            if b {
                                true_count += 1;
                                if matches!(mode, LogicalMode::Or) {
                                    return Val::Bool(true);
                                }
                            } else if matches!(mode, LogicalMode::And) {
                                return Val::Bool(false);
                            }
                        }
                        Val::Num(n) => {
                            saw_any = true;
                            let b = n.abs() > 0.0;
                            if b {
                                true_count += 1;
                                if matches!(mode, LogicalMode::Or) {
                                    return Val::Bool(true);
                                }
                            } else if matches!(mode, LogicalMode::And) {
                                return Val::Bool(false);
                            }
                        }
                        Val::Err(e) => return Val::Err(e),
                        Val::Text(_) | Val::Empty => {}
                    }
                }
                _ => {
                    let v = self.eval_expr(sheet_idx, arg);
                    let b = match v.to_bool_strict() {
                        Ok(b) => b,
                        Err(e) => return Val::Err(e),
                    };
                    saw_any = true;
                    if b {
                        true_count += 1;
                        if matches!(mode, LogicalMode::Or) {
                            return Val::Bool(true);
                        }
                    } else if matches!(mode, LogicalMode::And) {
                        return Val::Bool(false);
                    }
                }
            }
        }

        if !saw_any {
            return Val::err("#VALUE!");
        }
        match mode {
            LogicalMode::And => Val::Bool(true),
            LogicalMode::Or => Val::Bool(false),
            LogicalMode::Xor => Val::Bool(true_count % 2 == 1),
        }
    }

    fn eval_round(&mut self, sheet_idx: usize, args: &[Expr], mode: RoundMode) -> Val {
        if args.len() != 2 {
            return Val::err("#VALUE!");
        }
        let v = match self.eval_expr(sheet_idx, &args[0]).to_num_strict() {
            Ok(n) => n,
            Err(e) => return Val::Err(e),
        };
        let digits = match self.eval_expr(sheet_idx, &args[1]).to_num_strict() {
            Ok(n) => n.trunc() as i32,
            Err(e) => return Val::Err(e),
        };
        if v == 0.0 {
            return Val::Num(0.0);
        }
        let (scaled, factor, div_mode) = if digits >= 0 {
            let f = 10_f64.powi(digits);
            (v * f, f, true)
        } else {
            let f = 10_f64.powi(-digits);
            (v / f, f, false)
        };
        if !scaled.is_finite() {
            return Val::Num(v);
        }
        let rounded_scaled = match mode {
            RoundMode::Nearest => {
                // Guard against binary float drift (e.g. 1.005 * 100 = 100.49999999999999)
                let adjusted = scaled + 1e-12 * scaled.signum();
                adjusted.round()
            }
            RoundMode::AwayFromZero => {
                if (scaled - scaled.round()).abs() < 1e-11 {
                    scaled.round()
                } else {
                    scaled.abs().ceil() * scaled.signum()
                }
            }
            RoundMode::TowardZero => {
                if (scaled - scaled.round()).abs() < 1e-11 {
                    scaled.round()
                } else {
                    scaled.trunc()
                }
            }
        };
        let res = if div_mode {
            rounded_scaled / factor
        } else {
            rounded_scaled * factor
        };
        Val::Num(normalize_zero(res))
    }

    fn eval_ceiling_floor(&mut self, sheet_idx: usize, args: &[Expr], is_ceiling: bool) -> Val {
        if args.is_empty() || args.len() > 2 {
            return Val::err("#VALUE!");
        }
        let n = match self.eval_expr(sheet_idx, &args[0]).to_num_strict() {
            Ok(v) => v,
            Err(e) => return Val::Err(e),
        };
        let sig = if args.len() == 2 && !matches!(args[1], Expr::EmptyArg) {
            match self.eval_expr(sheet_idx, &args[1]).to_num_strict() {
                Ok(v) => v,
                Err(e) => return Val::Err(e),
            }
        } else if n < 0.0 {
            -1.0
        } else {
            1.0
        };
        if sig == 0.0 {
            return if is_ceiling {
                Val::Num(0.0)
            } else {
                Val::err("#DIV/0!")
            };
        }
        if n > 0.0 && sig < 0.0 {
            return Val::err("#NUM!");
        }
        if n == 0.0 {
            return Val::Num(0.0);
        }
        let q = n / sig;
        let snapped = if (q - q.round()).abs() < 1e-11 {
            q.round()
        } else if is_ceiling {
            q.ceil()
        } else {
            q.floor()
        };
        Val::Num(normalize_zero(snapped * sig))
    }

    fn eval_sum_or_avg_if(&mut self, sheet_idx: usize, args: &[Expr], is_avg: bool) -> Val {
        if args.len() < 2 || args.len() > 3 {
            return Val::err("#VALUE!");
        }
        let crit_mat = match self.eval_to_matrix(sheet_idx, &args[0]) {
            Ok(m) => m,
            Err(e) => return Val::Err(e),
        };
        let crit = self.eval_expr(sheet_idx, &args[1]);
        let val_mat = if args.len() == 3 && !matches!(args[2], Expr::EmptyArg) {
            match self.eval_to_matrix(sheet_idx, &args[2]) {
                Ok(m) => m,
                Err(e) => return Val::Err(e),
            }
        } else {
            crit_mat.clone()
        };

        let mut total = 0.0;
        let mut count = 0usize;
        for (i, cv) in crit_mat.data.iter().enumerate() {
            if matches_criteria(cv, &crit) {
                if let Some(sv) = val_mat.data.get(i) {
                    match sv {
                        Val::Num(n) => {
                            total += *n;
                            count += 1;
                        }
                        Val::Err(e) => return Val::Err(e.clone()),
                        _ => {}
                    }
                }
            }
        }
        if is_avg {
            if count == 0 {
                Val::err("#DIV/0!")
            } else {
                Val::Num(normalize_zero(total / count as f64))
            }
        } else {
            Val::Num(normalize_zero(total))
        }
    }

    fn eval_sum_or_avg_ifs(&mut self, sheet_idx: usize, args: &[Expr], is_avg: bool) -> Val {
        if args.len() < 3 || (args.len() - 1) % 2 != 0 {
            return Val::err("#VALUE!");
        }
        let val_mat = match self.eval_to_matrix(sheet_idx, &args[0]) {
            Ok(m) => m,
            Err(e) => return Val::Err(e),
        };
        let mut pairs = Vec::new();
        for pair in args[1..].chunks_exact(2) {
            let cm = match self.eval_to_matrix(sheet_idx, &pair[0]) {
                Ok(m) => m,
                Err(e) => return Val::Err(e),
            };
            if cm.rows != val_mat.rows || cm.cols != val_mat.cols {
                return Val::err("#VALUE!");
            }
            let cv = self.eval_expr(sheet_idx, &pair[1]);
            pairs.push((cm, cv));
        }

        let mut total = 0.0;
        let mut count = 0usize;
        for i in 0..val_mat.data.len() {
            let all_match = pairs
                .iter()
                .all(|(cm, cv)| matches_criteria(&cm.data[i], cv));
            if all_match {
                match &val_mat.data[i] {
                    Val::Num(n) => {
                        total += *n;
                        count += 1;
                    }
                    Val::Err(e) => return Val::Err(e.clone()),
                    _ => {}
                }
            }
        }
        if is_avg {
            if count == 0 {
                Val::err("#DIV/0!")
            } else {
                Val::Num(normalize_zero(total / count as f64))
            }
        } else {
            Val::Num(normalize_zero(total))
        }
    }

    fn eval_countif(&mut self, sheet_idx: usize, args: &[Expr]) -> Val {
        if args.len() != 2 {
            return Val::err("#VALUE!");
        }
        let mat = match self.eval_to_matrix(sheet_idx, &args[0]) {
            Ok(m) => m,
            Err(e) => return Val::Err(e),
        };
        let crit = self.eval_expr(sheet_idx, &args[1]);
        let count = mat
            .data
            .iter()
            .filter(|cv| matches_criteria(cv, &crit))
            .count();
        Val::Num(count as f64)
    }

    fn eval_countifs(&mut self, sheet_idx: usize, args: &[Expr]) -> Val {
        if args.len() < 2 || args.len() % 2 != 0 {
            return Val::err("#VALUE!");
        }
        let mut pairs = Vec::new();
        let mut dims: Option<(usize, usize)> = None;
        for pair in args.chunks_exact(2) {
            let cm = match self.eval_to_matrix(sheet_idx, &pair[0]) {
                Ok(m) => m,
                Err(e) => return Val::Err(e),
            };
            if let Some((r, c)) = dims {
                if cm.rows != r || cm.cols != c {
                    return Val::err("#VALUE!");
                }
            } else {
                dims = Some((cm.rows, cm.cols));
            }
            let cv = self.eval_expr(sheet_idx, &pair[1]);
            pairs.push((cm, cv));
        }
        let len = pairs[0].0.data.len();
        let mut count = 0usize;
        for i in 0..len {
            if pairs
                .iter()
                .all(|(cm, cv)| matches_criteria(&cm.data[i], cv))
            {
                count += 1;
            }
        }
        Val::Num(count as f64)
    }

    fn eval_sumproduct(&mut self, sheet_idx: usize, args: &[Expr]) -> Val {
        if args.is_empty() {
            return Val::err("#VALUE!");
        }
        let mut mats = Vec::with_capacity(args.len());
        let mut dims: Option<(usize, usize)> = None;
        for arg in args {
            let m = match self.eval_to_matrix(sheet_idx, arg) {
                Ok(m) => m,
                Err(e) => return Val::Err(e),
            };
            if let Some((r, c)) = dims {
                if m.rows != r || m.cols != c {
                    return Val::err("#VALUE!");
                }
            } else {
                dims = Some((m.rows, m.cols));
            }
            mats.push(m);
        }
        let len = mats[0].data.len();
        let mut sum = 0.0;
        for i in 0..len {
            let mut prod = 1.0;
            for m in &mats {
                match &m.data[i] {
                    Val::Num(n) => prod *= *n,
                    Val::Err(e) => return Val::Err(e.clone()),
                    // Excel SUMPRODUCT treats text, booleans, and empty cells inside ranges as 0
                    Val::Text(_) | Val::Bool(_) | Val::Empty => prod *= 0.0,
                }
            }
            sum += prod;
        }
        Val::Num(normalize_zero(sum))
    }

    fn lookup_exact_eq(needle: &Val, candidate: &Val) -> bool {
        match (needle, candidate) {
            (Val::Text(pat), Val::Text(txt)) => {
                if has_wildcard(pat) {
                    wildcard_match_full(pat, txt)
                } else {
                    pat.eq_ignore_ascii_case(txt)
                }
            }
            (Val::Num(a), Val::Num(b)) => approx_eq(*a, *b),
            (Val::Bool(a), Val::Bool(b)) => a == b,
            (Val::Empty, Val::Empty) => true,
            (Val::Empty, Val::Num(b)) => approx_eq(0.0, *b),
            (Val::Empty, Val::Text(s)) => s.is_empty(),
            _ => false,
        }
    }

    fn eval_vlookup(&mut self, sheet_idx: usize, args: &[Expr]) -> Val {
        if args.len() < 3 || args.len() > 4 {
            return Val::err("#VALUE!");
        }
        let needle = self.eval_expr(sheet_idx, &args[0]);
        if let Some(e) = needle.is_err() {
            return Val::Err(e.to_string());
        }
        let table = match self.eval_to_matrix(sheet_idx, &args[1]) {
            Ok(m) => m,
            Err(e) => return Val::Err(e),
        };
        let col_idx = match self.eval_expr(sheet_idx, &args[2]).to_num_strict() {
            Ok(n) => n.trunc() as isize,
            Err(e) => return Val::Err(e),
        };
        if col_idx < 1 {
            return Val::err("#VALUE!");
        }
        if col_idx as usize > table.cols {
            return Val::err("#REF!");
        }
        let approx = if args.len() == 4 && !matches!(args[3], Expr::EmptyArg) {
            match self.eval_expr(sheet_idx, &args[3]).to_bool_strict() {
                Ok(b) => b,
                Err(e) => return Val::Err(e),
            }
        } else {
            true
        };

        let target_col = (col_idx - 1) as usize;
        if !approx {
            for r in 0..table.rows {
                if let Some(cand) = table.get(r, 0) {
                    if Self::lookup_exact_eq(&needle, cand) {
                        return table.get(r, target_col).cloned().unwrap_or(Val::Empty);
                    }
                }
            }
            Val::err("#N/A")
        } else {
            let mut best: Option<usize> = None;
            for r in 0..table.rows {
                if let Some(cand) = table.get(r, 0) {
                    if std::mem::discriminant(&needle) != std::mem::discriminant(cand) {
                        continue;
                    }
                    if let Ok(ord) = excel_compare(cand, &needle) {
                        if ord != Ordering::Greater {
                            best = Some(r);
                        } else {
                            break;
                        }
                    }
                }
            }
            match best {
                Some(r) => table.get(r, target_col).cloned().unwrap_or(Val::Empty),
                None => Val::err("#N/A"),
            }
        }
    }

    fn eval_hlookup(&mut self, sheet_idx: usize, args: &[Expr]) -> Val {
        if args.len() < 3 || args.len() > 4 {
            return Val::err("#VALUE!");
        }
        let needle = self.eval_expr(sheet_idx, &args[0]);
        if let Some(e) = needle.is_err() {
            return Val::Err(e.to_string());
        }
        let table = match self.eval_to_matrix(sheet_idx, &args[1]) {
            Ok(m) => m,
            Err(e) => return Val::Err(e),
        };
        let row_idx = match self.eval_expr(sheet_idx, &args[2]).to_num_strict() {
            Ok(n) => n.trunc() as isize,
            Err(e) => return Val::Err(e),
        };
        if row_idx < 1 {
            return Val::err("#VALUE!");
        }
        if row_idx as usize > table.rows {
            return Val::err("#REF!");
        }
        let approx = if args.len() == 4 && !matches!(args[3], Expr::EmptyArg) {
            match self.eval_expr(sheet_idx, &args[3]).to_bool_strict() {
                Ok(b) => b,
                Err(e) => return Val::Err(e),
            }
        } else {
            true
        };

        let target_row = (row_idx - 1) as usize;
        if !approx {
            for c in 0..table.cols {
                if let Some(cand) = table.get(0, c) {
                    if Self::lookup_exact_eq(&needle, cand) {
                        return table.get(target_row, c).cloned().unwrap_or(Val::Empty);
                    }
                }
            }
            Val::err("#N/A")
        } else {
            let mut best: Option<usize> = None;
            for c in 0..table.cols {
                if let Some(cand) = table.get(0, c) {
                    if std::mem::discriminant(&needle) != std::mem::discriminant(cand) {
                        continue;
                    }
                    if let Ok(ord) = excel_compare(cand, &needle) {
                        if ord != Ordering::Greater {
                            best = Some(c);
                        } else {
                            break;
                        }
                    }
                }
            }
            match best {
                Some(c) => table.get(target_row, c).cloned().unwrap_or(Val::Empty),
                None => Val::err("#N/A"),
            }
        }
    }

    fn eval_xlookup(&mut self, sheet_idx: usize, args: &[Expr]) -> Val {
        if args.len() < 3 || args.len() > 6 {
            return Val::err("#VALUE!");
        }
        let needle = self.eval_expr(sheet_idx, &args[0]);
        if let Some(e) = needle.is_err() {
            return Val::Err(e.to_string());
        }
        let lookup_arr = match self.eval_to_matrix(sheet_idx, &args[1]) {
            Ok(m) => m,
            Err(e) => return Val::Err(e),
        };
        let return_arr = match self.eval_to_matrix(sheet_idx, &args[2]) {
            Ok(m) => m,
            Err(e) => return Val::Err(e),
        };
        if lookup_arr.rows != 1 && lookup_arr.cols != 1 {
            return Val::err("#VALUE!");
        }
        let match_mode = if args.len() >= 5 && !matches!(args[4], Expr::EmptyArg) {
            match self.eval_expr(sheet_idx, &args[4]).to_num_strict() {
                Ok(n) => n.trunc() as i32,
                Err(e) => return Val::Err(e),
            }
        } else {
            0
        };
        let search_mode = if args.len() >= 6 && !matches!(args[5], Expr::EmptyArg) {
            match self.eval_expr(sheet_idx, &args[5]).to_num_strict() {
                Ok(n) => n.trunc() as i32,
                Err(e) => return Val::Err(e),
            }
        } else {
            1
        };

        let indices: Vec<usize> = if search_mode == -1 {
            (0..lookup_arr.data.len()).rev().collect()
        } else {
            (0..lookup_arr.data.len()).collect()
        };

        let mut found: Option<usize> = None;
        match match_mode {
            0 | 2 => {
                for idx in indices {
                    let cand = &lookup_arr.data[idx];
                    let matched = if match_mode == 2 {
                        Self::lookup_exact_eq(&needle, cand)
                    } else {
                        match (&needle, cand) {
                            (Val::Text(a), Val::Text(b)) => a.eq_ignore_ascii_case(b),
                            (Val::Num(a), Val::Num(b)) => approx_eq(*a, *b),
                            (Val::Bool(a), Val::Bool(b)) => a == b,
                            (Val::Empty, Val::Empty) => true,
                            _ => false,
                        }
                    };
                    if matched {
                        found = Some(idx);
                        break;
                    }
                }
            }
            -1 => {
                // Exact match or next smaller
                let mut best_val: Option<&Val> = None;
                for idx in indices {
                    let cand = &lookup_arr.data[idx];
                    if std::mem::discriminant(&needle) != std::mem::discriminant(cand) {
                        continue;
                    }
                    if let Ok(ord) = excel_compare(cand, &needle) {
                        if ord == Ordering::Equal {
                            found = Some(idx);
                            break;
                        }
                        if ord == Ordering::Less
                            && best_val.map_or(true, |bv| {
                                excel_compare(cand, bv) == Ok(Ordering::Greater)
                            })
                        {
                            best_val = Some(cand);
                            found = Some(idx);
                        }
                    }
                }
            }
            1 => {
                // Exact match or next larger
                let mut best_val: Option<&Val> = None;
                for idx in indices {
                    let cand = &lookup_arr.data[idx];
                    if std::mem::discriminant(&needle) != std::mem::discriminant(cand) {
                        continue;
                    }
                    if let Ok(ord) = excel_compare(cand, &needle) {
                        if ord == Ordering::Equal {
                            found = Some(idx);
                            break;
                        }
                        if ord == Ordering::Greater
                            && best_val.map_or(true, |bv| {
                                excel_compare(cand, bv) == Ok(Ordering::Less)
                            })
                        {
                            best_val = Some(cand);
                            found = Some(idx);
                        }
                    }
                }
            }
            _ => return Val::err("#VALUE!"),
        }

        if let Some(idx) = found {
            if let Some(v) = return_arr.data.get(idx) {
                return v.clone();
            }
            return Val::err("#REF!");
        }

        if args.len() >= 4 && !matches!(args[3], Expr::EmptyArg) {
            self.eval_expr(sheet_idx, &args[3])
        } else {
            Val::err("#N/A")
        }
    }

    fn eval_match(&mut self, sheet_idx: usize, args: &[Expr]) -> Val {
        if args.len() < 2 || args.len() > 3 {
            return Val::err("#VALUE!");
        }
        let needle = self.eval_expr(sheet_idx, &args[0]);
        if let Some(e) = needle.is_err() {
            return Val::Err(e.to_string());
        }
        let mat = match self.eval_to_matrix(sheet_idx, &args[1]) {
            Ok(m) => m,
            Err(e) => return Val::Err(e),
        };
        if mat.rows != 1 && mat.cols != 1 {
            return Val::err("#N/A");
        }
        let match_type = if args.len() == 3 && !matches!(args[2], Expr::EmptyArg) {
            match self.eval_expr(sheet_idx, &args[2]).to_num_strict() {
                Ok(n) => n.trunc() as i32,
                Err(e) => return Val::Err(e),
            }
        } else {
            1
        };

        if match_type == 0 {
            for (i, cand) in mat.data.iter().enumerate() {
                if Self::lookup_exact_eq(&needle, cand) {
                    return Val::Num((i + 1) as f64);
                }
            }
            Val::err("#N/A")
        } else if match_type > 0 {
            // Ascending: largest value <= needle
            let mut best: Option<usize> = None;
            for (i, cand) in mat.data.iter().enumerate() {
                if std::mem::discriminant(&needle) != std::mem::discriminant(cand) {
                    continue;
                }
                if let Ok(ord) = excel_compare(cand, &needle) {
                    if ord != Ordering::Greater {
                        best = Some(i + 1);
                    } else {
                        break;
                    }
                }
            }
            match best {
                Some(pos) => Val::Num(pos as f64),
                None => Val::err("#N/A"),
            }
        } else {
            // Descending (-1): smallest value >= needle
            let mut best: Option<usize> = None;
            for (i, cand) in mat.data.iter().enumerate() {
                if std::mem::discriminant(&needle) != std::mem::discriminant(cand) {
                    continue;
                }
                if let Ok(ord) = excel_compare(cand, &needle) {
                    if ord != Ordering::Less {
                        best = Some(i + 1);
                    } else {
                        break;
                    }
                }
            }
            match best {
                Some(pos) => Val::Num(pos as f64),
                None => Val::err("#N/A"),
            }
        }
    }
}

#[derive(Copy, Clone)]
enum LogicalMode {
    And,
    Or,
    Xor,
}

#[derive(Copy, Clone)]
enum RoundMode {
    Nearest,
    AwayFromZero,
    TowardZero,
}

/* ============================================================================
   Public Workbook Evaluation Entrypoint
   ============================================================================ */

pub fn evaluate_workbook(
    wb: &XlsxWorkbookData,
    edits: &[XlsxCellEdit],
) -> EvaluatedWorkbookResult {
    let mut ctx = CalcContext::from_workbook(wb, edits);
    let keys: Vec<(usize, String)> = ctx.cells.keys().cloned().collect();
    let mut values = HashMap::new();
    let mut errors = HashMap::new();
    let mut evaluated_formulas = 0usize;
    let mut error_count = 0usize;

    for (s_idx, cell_ref) in keys {
        if let Some(CellSource::Formula(_)) = ctx.cells.get(&(s_idx, cell_ref.clone())) {
            evaluated_formulas += 1;
            let v = ctx.eval_cell(s_idx, &cell_ref);
            let key_str = format!("{s_idx}:{cell_ref}");
            if let Val::Err(ref e) = v {
                error_count += 1;
                errors.insert(key_str.clone(), e.clone());
            }
            values.insert(key_str, v.to_display_text());
        }
    }

    EvaluatedWorkbookResult {
        values,
        evaluated_formulas,
        error_count,
        errors,
    }
}

/* ============================================================================
   Unit & Integration Tests
   ============================================================================ */

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xlsx_studio::{read_xlsx_workbook_inner, XlsxCellData, XlsxSheetData};
    use std::path::PathBuf;

    fn sample_workbook() -> XlsxWorkbookData {
        XlsxWorkbookData {
            rel_path: "test.xlsx".into(),
            filename: "test.xlsx".into(),
            sheets: vec![
                XlsxSheetData {
                    index: 0,
                    sheet_index: 0,
                    name: "Summary".into(),
                    max_row: 5,
                    max_col: 3,
                    cells: vec![
                        XlsxCellData {
                            cell_ref: "A1".into(),
                            row: 1,
                            col: 1,
                            value: "0".into(),
                            formula: Some("'Travel'!C4".into()),
                            cell_type: "n".into(),
                            ..Default::default()
                        },
                        XlsxCellData {
                            cell_ref: "A2".into(),
                            row: 2,
                            col: 1,
                            value: "".into(),
                            formula: Some("IF(A1>100,\"HIGH\",\"LOW\")".into()),
                            cell_type: "str".into(),
                            ..Default::default()
                        },
                        XlsxCellData {
                            cell_ref: "A3".into(),
                            row: 3,
                            col: 1,
                            value: "0".into(),
                            formula: Some("ROUND(A1*1.06,2)".into()),
                            cell_type: "n".into(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
                XlsxSheetData {
                    index: 1,
                    sheet_index: 1,
                    name: "Travel".into(),
                    max_row: 5,
                    max_col: 3,
                    cells: vec![
                        XlsxCellData {
                            cell_ref: "A1".into(),
                            row: 1,
                            col: 1,
                            value: "100".into(),
                            formula: None,
                            cell_type: "n".into(),
                            ..Default::default()
                        },
                        XlsxCellData {
                            cell_ref: "B1".into(),
                            row: 1,
                            col: 2,
                            value: "0.6".into(),
                            formula: None,
                            cell_type: "n".into(),
                            ..Default::default()
                        },
                        XlsxCellData {
                            cell_ref: "C1".into(),
                            row: 1,
                            col: 3,
                            value: "0".into(),
                            formula: Some("A1*B1".into()),
                            cell_type: "n".into(),
                            ..Default::default()
                        },
                        XlsxCellData {
                            cell_ref: "C2".into(),
                            row: 2,
                            col: 3,
                            value: "50".into(),
                            formula: None,
                            cell_type: "n".into(),
                            ..Default::default()
                        },
                        XlsxCellData {
                            cell_ref: "C4".into(),
                            row: 4,
                            col: 3,
                            value: "0".into(),
                            formula: Some("SUM(C1:C2)".into()),
                            cell_type: "n".into(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
            ],
        }
    }

    fn eval_single_sheet(cells: Vec<(&str, &str, Option<&str>)>) -> EvaluatedWorkbookResult {
        let mut cell_vec = Vec::new();
        let mut max_r = 1u32;
        let mut max_c = 1u32;
        for (cref, val, f) in cells {
            let (c, r) = parse_cell_coords(cref).unwrap();
            max_r = max_r.max(r as u32);
            max_c = max_c.max(c as u32);
            cell_vec.push(XlsxCellData {
                cell_ref: cref.to_string(),
                row: r as u32,
                col: c as u32,
                value: val.to_string(),
                formula: f.map(str::to_string),
                cell_type: if f.is_some() {
                    "formula".into()
                } else {
                    "".into()
                },
                ..Default::default()
            });
        }
        let wb = XlsxWorkbookData {
            rel_path: "unit.xlsx".into(),
            filename: "unit.xlsx".into(),
            sheets: vec![XlsxSheetData {
                index: 0,
                sheet_index: 0,
                name: "Sheet1".into(),
                max_row: max_r,
                max_col: max_c,
                cells: cell_vec,
                ..Default::default()
            }],
        };
        evaluate_workbook(&wb, &[])
    }

    fn load_real_or_generated_claim_template() -> XlsxWorkbookData {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let repo_root = manifest_dir.join("..").join("..");
        let real_tpl = repo_root.join("Templete").join("Claim_Form_Template.xlsx");
        if real_tpl.is_file() {
            return read_xlsx_workbook_inner(&repo_root, "Templete/Claim_Form_Template.xlsx")
                .expect("Failed to load real Templete/Claim_Form_Template.xlsx");
        }
        // Fallback: generate into a temporary directory via claims::regenerate_claim_template
        let tmp_root = std::env::temp_dir().join(format!(
            "ferrodesk_gridcraft_tpl_test_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&tmp_root);
        crate::claims::regenerate_claim_template(&tmp_root)
            .expect("Failed to regenerate claim template in temp dir");
        let wb = read_xlsx_workbook_inner(&tmp_root, "Templete/Claim_Form_Template.xlsx")
            .expect("Failed to load regenerated Claim_Form_Template.xlsx");
        let _ = std::fs::remove_dir_all(&tmp_root);
        wb
    }

    #[test]
    fn test_cross_sheet_formula_eval() {
        let wb = sample_workbook();
        let res = evaluate_workbook(&wb, &[]);
        assert_eq!(res.values.get("1:C1").map(String::as_str), Some("60"));
        assert_eq!(res.values.get("1:C4").map(String::as_str), Some("110"));
        assert_eq!(res.values.get("0:A1").map(String::as_str), Some("110"));
        assert_eq!(res.values.get("0:A2").map(String::as_str), Some("HIGH"));
        assert_eq!(res.values.get("0:A3").map(String::as_str), Some("116.60"));
        assert_eq!(res.error_count, 0);
    }

    #[test]
    fn test_fill_down_shifts_relative_rows() {
        let edits = fill_down_edits(&FillRangeRequest {
            sheet_index: 1,
            source_cell_ref: "C1".into(),
            source_value: "=A1*B$1".into(),
            is_formula: true,
            target_start_row: 2,
            target_end_row: 4,
            col: 3,
        });
        assert_eq!(edits.len(), 3);
        assert_eq!(edits[0].cell_ref, "C2");
        assert_eq!(edits[0].value, "A2*B$1");
        assert_eq!(edits[2].cell_ref, "C4");
        assert_eq!(edits[2].value, "A4*B$1");
    }

    #[test]
    fn test_real_claim_template_zero_errors_and_company_setup_propagation() {
        let wb = load_real_or_generated_claim_template();
        assert_eq!(wb.sheets.len(), 6, "Claim template must have 6 sheets");

        // 1. Evaluate unmodified template: MUST have 0 errors
        let res = evaluate_workbook(&wb, &[]);
        assert!(
            res.evaluated_formulas > 0,
            "Expected formula cells in Claim_Form_Template.xlsx"
        );
        assert_eq!(
            res.error_count, 0,
            "Expected 0 errors on Claim_Form_Template.xlsx, got errors: {:?}",
            res.errors
        );
        // Verify Company Setup!B3 -> Claim Summary!C1 matches on-disk value (or clean default if blank)
        let setup_b3 = wb
            .sheets
            .get(5)
            .and_then(|s| s.cells.iter().find(|c| c.cell_ref == "B3"))
            .map(|c| c.value.trim())
            .unwrap_or("");
        let expected_c1 = if setup_b3.is_empty() {
            "Company Name (Set in Company Setup)"
        } else {
            setup_b3
        };
        assert_eq!(
            res.values.get("0:C1").map(String::as_str),
            Some(expected_c1),
            "Claim Summary!C1 must propagate live from Company Setup!B3"
        );

        // Also verify a freshly generated Claim_Form_Template has clean default placeholder & 0 errors
        {
            let tmp_root = std::env::temp_dir().join(format!(
                "ferrodesk_clean_claim_tpl_check_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_root);
            std::fs::create_dir_all(&tmp_root).unwrap();
            crate::claims::regenerate_claim_template(&tmp_root).unwrap();
            let fresh_wb =
                read_xlsx_workbook_inner(&tmp_root, "Templete/Claim_Form_Template.xlsx").unwrap();
            let fresh_res = evaluate_workbook(&fresh_wb, &[]);
            assert_eq!(fresh_res.error_count, 0);
            assert_eq!(
                fresh_res.values.get("0:C1").map(String::as_str),
                Some("Company Name (Set in Company Setup)")
            );
            let _ = std::fs::remove_dir_all(&tmp_root);
        }

        // 2. Edit 'Company Setup'!B3:B7 and verify propagation to Claim Summary C1:C4
        let edits = vec![
            XlsxCellEdit {
                sheet_name: Some("Company Setup".into()),
                sheet_index: None,
                cell_ref: "B3".into(),
                value: "Test Co Sdn Bhd".into(),
                ..Default::default()
            },
            XlsxCellEdit {
                sheet_name: Some("Company Setup".into()),
                sheet_index: None,
                cell_ref: "B4".into(),
                value: "202401009999".into(),
                ..Default::default()
            },
            XlsxCellEdit {
                sheet_name: Some("Company Setup".into()),
                sheet_index: None,
                cell_ref: "B5".into(),
                value: "10 Jalan Contoh, Kuala Lumpur".into(),
                ..Default::default()
            },
            XlsxCellEdit {
                sheet_name: Some("Company Setup".into()),
                sheet_index: None,
                cell_ref: "B6".into(),
                value: "03-55501234".into(),
                ..Default::default()
            },
            XlsxCellEdit {
                sheet_name: Some("Company Setup".into()),
                sheet_index: None,
                cell_ref: "B7".into(),
                value: "finance@testco.example".into(),
                ..Default::default()
            },
            // Also edit Misc & Purchases G10 to test numeric cross-sheet rollup -> Claim Summary E19/E20/E22
            XlsxCellEdit {
                sheet_name: Some("Misc & Purchases".into()),
                sheet_index: None,
                cell_ref: "G10".into(),
                value: "85.50".into(),
                ..Default::default()
            },
        ];

        let res2 = evaluate_workbook(&wb, &edits);
        assert_eq!(res2.error_count, 0, "Errors after edit: {:?}", res2.errors);
        let c1 = res2.values.get("0:C1").cloned().unwrap_or_default();
        assert!(
            c1.contains("Test Co Sdn Bhd"),
            "Claim Summary C1 should contain edited company name, got: '{c1}'"
        );
        assert_eq!(
            res2.values.get("0:C2").map(String::as_str),
            Some("Reg. No. 202401009999")
        );
        assert_eq!(
            res2.values.get("0:C3").map(String::as_str),
            Some("10 Jalan Contoh, Kuala Lumpur")
        );
        assert_eq!(
            res2.values.get("0:C4").map(String::as_str),
            Some("Tel: 03-55501234 | Email: finance@testco.example")
        );
        assert_eq!(res2.values.get("0:E19").map(String::as_str), Some("85.50"));
        assert_eq!(res2.values.get("0:E20").map(String::as_str), Some("85.50"));
        assert_eq!(res2.values.get("0:E22").map(String::as_str), Some("85.50"));
    }

    #[test]
    fn test_strings_concat_comparisons_and_text_functions() {
        let res = eval_single_sheet(vec![
            ("A1", "", Some(r#""Say ""Hi""""#)),
            ("A2", "", Some(r#""foo" & " " & "bar""#)),
            ("A3", "", Some(r#""Hello"="HELLO""#)),
            ("A4", "", Some(r#""Hello"<>"WORLD""#)),
            ("A5", "", Some(r#"EXACT("Hello","HELLO")"#)),
            ("A6", "", Some(r#"TRIM("   alpha   beta   ")"#)),
            ("A7", "", Some(r#"LEFT("FerroDesk",5)&"-"&RIGHT("FerroDesk",4)"#)),
            ("A8", "", Some(r#"MID("FerroDesk",6,4)"#)),
            ("A9", "", Some(r#"LEN("FerroDesk")"#)),
            ("A10", "", Some(r#"UPPER("abc")&"/"&LOWER("XYZ")&"/"&PROPER("hello world")"#)),
            ("A11", "", Some(r#"SUBSTITUTE("a-b-c","-","/",2)"#)),
            ("A12", "", Some(r#"REPLACE("abcdef",2,3,"XYZ")"#)),
            ("A13", "", Some(r#"REPT("ab",3)"#)),
            ("A14", "", Some(r#"FIND("D","FerroDesk")"#)),
            ("A15", "", Some(r#"SEARCH("d*k","FerroDesk")"#)),
            ("A16", "", Some(r#"TEXTJOIN(", ",TRUE,"A","","B","C")"#)),
            ("A17", "", Some(r#"VALUE("1,234.50")+0.5"#)),
            ("A18", "", Some(r#"CONCAT("X",1,TRUE)"#)),
        ]);
        assert_eq!(res.error_count, 0, "Errors: {:?}", res.errors);
        assert_eq!(res.values.get("0:A1").map(String::as_str), Some(r#"Say "Hi""#));
        assert_eq!(res.values.get("0:A2").map(String::as_str), Some("foo bar"));
        assert_eq!(res.values.get("0:A3").map(String::as_str), Some("TRUE"));
        assert_eq!(res.values.get("0:A4").map(String::as_str), Some("TRUE"));
        assert_eq!(res.values.get("0:A5").map(String::as_str), Some("FALSE"));
        assert_eq!(res.values.get("0:A6").map(String::as_str), Some("alpha beta"));
        assert_eq!(res.values.get("0:A7").map(String::as_str), Some("Ferro-Desk"));
        assert_eq!(res.values.get("0:A8").map(String::as_str), Some("Desk"));
        assert_eq!(res.values.get("0:A9").map(String::as_str), Some("9"));
        assert_eq!(
            res.values.get("0:A10").map(String::as_str),
            Some("ABC/xyz/Hello World")
        );
        assert_eq!(res.values.get("0:A11").map(String::as_str), Some("a-b/c"));
        assert_eq!(res.values.get("0:A12").map(String::as_str), Some("aXYZef"));
        assert_eq!(res.values.get("0:A13").map(String::as_str), Some("ababab"));
        assert_eq!(res.values.get("0:A14").map(String::as_str), Some("6"));
        assert_eq!(res.values.get("0:A15").map(String::as_str), Some("6"));
        assert_eq!(res.values.get("0:A16").map(String::as_str), Some("A, B, C"));
        assert_eq!(res.values.get("0:A17").map(String::as_str), Some("1235"));
        assert_eq!(res.values.get("0:A18").map(String::as_str), Some("X1TRUE"));
    }

    #[test]
    fn test_lazy_logical_and_math_rounding() {
        let res = eval_single_sheet(vec![
            // Lazy IF does not evaluate 1/0 branch
            ("A1", "", Some("IF(TRUE,42,1/0)")),
            ("A2", "", Some("IF(FALSE,1/0,99)")),
            ("A3", "", Some("IFS(1=2,\"a\",2=2,\"b\",TRUE,1/0)")),
            ("A4", "", Some("IFERROR(1/0,\"safe\")")),
            ("A5", "", Some("IFNA(#N/A,\"fallback\")")),
            ("A6", "", Some("AND(TRUE,1>0,NOT(FALSE))")),
            ("A7", "", Some("OR(FALSE,2>1,1/0)")),
            ("A8", "", Some("XOR(TRUE,FALSE,FALSE)")),
            // Negative ROUNDUP (away from zero) & ROUNDDOWN (toward zero)
            ("B1", "", Some("ROUNDUP(-3.2,0)")),
            ("B2", "", Some("ROUNDDOWN(-3.9,0)")),
            ("B3", "", Some("ROUNDUP(3.141,2)")),
            ("B4", "", Some("ROUNDDOWN(3.149,2)")),
            ("B5", "", Some("INT(-8.1)")),
            ("B6", "", Some("MOD(-3,2)")),
            ("B7", "", Some("POWER(2,3)+SQRT(9)")),
            ("B8", "", Some("CEILING(2.1,0.5)")),
            ("B9", "", Some("FLOOR(2.9,0.5)")),
            ("B10", "", Some("-2^2 + 50%")),
        ]);
        assert_eq!(res.error_count, 0, "Errors: {:?}", res.errors);
        assert_eq!(res.values.get("0:A1").map(String::as_str), Some("42"));
        assert_eq!(res.values.get("0:A2").map(String::as_str), Some("99"));
        assert_eq!(res.values.get("0:A3").map(String::as_str), Some("b"));
        assert_eq!(res.values.get("0:A4").map(String::as_str), Some("safe"));
        assert_eq!(res.values.get("0:A5").map(String::as_str), Some("fallback"));
        assert_eq!(res.values.get("0:A6").map(String::as_str), Some("TRUE"));
        assert_eq!(res.values.get("0:A7").map(String::as_str), Some("TRUE"));
        assert_eq!(res.values.get("0:A8").map(String::as_str), Some("TRUE"));
        assert_eq!(res.values.get("0:B1").map(String::as_str), Some("-4"));
        assert_eq!(res.values.get("0:B2").map(String::as_str), Some("-3"));
        assert_eq!(res.values.get("0:B3").map(String::as_str), Some("3.15"));
        assert_eq!(res.values.get("0:B4").map(String::as_str), Some("3.14"));
        assert_eq!(res.values.get("0:B5").map(String::as_str), Some("-9"));
        assert_eq!(res.values.get("0:B6").map(String::as_str), Some("1"));
        assert_eq!(res.values.get("0:B7").map(String::as_str), Some("11"));
        assert_eq!(res.values.get("0:B8").map(String::as_str), Some("2.50"));
        assert_eq!(res.values.get("0:B9").map(String::as_str), Some("2.50"));
        assert_eq!(res.values.get("0:B10").map(String::as_str), Some("4.50"));
    }

    #[test]
    fn test_sumif_sumifs_countif_averageif_sumproduct() {
        let res = eval_single_sheet(vec![
            ("A1", "Apple", None),
            ("B1", "10", None),
            ("C1", "East", None),
            ("A2", "Apricot", None),
            ("B2", "25", None),
            ("C2", "West", None),
            ("A3", "Banana", None),
            ("B3", "15", None),
            ("C3", "East", None),
            ("A4", "Apple", None),
            ("B4", "30", None),
            ("C4", "East", None),
            ("A5", "", None),
            ("B5", "0", None),
            ("C5", "East", None),
            ("E1", "", Some(r#"SUMIF(A1:A5,"Ap*",B1:B5)"#)),
            ("E2", "", Some(r#"SUMIF(B1:B5,">12")"#)),
            ("E3", "", Some(r#"SUMIFS(B1:B5,A1:A5,"apple",C1:C5,"East")"#)),
            ("E4", "", Some(r#"COUNTIF(A1:A5,"<>")"#)),
            ("E5", "", Some(r#"COUNTIFS(A1:A5,"Ap*",C1:C5,"East")"#)),
            ("E6", "", Some(r#"AVERAGEIF(C1:C5,"East",B1:B5)"#)),
            ("E7", "", Some(r#"COUNTBLANK(A1:A5)"#)),
            ("E8", "", Some(r#"SUMPRODUCT(B1:B3,B1:B3)"#)),
            ("E9", "", Some(r#"MIN(B1:B4)"#)),
            ("E10", "", Some(r#"MAX(B1:B4)"#)),
        ]);
        assert_eq!(res.error_count, 0, "Errors: {:?}", res.errors);
        assert_eq!(res.values.get("0:E1").map(String::as_str), Some("65"));
        assert_eq!(res.values.get("0:E2").map(String::as_str), Some("70"));
        assert_eq!(res.values.get("0:E3").map(String::as_str), Some("40"));
        assert_eq!(res.values.get("0:E4").map(String::as_str), Some("4"));
        assert_eq!(res.values.get("0:E5").map(String::as_str), Some("2"));
        assert_eq!(res.values.get("0:E6").map(String::as_str), Some("13.75"));
        assert_eq!(res.values.get("0:E7").map(String::as_str), Some("1"));
        assert_eq!(res.values.get("0:E8").map(String::as_str), Some("950"));
        assert_eq!(res.values.get("0:E9").map(String::as_str), Some("10"));
        assert_eq!(res.values.get("0:E10").map(String::as_str), Some("30"));
    }

    #[test]
    fn test_vlookup_hlookup_index_match_xlookup() {
        let res = eval_single_sheet(vec![
            ("A1", "SKU-1", None),
            ("B1", "Widget", None),
            ("C1", "100", None),
            ("A2", "SKU-2", None),
            ("B2", "Gadget", None),
            ("C2", "250", None),
            ("A3", "SKU-3", None),
            ("B3", "Doohickey", None),
            ("C3", "500", None),
            // Descending scores for MATCH -1
            ("D1", "100", None),
            ("D2", "75", None),
            ("D3", "50", None),
            ("F1", "", Some(r#"VLOOKUP("sku-2",A1:C3,3,FALSE)"#)),
            ("F2", "", Some(r#"HLOOKUP("Widget",A1:C3,1,FALSE)"#)),
            ("F3", "", Some(r#"INDEX(B1:B3,MATCH("SKU-3",A1:A3,0))"#)),
            ("F4", "", Some(r#"MATCH(200,C1:C3,1)"#)),
            ("F5", "", Some(r#"MATCH(80,D1:D3,-1)"#)),
            ("F6", "", Some(r#"XLOOKUP("SKU-9",A1:A3,B1:B3,"Missing")"#)),
            ("F7", "", Some(r#"INDEX(A1:C3,2,2)"#)),
        ]);
        assert_eq!(res.error_count, 0, "Errors: {:?}", res.errors);
        assert_eq!(res.values.get("0:F1").map(String::as_str), Some("250"));
        assert_eq!(res.values.get("0:F2").map(String::as_str), Some("Widget"));
        assert_eq!(res.values.get("0:F3").map(String::as_str), Some("Doohickey"));
        assert_eq!(res.values.get("0:F4").map(String::as_str), Some("1"));
        assert_eq!(res.values.get("0:F5").map(String::as_str), Some("1"));
        assert_eq!(res.values.get("0:F6").map(String::as_str), Some("Missing"));
        assert_eq!(res.values.get("0:F7").map(String::as_str), Some("Gadget"));
    }

    #[test]
    fn test_dates_and_text_formatting() {
        let res = eval_single_sheet(vec![
            ("A1", "", Some("DATE(2026,12,31)")),
            ("A2", "", Some("YEAR(A1)")),
            ("A3", "", Some("MONTH(A1)")),
            ("A4", "", Some("DAY(A1)")),
            ("A5", "", Some(r#"TEXT(A1,"yyyy-mm-dd")"#)),
            ("A6", "", Some(r#"TEXT(A1,"dd/mm/yyyy")"#)),
            ("A7", "", Some(r##"TEXT(1234.5,"#,##0.00")"##)),
            ("A8", "", Some(r#"TEXT(0.256,"0%")"#)),
            ("A9", "", Some(r#"TEXT(42.7,"0")"#)),
            ("A10", "", Some(r#"TEXT(42.7,"0.00")"#)),
            ("A11", "", Some("ISNUMBER(TODAY())")),
            ("A12", "", Some("ISNUMBER(NOW())")),
        ]);
        assert_eq!(res.error_count, 0, "Errors: {:?}", res.errors);
        assert_eq!(res.values.get("0:A2").map(String::as_str), Some("2026"));
        assert_eq!(res.values.get("0:A3").map(String::as_str), Some("12"));
        assert_eq!(res.values.get("0:A4").map(String::as_str), Some("31"));
        assert_eq!(res.values.get("0:A5").map(String::as_str), Some("2026-12-31"));
        assert_eq!(res.values.get("0:A6").map(String::as_str), Some("31/12/2026"));
        assert_eq!(res.values.get("0:A7").map(String::as_str), Some("1,234.50"));
        assert_eq!(res.values.get("0:A8").map(String::as_str), Some("26%"));
        assert_eq!(res.values.get("0:A9").map(String::as_str), Some("43"));
        assert_eq!(res.values.get("0:A10").map(String::as_str), Some("42.70"));
        assert_eq!(res.values.get("0:A11").map(String::as_str), Some("TRUE"));
        assert_eq!(res.values.get("0:A12").map(String::as_str), Some("TRUE"));
    }

    #[test]
    fn test_error_propagation_info_funcs_and_circular_refs() {
        let res = eval_single_sheet(vec![
            // Circular reference A1 <-> A2
            ("A1", "", Some("A2+1")),
            ("A2", "", Some("A1+1")),
            // Error propagation
            ("B1", "", Some("1/0")),
            ("B2", "", Some("B1+5")),
            ("B3", "", Some("B1&\"x\"")),
            ("B4", "", Some("B1=\"\"")),
            ("B5", "", Some("NO_SUCH_FUNC(1)")),
            ("B6", "", Some("'Missing Sheet'!A1")),
            // Info functions & error guards
            ("C1", "", Some("ISERROR(B1)")),
            ("C2", "", Some("ISNA(#N/A)")),
            ("C3", "", Some("ISBLANK(Z99)")),
            ("C4", "", Some("ISNUMBER(123)")),
            ("C5", "", Some("ISTEXT(\"hi\")")),
            ("C6", "", Some("N(TRUE)+N(\"abc\")")),
            ("C7", "", Some("T(\"ok\")&T(123)")),
            ("C8", "", Some("IFERROR(A1,\"cycle_caught\")")),
        ]);
        assert_eq!(res.values.get("0:A1").map(String::as_str), Some("#CYCLE!"));
        assert_eq!(res.values.get("0:A2").map(String::as_str), Some("#CYCLE!"));
        assert_eq!(res.values.get("0:B1").map(String::as_str), Some("#DIV/0!"));
        assert_eq!(res.values.get("0:B2").map(String::as_str), Some("#DIV/0!"));
        assert_eq!(res.values.get("0:B3").map(String::as_str), Some("#DIV/0!"));
        assert_eq!(res.values.get("0:B4").map(String::as_str), Some("#DIV/0!"));
        assert_eq!(res.values.get("0:B5").map(String::as_str), Some("#NAME?"));
        assert_eq!(res.values.get("0:B6").map(String::as_str), Some("#REF!"));
        assert_eq!(res.error_count, 8);
        assert_eq!(res.errors.len(), 8);
        assert_eq!(res.values.get("0:C1").map(String::as_str), Some("TRUE"));
        assert_eq!(res.values.get("0:C2").map(String::as_str), Some("TRUE"));
        assert_eq!(res.values.get("0:C3").map(String::as_str), Some("TRUE"));
        assert_eq!(res.values.get("0:C4").map(String::as_str), Some("TRUE"));
        assert_eq!(res.values.get("0:C5").map(String::as_str), Some("TRUE"));
        assert_eq!(res.values.get("0:C6").map(String::as_str), Some("1"));
        assert_eq!(res.values.get("0:C7").map(String::as_str), Some("ok"));
        assert_eq!(
            res.values.get("0:C8").map(String::as_str),
            Some("cycle_caught")
        );
    }

    #[test]
    fn test_supported_functions_list() {
        let fns = supported_functions();
        assert!(fns.contains(&"TRIM"));
        assert!(fns.contains(&"AND"));
        assert!(fns.contains(&"VLOOKUP"));
        assert!(fns.contains(&"INDEX"));
        assert!(fns.contains(&"MATCH"));
        assert!(fns.contains(&"TEXT"));
        assert_eq!(get_gridcraft_meta().supported_functions, fns);
    }
}
