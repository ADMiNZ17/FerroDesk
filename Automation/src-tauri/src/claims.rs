//! FerroDesk Expense Claims & Deterministic `claim_form.pdf` Auto-Tally Engine.
//!
//! Features:
//! - Generates the A4 print-ready 6-sheet `Templete/Claim_Form_Template.xlsx`
//!   (`Claim Summary`, `Travel & Mileage`, `Travel & Mileage (Cont.)`, `Allowances & Lodging`,
//!    `Misc & Purchases`, `Company Setup`) with plain-English guide & zero formula bugs.
//! - Auto-duplicates `Travel & Mileage (Cont. N)` overflow pages when trips exceed 25/50/... rows
//!   and auto-hides empty continuation sheets on PDF export.
//! - Scans `<workspace_root>/Claims/*.pdf` (including `claim_form.pdf`) or accepts
//!   drag-and-drop PDF uploads.
//! - Extracts text from uncompressed AND `FlateDecode` zlib PDF streams (supporting
//!   PDF literal strings `(...)`, hex strings `<...>`, `Tj`/`TJ` operators, and UTF-16BE).
//! - Deterministically verifies integer-`sen` math (`travel + subsistence_lodging + entertainment + misc_stock - advance`).
//! - Flags mismatches (`MISMATCH_FLAGGED`) with exact RM difference instead of trusting blind totals.
//! - Archives submitted PDFs into `Database/claims_archive/` (7-year LHDN retention).
//! - On employer approval, automatically posts allowable outflow entries to `cashflow_entries`
//!   (LHDN Form B / TCC) and restocks any linked Warehouse inventory items.

use base64::Engine as _;
use chrono::{Datelike, Local};
use flate2::read::ZlibDecoder;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::excel::{sanitize_filename, xml_escape, xml_unescape};

pub const CLAIM_TEMPLATE_FILENAME: &str = "Claim_Form_Template.xlsx";

/* ============================================================================
   Public DTOs
   ============================================================================ */

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ExpenseClaimItemRecord {
    pub id: i64,
    pub claim_id: i64,
    pub line_order: i64,
    pub category: String,
    pub item_date: Option<String>,
    pub vendor_or_route: Option<String>,
    pub purpose: String,
    pub distance_km: Option<f64>,
    pub trip_multiplier: i64,
    pub rate_sen_per_km: i64,
    pub toll_sen: i64,
    pub parking_sen: i64,
    pub allowance_sen: i64,
    pub receipt_no: Option<String>,
    pub inventory_item_id: Option<i64>,
    pub restock_qty: f64,
    pub amount_sen: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ExpenseClaimRecord {
    pub id: i64,
    pub claim_no: String,
    pub claimant_name: String,
    pub staff_id_or_position: Option<String>,
    pub department: Option<String>,
    pub claim_period: String,
    pub submission_date: String,
    pub payout_bank: Option<String>,
    pub payout_account_no: Option<String>,
    pub travel_sen: i64,
    pub subsistence_lodging_sen: i64,
    pub entertainment_sen: i64,
    pub misc_stock_sen: i64,
    pub gross_total_sen: i64,
    pub advance_deduction_sen: i64,
    pub stated_net_sen: i64,
    pub computed_net_sen: i64,
    pub tally_status: String,
    pub tally_diff_sen: i64,
    pub tally_notes: Option<String>,
    pub status: String,
    pub source_pdf_path: Option<String>,
    pub xlsx_path: Option<String>,
    pub cashflow_synced: bool,
    pub approved_by: Option<String>,
    pub approved_at: Option<String>,
    pub notes: Option<String>,
    pub created_at: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ExpenseClaimDetail {
    pub claim: ExpenseClaimRecord,
    pub items: Vec<ExpenseClaimItemRecord>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct NewClaimItemInput {
    pub category: String,
    pub item_date: Option<String>,
    pub vendor_or_route: Option<String>,
    pub purpose: String,
    pub distance_km: Option<f64>,
    pub trip_multiplier: Option<i64>,
    pub rate_sen_per_km: Option<i64>,
    pub toll_sen: Option<i64>,
    pub parking_sen: Option<i64>,
    pub allowance_sen: Option<i64>,
    pub receipt_no: Option<String>,
    pub inventory_item_id: Option<i64>,
    pub restock_qty: Option<f64>,
    pub amount_sen: i64,
}

#[derive(Deserialize, Clone, Debug)]
pub struct CreateClaimInput {
    pub claim_no: Option<String>,
    pub claimant_name: String,
    pub staff_id_or_position: Option<String>,
    pub department: Option<String>,
    pub claim_period: String,
    pub submission_date: String,
    pub payout_bank: Option<String>,
    pub payout_account_no: Option<String>,
    pub advance_deduction_sen: i64,
    pub stated_net_sen: Option<i64>,
    pub notes: Option<String>,
    pub items: Vec<NewClaimItemInput>,
}

#[derive(Serialize, Clone, Debug)]
pub struct ClaimScanSummary {
    pub scanned_files: usize,
    pub newly_imported: usize,
    pub skipped_duplicates: usize,
    pub matched_count: usize,
    pub mismatched_count: usize,
    pub errors: Vec<String>,
    pub imported_claims: Vec<ExpenseClaimRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedClaimPdf {
    pub claim_no: Option<String>,
    pub claimant_name: String,
    pub staff_id_or_position: Option<String>,
    pub department: Option<String>,
    pub claim_period: String,
    pub submission_date: String,
    pub travel_sen: i64,
    pub subsistence_lodging_sen: i64,
    pub entertainment_sen: i64,
    pub misc_stock_sen: i64,
    pub advance_deduction_sen: i64,
    pub stated_net_sen: i64,
    pub raw_excerpt: String,
}

/* ============================================================================
   Sequence Helper & Lightweight Deterministic Signature Hash
   ============================================================================ */

pub fn next_claim_number(conn: &Connection) -> Result<String, String> {
    let doc_prefix: String = conn
        .query_row(
            "SELECT doc_prefix FROM company_profile WHERE id = 1",
            [],
            |r| r.get::<_, String>(0),
        )
        .ok()
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "COMP".to_string());

    let (prefix, last_num, zero_pad): (String, i64, i64) = conn
        .query_row(
            "SELECT prefix, last_number, zero_pad FROM app_sequences WHERE seq_key = 'CLM'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap_or_else(|_| (format!("CLM-{doc_prefix}-"), 0, 4));

    let effective_prefix = if prefix == "CLM-COMP-" && doc_prefix != "COMP" {
        format!("CLM-{doc_prefix}-")
    } else {
        prefix
    };

    let mut next_num = last_num + 1;
    loop {
        let candidate = format!("{effective_prefix}{:0width$}", next_num, width = zero_pad.max(1) as usize);
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM expense_claims WHERE claim_no = ?1",
                params![candidate],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists == 0 {
            conn.execute(
                "INSERT INTO app_sequences (seq_key, prefix, last_number, zero_pad)
                 VALUES ('CLM', ?1, ?2, ?3)
                 ON CONFLICT(seq_key) DO UPDATE SET prefix = excluded.prefix, last_number = excluded.last_number",
                params![effective_prefix, next_num, zero_pad],
            )
            .map_err(|e| format!("Failed to update CLM sequence: {e}"))?;
            return Ok(candidate);
        }
        next_num += 1;
    }
}

/// FNV-1a 64-bit content fingerprint (zero extra crate needed; deterministic across runs).
fn compute_bytes_fingerprint(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("fnv64:{hash:016x}:len:{}", bytes.len())
}

pub fn format_sen_rm(sen: i64) -> String {
    let sign = if sen < 0 { "-" } else { "" };
    let abs = sen.abs();
    format!("{sign}RM {}.{:02}", abs / 100, abs % 100)
}

/* ============================================================================
   Pure-Rust PDF Text Extractor (Uncompressed + FlateDecode + Literal/Hex/UTF-16)
   ============================================================================ */

fn find_subslice(haystack: &[u8], needle: &[u8], start: usize) -> Option<usize> {
    if needle.is_empty() || start >= haystack.len() || needle.len() > haystack.len() - start {
        return None;
    }
    haystack[start..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|pos| start + pos)
}

fn decode_pdf_literal(bytes: &[u8]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\\' && i + 1 < bytes.len() {
            i += 1;
            match bytes[i] {
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                b'b' => out.push('\u{0008}'),
                b'f' => out.push('\u{000C}'),
                b'(' | b')' | b'\\' => out.push(bytes[i] as char),
                b'\r' | b'\n' => {
                    if bytes[i] == b'\r' && i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                        i += 1;
                    }
                }
                c if (b'0'..=b'7').contains(&c) => {
                    let mut val = (c - b'0') as u8;
                    for _ in 0..2 {
                        if i + 1 < bytes.len() && (b'0'..=b'7').contains(&bytes[i + 1]) {
                            i += 1;
                            val = val.wrapping_mul(8).wrapping_add(bytes[i] - b'0');
                        } else {
                            break;
                        }
                    }
                    out.push(val as char);
                }
                other => out.push(other as char),
            }
        } else if (32..=126).contains(&b) || b == b'\t' {
            out.push(b as char);
        } else if b >= 0x80 {
            out.push(b as char);
        }
        i += 1;
    }
    out
}

fn decode_pdf_hex(bytes: &[u8]) -> String {
    let mut hex_digits = Vec::with_capacity(bytes.len());
    for &b in bytes {
        if b.is_ascii_hexdigit() {
            hex_digits.push(b);
        }
    }
    if hex_digits.len() % 2 == 1 {
        hex_digits.push(b'0');
    }
    let mut raw = Vec::with_capacity(hex_digits.len() / 2);
    for pair in hex_digits.chunks(2) {
        if let Ok(s) = std::str::from_utf8(pair) {
            if let Ok(v) = u8::from_str_radix(s, 16) {
                raw.push(v);
            }
        }
    }
    // Handle UTF-16BE BOM (0xFE 0xFF) commonly emitted by Excel/LibreOffice PDFs
    if raw.len() >= 2 && raw[0] == 0xFE && raw[1] == 0xFF {
        let mut u16s = Vec::with_capacity((raw.len() - 2) / 2);
        for chunk in raw[2..].chunks_exact(2) {
            u16s.push(u16::from_be_bytes([chunk[0], chunk[1]]));
        }
        return String::from_utf16_lossy(&u16s);
    }
    raw.iter()
        .filter_map(|&b| {
            if (32..=126).contains(&b) || b == b'\n' || b == b'\r' || b == b'\t' {
                Some(b as char)
            } else {
                None
            }
        })
        .collect()
}

fn extract_text_from_pdf_stream(stream: &[u8]) -> String {
    let mut out = String::new();
    let mut i = 0usize;
    let len = stream.len();
    let mut last_token_was_text = false;

    while i < len {
        // Check for TJ / Tj / T* / Td / TD newline cues outside strings
        if stream[i] == b'(' {
            // Literal string
            let start = i + 1;
            let mut depth = 1usize;
            i += 1;
            while i < len && depth > 0 {
                if stream[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if stream[i] == b'(' {
                    depth += 1;
                } else if stream[i] == b')' {
                    depth -= 1;
                }
                if depth > 0 {
                    i += 1;
                }
            }
            let decoded = decode_pdf_literal(&stream[start..i.min(len)]);
            if !decoded.is_empty() {
                if last_token_was_text && !out.ends_with(' ') && !out.ends_with('\n') {
                    out.push(' ');
                }
                out.push_str(&decoded);
                last_token_was_text = true;
            }
            i += 1;
            continue;
        }
        if stream[i] == b'<' && i + 1 < len && stream[i + 1] != b'<' {
            let start = i + 1;
            if let Some(end) = find_subslice(stream, b">", start) {
                let decoded = decode_pdf_hex(&stream[start..end]);
                if !decoded.is_empty() {
                    if last_token_was_text && !out.ends_with(' ') && !out.ends_with('\n') {
                        out.push(' ');
                    }
                    out.push_str(&decoded);
                    last_token_was_text = true;
                }
                i = end + 1;
                continue;
            }
        }
        if stream[i] == b'T' && i + 1 < len {
            let next = stream[i + 1];
            if matches!(next, b'*' | b'd' | b'D' | b'm') {
                if !out.ends_with('\n') {
                    out.push('\n');
                }
                last_token_was_text = false;
            } else if next == b'j' || next == b'J' {
                if !out.ends_with(' ') && !out.ends_with('\n') {
                    out.push(' ');
                }
                last_token_was_text = false;
            }
        }
        i += 1;
    }

    out
}

pub fn extract_text_from_pdf_bytes(pdf_bytes: &[u8]) -> String {
    let mut chunks = Vec::new();
    let mut cursor = 0usize;

    while let Some(stream_pos) = find_subslice(pdf_bytes, b"stream", cursor) {
        let dict_start = stream_pos.saturating_sub(512);
        let dict_slice = &pdf_bytes[dict_start..stream_pos];
        let dict_str = String::from_utf8_lossy(dict_slice);
        let is_flate = dict_str.contains("FlateDecode");

        let mut data_start = stream_pos + 6;
        if data_start < pdf_bytes.len() && pdf_bytes[data_start] == b'\r' {
            data_start += 1;
        }
        if data_start < pdf_bytes.len() && pdf_bytes[data_start] == b'\n' {
            data_start += 1;
        }

        let Some(endstream_pos) = find_subslice(pdf_bytes, b"endstream", data_start) else {
            break;
        };
        let mut data_end = endstream_pos;
        while data_end > data_start && matches!(pdf_bytes[data_end - 1], b'\r' | b'\n') {
            data_end -= 1;
        }

        let raw_stream = &pdf_bytes[data_start..data_end];
        let text = if is_flate {
            let mut decoder = ZlibDecoder::new(raw_stream);
            let mut inflated = Vec::new();
            if decoder.read_to_end(&mut inflated).is_ok() {
                extract_text_from_pdf_stream(&inflated)
            } else {
                String::new()
            }
        } else if raw_stream.windows(2).any(|w| w == b"BT" || w == b"Tj" || w == b"TJ") {
            extract_text_from_pdf_stream(raw_stream)
        } else {
            String::new()
        };

        if !text.trim().is_empty() {
            chunks.push(text);
        }
        cursor = endstream_pos + 9;
    }

    // Fallback for plain text-only / minimal test PDFs where operators aren't wrapped in stream
    if chunks.is_empty() {
        let fallback = extract_text_from_pdf_stream(pdf_bytes);
        if !fallback.trim().is_empty() {
            chunks.push(fallback);
        } else {
            chunks.push(String::from_utf8_lossy(pdf_bytes).to_string());
        }
    }

    chunks.join("\n")
}

/* ============================================================================
   Money & Field Extraction + Deterministic Tally Verification
   ============================================================================ */

fn parse_rm_amount_to_sen(s: &str) -> Option<i64> {
    let cleaned = s.replace(',', "");
    let mut best_dec: Option<i64> = None;
    let mut best_int: Option<i64> = None;
    let chars: Vec<char> = cleaned.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let is_neg = chars[i] == '-' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit();
        if chars[i].is_ascii_digit() || is_neg {
            let start = i;
            if is_neg {
                i += 1;
            }
            let mut seen_dot = false;
            let mut frac_digits = 0;
            while i < chars.len() {
                if chars[i].is_ascii_digit() {
                    if seen_dot {
                        frac_digits += 1;
                    }
                    i += 1;
                } else if chars[i] == '.' && !seen_dot {
                    seen_dot = true;
                    i += 1;
                } else {
                    break;
                }
            }
            let token: String = chars[start..i].iter().collect();
            if seen_dot && (1..=2).contains(&frac_digits) {
                if let Ok(val) = token.parse::<f64>() {
                    best_dec = Some((val * 100.0).round() as i64);
                }
            } else if !seen_dot {
                if let Ok(val) = token.parse::<i64>() {
                    if best_int.is_none() && val.abs() < 10_000_000 {
                        best_int = Some(val * 100);
                    }
                }
            }
        } else {
            i += 1;
        }
    }
    best_dec.or(best_int)
}

const META_STOP_LABELS: &[&str] = &[
    "CLAIM_NO",
    "SUBMISSION_DATE",
    "SUBMISSION DATE",
    "CLAIMANT:",
    "PERIOD:",
    "POSITION / STAFF ID",
    "POSITION:",
    "DEPARTMENT:",
    "DEPT:",
    "ADDRESS:",
    "PAYOUT BANK:",
    "ACCOUNT NO:",
];

const SUMMARY_STOP_LABELS: &[&str] = &[
    "TRAVEL_TOTAL",
    "SUBSISTENCE_TOTAL",
    "ENTERTAINMENT_TOTAL",
    "MISC_TOTAL",
    "GROSS_TOTAL",
    "LESS_ADVANCE",
    "NET_PAYABLE",
];

fn is_meta_label_line(line: &str) -> bool {
    let u = line.trim().to_uppercase();
    META_STOP_LABELS.iter().any(|l| u.starts_with(l))
}

fn is_summary_stop_line(line: &str) -> bool {
    let u = line.trim().to_uppercase();
    SUMMARY_STOP_LABELS.iter().any(|l| u.contains(l))
}

fn trim_at_next_meta_label(val: &str) -> &str {
    let upper = val.to_uppercase();
    let mut cut = val.len();
    for stop in META_STOP_LABELS {
        if let Some(pos) = upper.find(stop) {
            if pos > 0 && pos < cut {
                cut = pos;
            }
        }
    }
    val[..cut].trim()
}

fn extract_value_after_labels(text: &str, labels: &[&str]) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    for label in labels {
        let l_upper = label.to_uppercase();
        for (idx, line) in lines.iter().enumerate() {
            let upper = line.to_uppercase();
            if let Some(pos) = upper.find(&l_upper) {
                let after = line[pos + label.len()..]
                    .trim_start_matches(|c: char| c == ':' || c == '=' || c.is_whitespace());
                let trimmed = trim_at_next_meta_label(after);
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
                // Excel PDF exports often place each cell in its own text block (next non-empty line)
                for next_line in lines.iter().skip(idx + 1).take(2) {
                    let cand = next_line.trim();
                    if cand.is_empty() {
                        continue;
                    }
                    if is_meta_label_line(cand) {
                        break;
                    }
                    let cleaned = trim_at_next_meta_label(cand);
                    if !cleaned.is_empty() {
                        return Some(cleaned.to_string());
                    }
                }
            }
        }
    }
    None
}

fn parse_rm_decimal_to_sen(s: &str) -> Option<i64> {
    let cleaned = s.replace(',', "");
    let mut best_dec: Option<i64> = None;
    let chars: Vec<char> = cleaned.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let is_neg = chars[i] == '-' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit();
        if chars[i].is_ascii_digit() || is_neg {
            let start = i;
            if is_neg {
                i += 1;
            }
            let mut seen_dot = false;
            let mut frac_digits = 0;
            while i < chars.len() {
                if chars[i].is_ascii_digit() {
                    if seen_dot {
                        frac_digits += 1;
                    }
                    i += 1;
                } else if chars[i] == '.' && !seen_dot {
                    seen_dot = true;
                    i += 1;
                } else {
                    break;
                }
            }
            let token: String = chars[start..i].iter().collect();
            if seen_dot && (1..=2).contains(&frac_digits) {
                if let Ok(val) = token.parse::<f64>() {
                    best_dec = Some((val * 100.0).round() as i64);
                }
            }
        } else {
            i += 1;
        }
    }
    best_dec
}

fn normalize_claim_date(raw: &str) -> Option<String> {
    let tok = raw.split_whitespace().next()?.trim();
    // Already YYYY-MM-DD
    if tok.len() == 10 && tok.as_bytes()[4] == b'-' && tok.as_bytes()[7] == b'-' {
        let y = tok[0..4].parse::<u32>().ok()?;
        let m = tok[5..7].parse::<u32>().ok()?;
        let d = tok[8..10].parse::<u32>().ok()?;
        if (2000..=2100).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d) {
            return Some(format!("{y:04}-{m:02}-{d:02}"));
        }
    }
    // Excel locale slash dates: M/D/YYYY (US default) or D/M/YYYY when first part > 12
    let parts: Vec<&str> = tok.split('/').collect();
    if parts.len() == 3 {
        let a = parts[0].parse::<u32>().ok()?;
        let b = parts[1].parse::<u32>().ok()?;
        let y = parts[2].parse::<u32>().ok()?;
        if (2000..=2100).contains(&y) {
            let (m, d) = if a > 12 && (1..=12).contains(&b) {
                (b, a)
            } else {
                (a, b)
            };
            if (1..=12).contains(&m) && (1..=31).contains(&d) {
                return Some(format!("{y:04}-{m:02}-{d:02}"));
            }
        }
    }
    None
}

fn scan_claim_no_token(text: &str) -> Option<String> {
    for raw in text.split_whitespace() {
        let clean = raw.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-');
        if clean.len() >= 6
            && clean.starts_with("CLM-")
            && clean.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return Some(clean.to_string());
        }
    }
    None
}

fn extract_amount_for_labels(text: &str, labels: &[&str]) -> Option<i64> {
    let lines: Vec<&str> = text.lines().collect();
    for label in labels {
        let l_upper = label.to_uppercase();
        for (idx, line) in lines.iter().enumerate() {
            let upper = line.to_uppercase();
            if let Some(pos) = upper.find(&l_upper) {
                let after = &line[pos + label.len()..];
                // Pass 1: prefer explicit decimal RM amount (e.g. 427.60) on same line or next 1..=2 lines
                if let Some(sen) = parse_rm_decimal_to_sen(after) {
                    return Some(sen);
                }
                let mut seen_non_empty = 0usize;
                for next_line in lines.iter().skip(idx + 1) {
                    let cand = next_line.trim();
                    if cand.is_empty() {
                        continue;
                    }
                    if is_summary_stop_line(cand) {
                        break;
                    }
                    if let Some(sen) = parse_rm_decimal_to_sen(cand) {
                        return Some(sen);
                    }
                    seen_non_empty += 1;
                    if seen_non_empty >= 2 {
                        break;
                    }
                }
                // Pass 2: fallback to bare integer amount (e.g. "RM 200")
                if let Some(sen) = parse_rm_amount_to_sen(after) {
                    return Some(sen);
                }
                let mut seen_non_empty = 0usize;
                for next_line in lines.iter().skip(idx + 1) {
                    let cand = next_line.trim();
                    if cand.is_empty() {
                        continue;
                    }
                    if is_summary_stop_line(cand) {
                        break;
                    }
                    if let Some(sen) = parse_rm_amount_to_sen(cand) {
                        return Some(sen);
                    }
                    seen_non_empty += 1;
                    if seen_non_empty >= 2 {
                        break;
                    }
                }
            }
        }
    }
    None
}

pub fn parse_claim_pdf_text(text: &str, fallback_filename: &str) -> ParsedClaimPdf {
    let today = Local::now();
    let default_period = format!("{}-{:02}", today.year(), today.month());
    let default_date = today.format("%Y-%m-%d").to_string();

    let claim_no = extract_value_after_labels(text, &["CLAIM_NO", "CLAIM NO", "CLAIM REF"])
        .map(|s| s.split_whitespace().next().unwrap_or("").to_string())
        .filter(|s| s.starts_with("CLM-") && s.len() >= 6)
        .or_else(|| scan_claim_no_token(text));

    let claimant_name = extract_value_after_labels(text, &["CLAIMANT:", "CLAIMANT NAME", "NAME:"])
        .map(|s| {
            s.split("DATE")
                .next()
                .unwrap_or(&s)
                .trim()
                .trim_matches('*')
                .to_string()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            let stem = Path::new(fallback_filename)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Staff Claimant");
            stem.replace('_', " ").replace('-', " ")
        });

    let staff_id_or_position = extract_value_after_labels(
        text,
        &["POSITION / STAFF ID:", "POSITION:", "STAFF ID", "DESIGNATION"],
    );
    let department = extract_value_after_labels(text, &["DEPARTMENT:", "DEPT:"]);
    let claim_period = extract_value_after_labels(
        text,
        &["PERIOD:", "CLAIM MONTH", "FOR THE MONTH OF"],
    )
    .map(|s| s.trim_matches('*').trim().to_string())
    .filter(|s| !s.is_empty())
    .unwrap_or(default_period);

    let submission_date = extract_value_after_labels(text, &["SUBMISSION_DATE", "SUBMISSION DATE"])
        .and_then(|s| normalize_claim_date(&s))
        .unwrap_or(default_date);

    let travel_sen = extract_amount_for_labels(
        text,
        &["TRAVEL_TOTAL", "TRAVELLING CLAIM", "TRAVEL, MILEAGE", "TOTAL TRAVEL"],
    )
    .unwrap_or(0)
    .max(0);

    let subsistence_lodging_sen = extract_amount_for_labels(
        text,
        &["SUBSISTENCE_TOTAL", "SUBSISTENCE & LODGING", "SUBSISTENCE ALLOWANCE", "LODGING CLAIM"],
    )
    .unwrap_or(0)
    .max(0);

    let entertainment_sen = extract_amount_for_labels(
        text,
        &["ENTERTAINMENT_TOTAL", "CLIENT ENTERTAINMENT", "ENTERTAINMENT CLAIM"],
    )
    .unwrap_or(0)
    .max(0);

    let misc_stock_sen = extract_amount_for_labels(
        text,
        &["MISC_TOTAL", "MISC & STOCK", "MISC & PURCHASES", "MISCELLANEOUS CLAIM"],
    )
    .unwrap_or(0)
    .max(0);

    let advance_deduction_sen = extract_amount_for_labels(
        text,
        &["LESS_ADVANCE", "LESS: CASH ADVANCE", "LESS ADVANCE", "CASH ADVANCE"],
    )
    .unwrap_or(0)
    .abs();

    let computed_gross = travel_sen + subsistence_lodging_sen + entertainment_sen + misc_stock_sen;
    let computed_net = computed_gross - advance_deduction_sen;

    let stated_net_sen = extract_amount_for_labels(
        text,
        &[
            "NET_PAYABLE",
            "NET PAYABLE REIMBURSEMENT",
            "NET PAYABLE",
            "TOTAL CLAIM",
            "GRAND TOTAL",
            "TOTAL DUE",
        ],
    )
    .unwrap_or(computed_net);

    let excerpt: String = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(24)
        .collect::<Vec<_>>()
        .join("\n");

    ParsedClaimPdf {
        claim_no,
        claimant_name,
        staff_id_or_position,
        department,
        claim_period,
        submission_date,
        travel_sen,
        subsistence_lodging_sen,
        entertainment_sen,
        misc_stock_sen,
        advance_deduction_sen,
        stated_net_sen,
        raw_excerpt: excerpt,
    }
}

pub fn evaluate_claim_tally(
    travel_sen: i64,
    subsistence_lodging_sen: i64,
    entertainment_sen: i64,
    misc_stock_sen: i64,
    advance_deduction_sen: i64,
    stated_net_sen: i64,
) -> (i64, i64, String, i64, String) {
    let gross_sen = travel_sen + subsistence_lodging_sen + entertainment_sen + misc_stock_sen;
    let computed_net_sen = gross_sen - advance_deduction_sen;
    let diff_sen = stated_net_sen - computed_net_sen;

    if diff_sen == 0 {
        (
            gross_sen,
            computed_net_sen,
            "VERIFIED_MATCH".to_string(),
            0,
            format!(
                "Tally verified: categories sum to {} less advance {} = {}.",
                format_sen_rm(gross_sen),
                format_sen_rm(advance_deduction_sen),
                format_sen_rm(computed_net_sen)
            ),
        )
    } else {
        (
            gross_sen,
            computed_net_sen,
            "MISMATCH_FLAGGED".to_string(),
            diff_sen,
            format!(
                "Tally mismatch detected! Form states {} but categories minus advance compute to {} (diff: {}). Please verify PDF before approval.",
                format_sen_rm(stated_net_sen),
                format_sen_rm(computed_net_sen),
                format_sen_rm(diff_sen)
            ),
        )
    }
}

/* ============================================================================
   Database CRUD, PDF Scanning & Cashflow / LHDN TCC Sync
   ============================================================================ */

fn row_to_claim(r: &rusqlite::Row<'_>) -> rusqlite::Result<ExpenseClaimRecord> {
    Ok(ExpenseClaimRecord {
        id: r.get(0)?,
        claim_no: r.get(1)?,
        claimant_name: r.get(2)?,
        staff_id_or_position: r.get(3)?,
        department: r.get(4)?,
        claim_period: r.get(5)?,
        submission_date: r.get(6)?,
        payout_bank: r.get(7)?,
        payout_account_no: r.get(8)?,
        travel_sen: r.get(9)?,
        subsistence_lodging_sen: r.get(10)?,
        entertainment_sen: r.get(11)?,
        misc_stock_sen: r.get(12)?,
        gross_total_sen: r.get(13)?,
        advance_deduction_sen: r.get(14)?,
        stated_net_sen: r.get(15)?,
        computed_net_sen: r.get(16)?,
        tally_status: r.get(17)?,
        tally_diff_sen: r.get(18)?,
        tally_notes: r.get(19)?,
        status: r.get(20)?,
        source_pdf_path: r.get(21)?,
        xlsx_path: r.get(22)?,
        cashflow_synced: r.get::<_, i64>(23)? != 0,
        approved_by: r.get(24)?,
        approved_at: r.get(25)?,
        notes: r.get(26)?,
        created_at: r.get(27)?,
    })
}

const CLAIM_SELECT_SQL: &str = "SELECT
    id, claim_no, claimant_name, staff_id_or_position, department, claim_period,
    submission_date, payout_bank, payout_account_no, travel_sen, subsistence_lodging_sen,
    entertainment_sen, misc_stock_sen, gross_total_sen, advance_deduction_sen,
    stated_net_sen, computed_net_sen, tally_status, tally_diff_sen, tally_notes,
    status, source_pdf_path, xlsx_path, cashflow_synced, approved_by, approved_at,
    notes, created_at
    FROM expense_claims";

pub fn list_expense_claims(conn: &Connection) -> Result<Vec<ExpenseClaimRecord>, String> {
    let sql = format!("{CLAIM_SELECT_SQL} ORDER BY id DESC");
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("Failed to prepare claims list: {e}"))?;
    let rows = stmt
        .query_map([], row_to_claim)
        .map_err(|e| format!("Failed to query expense_claims: {e}"))?;
    Ok(rows.filter_map(Result::ok).collect())
}

pub fn get_expense_claim_detail(
    conn: &Connection,
    claim_id: i64,
) -> Result<ExpenseClaimDetail, String> {
    let sql = format!("{CLAIM_SELECT_SQL} WHERE id = ?1");
    let claim = conn
        .query_row(&sql, params![claim_id], row_to_claim)
        .map_err(|e| format!("Expense claim #{claim_id} not found: {e}"))?;

    let mut stmt = conn
        .prepare(
            "SELECT id, claim_id, line_order, category, item_date, vendor_or_route, purpose,
                    distance_km, trip_multiplier, rate_sen_per_km, toll_sen, parking_sen,
                    allowance_sen, receipt_no, inventory_item_id, restock_qty, amount_sen
             FROM expense_claim_items
             WHERE claim_id = ?1
             ORDER BY line_order ASC, id ASC",
        )
        .map_err(|e| format!("Failed to query claim items: {e}"))?;

    let items = stmt
        .query_map(params![claim_id], |r| {
            Ok(ExpenseClaimItemRecord {
                id: r.get(0)?,
                claim_id: r.get(1)?,
                line_order: r.get(2)?,
                category: r.get(3)?,
                item_date: r.get(4)?,
                vendor_or_route: r.get(5)?,
                purpose: r.get(6)?,
                distance_km: r.get(7)?,
                trip_multiplier: r.get(8)?,
                rate_sen_per_km: r.get(9)?,
                toll_sen: r.get(10)?,
                parking_sen: r.get(11)?,
                allowance_sen: r.get(12)?,
                receipt_no: r.get(13)?,
                inventory_item_id: r.get(14)?,
                restock_qty: r.get(15)?,
                amount_sen: r.get(16)?,
            })
        })
        .map_err(|e| format!("Failed to map claim items: {e}"))?
        .filter_map(Result::ok)
        .collect();

    Ok(ExpenseClaimDetail { claim, items })
}

pub fn ingest_pdf_bytes_into_db(
    ssm_root: &Path,
    conn: &Connection,
    filename: &str,
    pdf_bytes: &[u8],
) -> Result<Option<ExpenseClaimRecord>, String> {
    if pdf_bytes.len() < 4 || &pdf_bytes[..4] != b"%PDF" {
        return Err(format!("'{filename}' is not a valid PDF file (missing %PDF header)."));
    }

    let fingerprint = compute_bytes_fingerprint(pdf_bytes);
    let already_exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM expense_claims WHERE source_file_hash = ?1",
            params![fingerprint],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if already_exists > 0 {
        return Ok(None);
    }

    let extracted_text = extract_text_from_pdf_bytes(pdf_bytes);
    let parsed = parse_claim_pdf_text(&extracted_text, filename);

    let claim_no = match parsed.claim_no {
        Some(ref existing_no) => {
            let clash: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM expense_claims WHERE claim_no = ?1",
                    params![existing_no],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if clash == 0 {
                existing_no.clone()
            } else {
                next_claim_number(conn)?
            }
        }
        None => next_claim_number(conn)?,
    };

    let (gross_sen, computed_net_sen, tally_status, tally_diff_sen, tally_notes) =
        evaluate_claim_tally(
            parsed.travel_sen,
            parsed.subsistence_lodging_sen,
            parsed.entertainment_sen,
            parsed.misc_stock_sen,
            parsed.advance_deduction_sen,
            parsed.stated_net_sen,
        );

    let archive_dir = ssm_root.join("Database").join("claims_archive");
    fs::create_dir_all(&archive_dir)
        .map_err(|e| format!("Failed to create claims_archive directory: {e}"))?;
    let safe_name = sanitize_filename(
        Path::new(filename)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("claim_form"),
    );
    let archive_filename = format!("{}_{}.pdf", sanitize_filename(&claim_no), safe_name);
    let archive_path = archive_dir.join(&archive_filename);
    fs::write(&archive_path, pdf_bytes)
        .map_err(|e| format!("Failed to archive claim PDF: {e}"))?;
    let archive_rel = format!("Database/claims_archive/{archive_filename}");

    conn.execute(
        "INSERT INTO expense_claims (
            claim_no, claimant_name, staff_id_or_position, department, claim_period,
            submission_date, travel_sen, subsistence_lodging_sen, entertainment_sen,
            misc_stock_sen, gross_total_sen, advance_deduction_sen, stated_net_sen,
            computed_net_sen, tally_status, tally_diff_sen, tally_notes, status,
            source_pdf_path, source_file_hash, notes
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5,
            ?6, ?7, ?8, ?9,
            ?10, ?11, ?12, ?13,
            ?14, ?15, ?16, ?17, 'SUBMITTED',
            ?18, ?19, ?20
         )",
        params![
            claim_no,
            parsed.claimant_name,
            parsed.staff_id_or_position,
            parsed.department,
            parsed.claim_period,
            parsed.submission_date,
            parsed.travel_sen,
            parsed.subsistence_lodging_sen,
            parsed.entertainment_sen,
            parsed.misc_stock_sen,
            gross_sen,
            parsed.advance_deduction_sen,
            parsed.stated_net_sen,
            computed_net_sen,
            tally_status,
            tally_diff_sen,
            tally_notes,
            archive_rel,
            fingerprint,
            format!("Auto-imported from submitted PDF '{}'", filename),
        ],
    )
    .map_err(|e| format!("Failed to insert expense claim: {e}"))?;

    let claim_id = conn.last_insert_rowid();

    // Create category breakdown rows for crisp inspection
    let summary_rows = [
        ("TRAVEL", "Travel, Mileage, Toll & Parking", parsed.travel_sen),
        (
            "SUBSISTENCE_LODGING",
            "Outstation Subsistence & Lodging",
            parsed.subsistence_lodging_sen,
        ),
        (
            "ENTERTAINMENT",
            "Client Entertainment",
            parsed.entertainment_sen,
        ),
        (
            "MISC_STOCK",
            "Miscellaneous & Stock Purchases",
            parsed.misc_stock_sen,
        ),
    ];
    let mut order = 1i64;
    for (cat, purpose, amt) in summary_rows {
        if amt > 0 {
            conn.execute(
                "INSERT INTO expense_claim_items (claim_id, line_order, category, item_date, purpose, amount_sen)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![claim_id, order, cat, parsed.submission_date, purpose, amt],
            )
            .map_err(|e| format!("Failed to insert claim summary line: {e}"))?;
            order += 1;
        }
    }

    // Generate editable Claim XLSX and upsert into Document Filing Records (CLM)
    sync_claim_to_documents(conn, ssm_root, claim_id, true)?;

    Ok(Some(get_expense_claim_detail(conn, claim_id)?.claim))
}

pub fn scan_submitted_claim_pdfs(
    ssm_root: &Path,
    conn: &Connection,
) -> Result<ClaimScanSummary, String> {
    let claims_dir = ssm_root.join("Claims");
    fs::create_dir_all(&claims_dir)
        .map_err(|e| format!("Failed to create Claims folder: {e}"))?;

    let mut summary = ClaimScanSummary {
        scanned_files: 0,
        newly_imported: 0,
        skipped_duplicates: 0,
        matched_count: 0,
        mismatched_count: 0,
        errors: Vec::new(),
        imported_claims: Vec::new(),
    };

    let entries = fs::read_dir(&claims_dir)
        .map_err(|e| format!("Failed to read Claims folder: {e}"))?;
    let mut seen_hashes = HashSet::new();

    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_pdf = path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.eq_ignore_ascii_case("pdf"))
            .unwrap_or(false);
        if !is_pdf {
            continue;
        }

        summary.scanned_files += 1;
        let filename = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("claim_form.pdf")
            .to_string();

        match fs::read(&path) {
            Ok(bytes) => {
                let fp = compute_bytes_fingerprint(&bytes);
                if !seen_hashes.insert(fp) {
                    summary.skipped_duplicates += 1;
                    continue;
                }
                match ingest_pdf_bytes_into_db(ssm_root, conn, &filename, &bytes) {
                    Ok(Some(rec)) => {
                        summary.newly_imported += 1;
                        if rec.tally_status == "VERIFIED_MATCH" {
                            summary.matched_count += 1;
                        } else {
                            summary.mismatched_count += 1;
                        }
                        summary.imported_claims.push(rec);
                    }
                    Ok(None) => summary.skipped_duplicates += 1,
                    Err(err) => summary.errors.push(err),
                }
            }
            Err(e) => summary
                .errors
                .push(format!("Failed to read '{filename}': {e}")),
        }
    }

    Ok(summary)
}

pub fn submit_claim_pdf_bytes(
    ssm_root: &Path,
    conn: &Connection,
    filename: &str,
    base64_bytes: &str,
) -> Result<ExpenseClaimDetail, String> {
    let clean_b64 = base64_bytes
        .split_once(',')
        .map(|(_, rest)| rest)
        .unwrap_or(base64_bytes)
        .trim();
    let pdf_bytes = base64::engine::general_purpose::STANDARD
        .decode(clean_b64)
        .map_err(|e| format!("Invalid base64 PDF payload: {e}"))?;

    if pdf_bytes.len() < 4 || &pdf_bytes[..4] != b"%PDF" {
        return Err("Uploaded file is not a valid PDF document (missing %PDF header).".to_string());
    }

    let claims_dir = ssm_root.join("Claims");
    fs::create_dir_all(&claims_dir)
        .map_err(|e| format!("Failed to create Claims directory: {e}"))?;
    let safe_file = format!(
        "{}.pdf",
        sanitize_filename(
            Path::new(filename)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("claim_form")
        )
    );
    let drop_path = claims_dir.join(&safe_file);
    fs::write(&drop_path, &pdf_bytes)
        .map_err(|e| format!("Failed to save uploaded PDF to Claims/: {e}"))?;

    match ingest_pdf_bytes_into_db(ssm_root, conn, &safe_file, &pdf_bytes)? {
        Some(rec) => get_expense_claim_detail(conn, rec.id),
        None => {
            // Already imported earlier — return existing record matching fingerprint
            let fp = compute_bytes_fingerprint(&pdf_bytes);
            let existing_id: i64 = conn
                .query_row(
                    "SELECT id FROM expense_claims WHERE source_file_hash = ?1 ORDER BY id DESC LIMIT 1",
                    params![fp],
                    |r| r.get(0),
                )
                .map_err(|e| format!("Duplicate PDF detected, but failed to look up existing claim: {e}"))?;
            get_expense_claim_detail(conn, existing_id)
        }
    }
}

pub fn create_expense_claim(
    conn: &Connection,
    input: &CreateClaimInput,
) -> Result<ExpenseClaimDetail, String> {
    let claimant = input.claimant_name.trim();
    if claimant.is_empty() {
        return Err("Claimant name is required.".to_string());
    }
    let claim_no = match input.claim_no.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(custom) => custom.to_string(),
        None => next_claim_number(conn)?,
    };

    let mut travel_sen = 0i64;
    let mut sub_lodg_sen = 0i64;
    let mut ent_sen = 0i64;
    let mut misc_sen = 0i64;

    for item in &input.items {
        let has_travel_components = item.distance_km.unwrap_or(0.0) > 0.0
            || item.toll_sen.unwrap_or(0) > 0
            || item.parking_sen.unwrap_or(0) > 0
            || item.allowance_sen.unwrap_or(0) > 0;
        let amt = if item.category == "TRAVEL" && has_travel_components && item.amount_sen == 0 {
            let km = item.distance_km.unwrap_or(0.0).max(0.0);
            let mult = item.trip_multiplier.unwrap_or(1).max(1) as f64;
            let rate = item.rate_sen_per_km.unwrap_or(60).max(0) as f64;
            let mileage_sen = (km * mult * rate).round() as i64;
            mileage_sen
                + item.toll_sen.unwrap_or(0).max(0)
                + item.parking_sen.unwrap_or(0).max(0)
                + item.allowance_sen.unwrap_or(0).max(0)
        } else {
            item.amount_sen.max(0)
        };

        match item.category.as_str() {
            "TRAVEL" => travel_sen += amt,
            "SUBSISTENCE_LODGING" => sub_lodg_sen += amt,
            "ENTERTAINMENT" => ent_sen += amt,
            _ => misc_sen += amt,
        }
    }

    let computed_gross = travel_sen + sub_lodg_sen + ent_sen + misc_sen;
    let computed_net = computed_gross - input.advance_deduction_sen.max(0);
    let stated_net = input.stated_net_sen.unwrap_or(computed_net);

    let (gross_sen, net_sen, tally_status, diff_sen, tally_notes) = evaluate_claim_tally(
        travel_sen,
        sub_lodg_sen,
        ent_sen,
        misc_sen,
        input.advance_deduction_sen.max(0),
        stated_net,
    );

    conn.execute(
        "INSERT INTO expense_claims (
            claim_no, claimant_name, staff_id_or_position, department, claim_period,
            submission_date, payout_bank, payout_account_no, travel_sen,
            subsistence_lodging_sen, entertainment_sen, misc_stock_sen, gross_total_sen,
            advance_deduction_sen, stated_net_sen, computed_net_sen, tally_status,
            tally_diff_sen, tally_notes, status, notes
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5,
            ?6, ?7, ?8, ?9,
            ?10, ?11, ?12, ?13,
            ?14, ?15, ?16, ?17,
            ?18, ?19, 'SUBMITTED', ?20
         )",
        params![
            claim_no,
            claimant,
            input.staff_id_or_position,
            input.department,
            input.claim_period,
            input.submission_date,
            input.payout_bank,
            input.payout_account_no,
            travel_sen,
            sub_lodg_sen,
            ent_sen,
            misc_sen,
            gross_sen,
            input.advance_deduction_sen.max(0),
            stated_net,
            net_sen,
            tally_status,
            diff_sen,
            tally_notes,
            input.notes,
        ],
    )
    .map_err(|e| format!("Failed to create expense claim: {e}"))?;

    let claim_id = conn.last_insert_rowid();
    for (idx, item) in input.items.iter().enumerate() {
        let has_travel_components = item.distance_km.unwrap_or(0.0) > 0.0
            || item.toll_sen.unwrap_or(0) > 0
            || item.parking_sen.unwrap_or(0) > 0
            || item.allowance_sen.unwrap_or(0) > 0;
        let rate_sen = item.rate_sen_per_km.unwrap_or(60).max(0);
        let amt = if item.category == "TRAVEL" && has_travel_components && item.amount_sen == 0 {
            let km = item.distance_km.unwrap_or(0.0).max(0.0);
            let mult = item.trip_multiplier.unwrap_or(1).max(1) as f64;
            let rate = rate_sen as f64;
            (km * mult * rate).round() as i64
                + item.toll_sen.unwrap_or(0).max(0)
                + item.parking_sen.unwrap_or(0).max(0)
                + item.allowance_sen.unwrap_or(0).max(0)
        } else {
            item.amount_sen.max(0)
        };
        conn.execute(
            "INSERT INTO expense_claim_items (
                claim_id, line_order, category, item_date, vendor_or_route, purpose,
                distance_km, trip_multiplier, rate_sen_per_km, toll_sen, parking_sen,
                allowance_sen, receipt_no, inventory_item_id, restock_qty, amount_sen
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6,
                ?7, ?8, ?9, ?10, ?11,
                ?12, ?13, ?14, ?15, ?16
             )",
            params![
                claim_id,
                (idx + 1) as i64,
                item.category,
                item.item_date,
                item.vendor_or_route,
                item.purpose,
                item.distance_km,
                item.trip_multiplier.unwrap_or(1).max(1),
                rate_sen,
                item.toll_sen.unwrap_or(0).max(0),
                item.parking_sen.unwrap_or(0).max(0),
                item.allowance_sen.unwrap_or(0).max(0),
                item.receipt_no,
                item.inventory_item_id,
                item.restock_qty.unwrap_or(0.0),
                amt,
            ],
        )
        .map_err(|e| format!("Failed to insert claim line item: {e}"))?;
    }

    get_expense_claim_detail(conn, claim_id)
}

/// Approves a claim, posts allowable outflow entries into `cashflow_entries` (for Malaysia LHDN
/// Form B & TCC compliance), and restocks any linked Warehouse items.
pub fn approve_and_reimburse_claim(
    conn: &Connection,
    claim_id: i64,
    approved_by: &str,
    payment_method: &str,
    bank_reference: Option<&str>,
) -> Result<ExpenseClaimDetail, String> {
    let detail = get_expense_claim_detail(conn, claim_id)?;
    let claim = detail.claim;

    let now_str = Local::now().format("%Y-%m-%d").to_string();
    let tax_year = now_str[..4].parse::<i64>().unwrap_or(Local::now().year() as i64);

    if !claim.cashflow_synced {
        let mut postings = Vec::new();
        if claim.travel_sen > 0 {
            postings.push(("EXP_TRANSPORT", "Travel & Mileage Claim", claim.travel_sen));
        }
        if claim.subsistence_lodging_sen > 0 {
            postings.push((
                "EXP_TRANSPORT",
                "Outstation Subsistence & Lodging Claim",
                claim.subsistence_lodging_sen,
            ));
        }
        if claim.entertainment_sen > 0 {
            postings.push((
                "EXP_MARKETING",
                "Client Entertainment Claim",
                claim.entertainment_sen,
            ));
        }
        if claim.misc_stock_sen > 0 {
            postings.push(("EXP_COGS", "Misc & Stock Purchase Claim", claim.misc_stock_sen));
        }

        for (cat_code, label, amt_sen) in postings {
            let desc = format!("{} — {} ({})", claim.claim_no, label, claim.claimant_name);
            conn.execute(
                "INSERT INTO cashflow_entries (
                    entry_date, tax_year, flow_type, tax_category_code, description,
                    amount_sen, payment_method, bank_reference, receipt_path, is_reconciled, notes
                 ) VALUES (?1, ?2, 'OUTFLOW', ?3, ?4, ?5, ?6, ?7, ?8, 1, ?9)",
                params![
                    now_str,
                    tax_year,
                    cat_code,
                    desc,
                    amt_sen,
                    payment_method,
                    bank_reference,
                    claim.source_pdf_path,
                    format!("Auto-posted from approved Expense Claim {}", claim.claim_no),
                ],
            )
            .map_err(|e| format!("Failed to post claim cashflow entry: {e}"))?;
        }

        // Restock any linked Warehouse items from MISC_STOCK claim items
        for item in &detail.items {
            if let Some(inv_id) = item.inventory_item_id {
                if item.restock_qty > 0.0 {
                    let cur_qty: f64 = conn
                        .query_row(
                            "SELECT quantity FROM inventory_items WHERE id = ?1",
                            params![inv_id],
                            |r| r.get(0),
                        )
                        .unwrap_or(0.0);
                    let new_qty = cur_qty + item.restock_qty;
                    conn.execute(
                        "UPDATE inventory_items SET quantity = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
                        params![new_qty, inv_id],
                    )
                    .map_err(|e| format!("Failed to restock warehouse item #{inv_id}: {e}"))?;
                    let unit_cost = if item.restock_qty > 0.0 {
                        (item.amount_sen as f64 / item.restock_qty).round() as i64
                    } else {
                        0
                    };
                    conn.execute(
                        "INSERT INTO inventory_movements (
                            item_id, movement_type, qty_delta, balance_after, unit_cost_sen,
                            reference_label, claim_id, notes
                         ) VALUES (?1, 'CLAIM_RESTOCK', ?2, ?3, ?4, ?5, ?6, ?7)",
                        params![
                            inv_id,
                            item.restock_qty,
                            new_qty,
                            unit_cost,
                            claim.claim_no,
                            claim.id,
                            format!("Restocked via approved claim {}", claim.claim_no),
                        ],
                    )
                    .map_err(|e| format!("Failed to record warehouse claim restock: {e}"))?;
                }
            }
        }
    }

    conn.execute(
        "UPDATE expense_claims
         SET status = 'APPROVED',
             cashflow_synced = 1,
             approved_by = ?1,
             approved_at = ?2,
             updated_at = CURRENT_TIMESTAMP
         WHERE id = ?3",
        params![approved_by, now_str, claim_id],
    )
    .map_err(|e| format!("Failed to approve claim #{claim_id}: {e}"))?;

    let updated = get_expense_claim_detail(conn, claim_id)?;
    let _ = upsert_claim_document(conn, &updated.claim);
    Ok(updated)
}

pub fn delete_expense_claim(conn: &Connection, claim_id: i64) -> Result<(), String> {
    let claim_no: Option<String> = conn
        .query_row(
            "SELECT claim_no FROM expense_claims WHERE id = ?1",
            params![claim_id],
            |r| r.get(0),
        )
        .ok();

    conn.execute("DELETE FROM expense_claims WHERE id = ?1", params![claim_id])
        .map_err(|e| format!("Failed to delete expense claim #{claim_id}: {e}"))?;

    if let Some(ref no) = claim_no {
        if conn
            .execute(
                "DELETE FROM documents WHERE doc_type = 'CLM' AND LOWER(doc_no) = LOWER(?1)",
                params![no],
            )
            .is_err()
        {
            let _ = conn.execute(
                "UPDATE documents SET status = 'Rejected', updated_at = CURRENT_TIMESTAMP
                 WHERE doc_type = 'CLM' AND LOWER(doc_no) = LOWER(?1)",
                params![no],
            );
        }
    }
    Ok(())
}

/// Maps an `expense_claims.status` value to its Document Filing Records (`documents.status`) label.
pub fn claim_status_to_doc_status(status: &str) -> &'static str {
    match status.trim().to_ascii_uppercase().as_str() {
        "APPROVED" | "REIMBURSED" | "PAID" => "Approved",
        "REJECTED" => "Rejected",
        _ => "Submitted",
    }
}

/// Upserts a `documents` row (`doc_type = 'CLM'`, unique by `doc_no`) for the given expense claim.
/// Idempotent: preserves any existing exported `pdf_path` if the claim's `source_pdf_path` is empty.
pub fn upsert_claim_document(
    conn: &Connection,
    claim: &ExpenseClaimRecord,
) -> Result<i64, String> {
    let doc_status = claim_status_to_doc_status(&claim.status);
    let summary = format!(
        "Expense Claim — {} ({})",
        claim.claimant_name.trim(),
        claim.claim_period.trim()
    );
    let ref_no = if claim.claim_period.trim().is_empty() {
        None
    } else {
        Some(claim.claim_period.trim().to_string())
    };
    let notes = claim.notes.as_deref().or(claim.tally_notes.as_deref());

    conn.execute(
        "INSERT INTO documents (
            doc_type, doc_no, contact_id, reference_no, issue_date,
            project_summary, subtotal_sen, discount_sen, total_sen,
            status, xlsx_path, pdf_path, notes
         ) VALUES (
            'CLM', ?1, NULL, ?2, ?3,
            ?4, ?5, ?6, ?7,
            ?8, ?9, ?10, ?11
         )
         ON CONFLICT(doc_no) DO UPDATE SET
            doc_type = 'CLM',
            reference_no = excluded.reference_no,
            issue_date = excluded.issue_date,
            project_summary = excluded.project_summary,
            subtotal_sen = excluded.subtotal_sen,
            discount_sen = excluded.discount_sen,
            total_sen = excluded.total_sen,
            status = excluded.status,
            xlsx_path = COALESCE(NULLIF(excluded.xlsx_path, ''), documents.xlsx_path),
            pdf_path = COALESCE(NULLIF(documents.pdf_path, ''), excluded.pdf_path),
            notes = COALESCE(excluded.notes, documents.notes),
            updated_at = CURRENT_TIMESTAMP",
        params![
            claim.claim_no,
            ref_no,
            claim.submission_date,
            summary,
            claim.gross_total_sen,
            claim.advance_deduction_sen,
            claim.computed_net_sen,
            doc_status,
            claim.xlsx_path,
            claim.source_pdf_path,
            notes,
        ],
    )
    .map_err(|e| format!("Failed to upsert CLM document for {}: {e}", claim.claim_no))?;

    conn.query_row(
        "SELECT id FROM documents WHERE doc_no = ?1",
        params![claim.claim_no],
        |r| r.get(0),
    )
    .map_err(|e| format!("Failed to fetch upserted CLM document id for {}: {e}", claim.claim_no))
}

/// Two-way status sync when a `CLM` row's status is changed in Document Filing Records (`FilingsView`).
/// - `"Approved"` -> invokes `approve_and_reimburse_claim` (posts cashflow/TCC & restocks inventory)
/// - `"Rejected"` -> sets `expense_claims.status = 'REJECTED'`
/// - `"Submitted"` -> sets `expense_claims.status = 'SUBMITTED'`
/// Returns an optional user-facing summary message (non-`CLM` docs return `Ok(None)`).
pub fn sync_document_status_to_claim(
    conn: &Connection,
    document_id: i64,
    new_doc_status: &str,
    approved_by: &str,
) -> Result<Option<String>, String> {
    let row: Option<(String, String)> = conn
        .query_row(
            "SELECT doc_type, doc_no FROM documents WHERE id = ?1",
            params![document_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok();
    let Some((doc_type, doc_no)) = row else {
        return Ok(None);
    };
    if doc_type != "CLM" {
        return Ok(None);
    }

    let claim_id: Option<i64> = conn
        .query_row(
            "SELECT id FROM expense_claims WHERE LOWER(claim_no) = LOWER(?1) LIMIT 1",
            params![doc_no],
            |r| r.get(0),
        )
        .ok();
    let Some(claim_id) = claim_id else {
        return Ok(None);
    };

    let normalized = new_doc_status.trim();
    if normalized.eq_ignore_ascii_case("Approved") {
        let approver = if approved_by.trim().is_empty() {
            "Employer Admin"
        } else {
            approved_by.trim()
        };
        let detail = approve_and_reimburse_claim(
            conn,
            claim_id,
            approver,
            "BANK_TRANSFER",
            None,
        )?;
        Ok(Some(format!(
            "Approved {} & synced reimbursement to Cashflow / LHDN TCC",
            detail.claim.claim_no
        )))
    } else if normalized.eq_ignore_ascii_case("Rejected") {
        conn.execute(
            "UPDATE expense_claims SET status = 'REJECTED', updated_at = CURRENT_TIMESTAMP WHERE id = ?1",
            params![claim_id],
        )
        .map_err(|e| format!("Failed to mark claim #{claim_id} rejected: {e}"))?;
        Ok(Some(format!("Marked expense claim {doc_no} as REJECTED")))
    } else {
        conn.execute(
            "UPDATE expense_claims SET status = 'SUBMITTED', updated_at = CURRENT_TIMESTAMP WHERE id = ?1",
            params![claim_id],
        )
        .map_err(|e| format!("Failed to set claim #{claim_id} submitted: {e}"))?;
        Ok(None)
    }
}

/// Ensures a claim has an editable `.xlsx` workbook (regenerating only if missing or forced)
/// and upserts its corresponding `CLM` row into `documents`.
pub fn sync_claim_to_documents(
    conn: &Connection,
    ssm_root: &Path,
    claim_id: i64,
    force_regen_xlsx: bool,
) -> Result<i64, String> {
    let mut claim = get_expense_claim_detail(conn, claim_id)?.claim;
    let xlsx_exists = claim
        .xlsx_path
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|rel| ssm_root.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR)).is_file())
        .unwrap_or(false);

    if force_regen_xlsx || !xlsx_exists {
        generate_claim_xlsx(conn, ssm_root, claim_id)?;
        claim = get_expense_claim_detail(conn, claim_id)?.claim;
    }

    upsert_claim_document(conn, &claim)
}

/// Backfills all existing `expense_claims` into `documents` (`doc_type = 'CLM'`),
/// generating `Claims/<claim_no>_Claim.xlsx` only when missing on disk.
pub fn sync_all_claims_to_documents(
    conn: &Connection,
    ssm_root: &Path,
) -> Result<usize, String> {
    let mut stmt = conn
        .prepare("SELECT id FROM expense_claims ORDER BY id ASC")
        .map_err(|e| format!("Failed to list expense_claims for sync: {e}"))?;
    let ids: Vec<i64> = stmt
        .query_map([], |r| r.get(0))
        .map_err(|e| format!("Failed to query expense_claims ids: {e}"))?
        .filter_map(Result::ok)
        .collect();

    let mut synced = 0usize;
    for id in ids {
        sync_claim_to_documents(conn, ssm_root, id, false)?;
        synced += 1;
    }
    Ok(synced)
}

/* ============================================================================
   A4 Print-Ready 6-Sheet Claim_Form_Template.xlsx Generator (Zero PII, Zero Formula Bugs)
   ============================================================================ */

pub const SHEET_SUMMARY: &str = "Claim Summary";
pub const SHEET_TRAVEL: &str = "Travel & Mileage";
pub const SHEET_TRAVEL_CONT: &str = "Travel & Mileage (Cont.)";
pub const SHEET_ALLOW: &str = "Allowances & Lodging";
pub const SHEET_MISC: &str = "Misc & Purchases";
pub const SHEET_SETUP: &str = "Company Setup";

/// Itemised trips per Travel & Mileage page (rows 10..34).
pub const TRAVEL_ROWS_PER_PAGE: usize = 25;
const TRAVEL_FIRST_ROW: u32 = 10;
const TRAVEL_LAST_ROW: u32 = 34;
const TRAVEL_TOTAL_ROW: u32 = 35;
/// Claim Summary cell holding the (all-pages) Travel total.
const SUMMARY_TRAVEL_CELL: &str = "E16";

// ---- cellXfs indices (see `build_styles_xml`) ----
const S_TITLE: usize = 1;
const S_HEADER: usize = 2;
const S_SUBHDR: usize = 3;
const S_TEXT: usize = 4;
const S_TEXT_Z: usize = 5;
const S_CENTER: usize = 6;
const S_CENTER_Z: usize = 7;
const S_MONEY: usize = 8;
const S_MONEY_Z: usize = 9;
const S_NUM2: usize = 10;
const S_NUM2_Z: usize = 11;
const S_TOTAL_LBL: usize = 12;
const S_TOTAL_MONEY: usize = 13;
const S_GUIDE: usize = 14;
const S_LOGO: usize = 15;
const S_LABEL: usize = 16;
const S_VALUE: usize = 17;
const S_CO_NAME: usize = 18;
const S_CO_TEXT: usize = 19;
const S_SIG: usize = 20;
const S_SIG_LINE: usize = 21;
const S_DECL: usize = 22;
const S_BAR: usize = 23;
const S_MONEY_INPUT: usize = 24;
const S_TOTAL_TXT: usize = 25;
const S_DATE: usize = 26;
const S_DATE_Z: usize = 27;
const S_VALUE_DATE: usize = 28;
const S_LABEL_L: usize = 29;
const S_LABEL_R: usize = 30;

/// Escapes XML element body text (`<f>`, `<t>`, `<v>`) without turning quotes into `&apos;`/`&quot;`.
fn xml_text_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

fn col_letters(mut n: u32) -> String {
    let mut out = Vec::new();
    while n > 0 {
        let rem = ((n - 1) % 26) as u8;
        out.push((b'A' + rem) as char);
        n = (n - 1) / 26;
    }
    out.iter().rev().collect()
}

fn cell_ref(col: u32, row: u32) -> String {
    format!("{}{}", col_letters(col), row)
}

fn fmt_num(v: f64) -> String {
    let s = format!("{:.4}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    if s.is_empty() || s == "-" {
        "0".to_string()
    } else {
        s
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Minimal in-memory worksheet builder (cells keyed by `(row, col)` so output is always ordered).
struct SheetBuilder {
    cells: BTreeMap<(u32, u32), String>,
    heights: BTreeMap<u32, f64>,
    merges: Vec<String>,
}

impl SheetBuilder {
    fn new() -> Self {
        Self {
            cells: BTreeMap::new(),
            heights: BTreeMap::new(),
            merges: Vec::new(),
        }
    }

    fn text(&mut self, col: u32, row: u32, style: usize, val: &str) {
        let r = cell_ref(col, row);
        let xml = if val.is_empty() {
            format!("<c r=\"{r}\" s=\"{style}\"/>")
        } else {
            format!(
                "<c r=\"{r}\" s=\"{style}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                xml_text_escape(val)
            )
        };
        self.cells.insert((row, col), xml);
    }

    fn blank(&mut self, col: u32, row: u32, style: usize) {
        let r = cell_ref(col, row);
        self.cells
            .insert((row, col), format!("<c r=\"{r}\" s=\"{style}\"/>"));
    }

    fn num(&mut self, col: u32, row: u32, style: usize, val: &str) {
        let r = cell_ref(col, row);
        self.cells
            .insert((row, col), format!("<c r=\"{r}\" s=\"{style}\"><v>{val}</v></c>"));
    }

    fn fnum(&mut self, col: u32, row: u32, style: usize, formula: &str, cached: &str) {
        let r = cell_ref(col, row);
        self.cells.insert(
            (row, col),
            format!(
                "<c r=\"{r}\" s=\"{style}\"><f>{}</f><v>{cached}</v></c>",
                xml_text_escape(formula)
            ),
        );
    }

    fn fstr(&mut self, col: u32, row: u32, style: usize, formula: &str, cached: &str) {
        let r = cell_ref(col, row);
        self.cells.insert(
            (row, col),
            format!(
                "<c r=\"{r}\" s=\"{style}\" t=\"str\"><f>{}</f><v>{}</v></c>",
                xml_text_escape(formula),
                xml_text_escape(cached)
            ),
        );
    }

    fn height(&mut self, row: u32, ht: f64) {
        self.heights.insert(row, ht);
    }

    /// Styles every cell of the range (so borders/fills render across merged areas) and
    /// registers the merge. Optional text goes in the top-left cell.
    fn merge(&mut self, c1: u32, r1: u32, c2: u32, r2: u32, style: usize, text: Option<&str>) {
        for r in r1..=r2 {
            for c in c1..=c2 {
                self.blank(c, r, style);
            }
        }
        if let Some(t) = text {
            self.text(c1, r1, style, t);
        }
        if c1 != c2 || r1 != r2 {
            self.merges
                .push(format!("{}:{}", cell_ref(c1, r1), cell_ref(c2, r2)));
        }
    }

    fn rows_xml(&self) -> String {
        let mut rows: BTreeMap<u32, String> = BTreeMap::new();
        for ((r, _c), xml) in &self.cells {
            rows.entry(*r).or_default().push_str(xml);
        }
        for r in self.heights.keys() {
            rows.entry(*r).or_default();
        }
        let mut out = String::new();
        for (r, cells) in rows {
            match self.heights.get(&r) {
                Some(h) => out.push_str(&format!(
                    "<row r=\"{r}\" ht=\"{}\" customHeight=\"1\">{cells}</row>",
                    fmt_num(*h)
                )),
                None => out.push_str(&format!("<row r=\"{r}\">{cells}</row>")),
            }
        }
        out
    }
}

struct SheetOpts<'a> {
    tab_rgb: &'a str,
    selected: bool,
    widths: &'a [f64],
    landscape: bool,
    extra_after_merges: String,
}

fn worksheet_xml(b: &SheetBuilder, o: &SheetOpts) -> String {
    let mut cols = String::from("<cols>");
    for (i, w) in o.widths.iter().enumerate() {
        let n = i + 1;
        cols.push_str(&format!(
            "<col min=\"{n}\" max=\"{n}\" width=\"{}\" customWidth=\"1\"/>",
            fmt_num(*w)
        ));
    }
    cols.push_str("</cols>");

    let merges = if b.merges.is_empty() {
        String::new()
    } else {
        let mut m = format!("<mergeCells count=\"{}\">", b.merges.len());
        for r in &b.merges {
            m.push_str(&format!("<mergeCell ref=\"{r}\"/>"));
        }
        m.push_str("</mergeCells>");
        m
    };

    let selected = if o.selected { " tabSelected=\"1\"" } else { "" };
    let orient = if o.landscape { "landscape" } else { "portrait" };
    let margins = if o.landscape {
        "<pageMargins left=\"0.35\" right=\"0.35\" top=\"0.35\" bottom=\"0.4\" header=\"0.2\" footer=\"0.2\"/>"
    } else {
        "<pageMargins left=\"0.45\" right=\"0.45\" top=\"0.4\" bottom=\"0.45\" header=\"0.2\" footer=\"0.2\"/>"
    };

    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
         <sheetPr><tabColor rgb=\"{tab}\"/><pageSetUpPr fitToPage=\"1\"/></sheetPr>\
         <sheetViews><sheetView showGridLines=\"0\"{selected} workbookViewId=\"0\"/></sheetViews>\
         <sheetFormatPr defaultRowHeight=\"15\"/>\
         {cols}\
         <sheetData>{rows}</sheetData>\
         {merges}{extra}\
         <printOptions horizontalCentered=\"1\"/>\
         {margins}\
         <pageSetup paperSize=\"9\" orientation=\"{orient}\" fitToWidth=\"1\" fitToHeight=\"1\"/>\
         <headerFooter><oddFooter>&amp;L&amp;8&amp;A&amp;R&amp;8Page &amp;P of &amp;N</oddFooter></headerFooter>\
         </worksheet>",
        tab = o.tab_rgb,
        rows = b.rows_xml(),
        extra = o.extra_after_merges,
    )
}

#[allow(clippy::too_many_arguments)]
fn xf(
    num_fmt: u32,
    font: u32,
    fill: u32,
    border: u32,
    h: &str,
    v: &str,
    wrap: bool,
    indent: u32,
) -> String {
    let wrap_attr = if wrap { " wrapText=\"1\"" } else { "" };
    let indent_attr = if indent > 0 && (h == "left" || h == "right") {
        format!(" indent=\"{indent}\"")
    } else {
        String::new()
    };
    format!(
        "<xf numFmtId=\"{num_fmt}\" fontId=\"{font}\" fillId=\"{fill}\" borderId=\"{border}\" xfId=\"0\" \
         applyNumberFormat=\"1\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\" applyAlignment=\"1\">\
         <alignment horizontal=\"{h}\" vertical=\"{v}\"{wrap_attr}{indent_attr}/></xf>"
    )
}

fn build_styles_xml() -> String {
    let xfs = [
        xf(0, 0, 0, 0, "general", "center", false, 0), // 0 default
        xf(0, 1, 2, 0, "center", "center", true, 0),   // 1 title banner (dark navy)
        xf(0, 4, 3, 1, "center", "center", true, 0),   // 2 table header (slate, wrapped)
        xf(0, 4, 3, 0, "left", "center", false, 1),    // 3 slate subheader
        xf(0, 0, 0, 1, "left", "center", true, 1),     // 4 text
        xf(0, 0, 5, 1, "left", "center", true, 1),     // 5 text zebra
        xf(0, 0, 0, 1, "center", "center", true, 0),   // 6 centered
        xf(0, 0, 5, 1, "center", "center", true, 0),   // 7 centered zebra
        xf(164, 0, 0, 1, "right", "center", false, 1), // 8 RM money
        xf(164, 0, 5, 1, "right", "center", false, 1), // 9 RM money zebra
        xf(2, 0, 0, 1, "right", "center", false, 1),   // 10 0.00 number
        xf(2, 0, 5, 1, "right", "center", false, 1),   // 11 0.00 number zebra
        xf(0, 2, 6, 3, "right", "center", true, 1),    // 12 total label (right)
        xf(164, 2, 6, 3, "right", "center", false, 1), // 13 total money (top thin / bottom double)
        xf(0, 3, 7, 1, "left", "center", true, 1),     // 14 quick guide
        xf(0, 8, 0, 2, "center", "center", true, 0),   // 15 logo box (dashed, muted placeholder)
        xf(0, 2, 4, 1, "left", "center", true, 1),     // 16 metadata label
        xf(0, 0, 0, 1, "left", "center", true, 1),     // 17 metadata value
        xf(0, 5, 0, 0, "left", "center", true, 1),     // 18 company name
        xf(0, 6, 0, 0, "left", "center", true, 1),     // 19 company detail
        xf(0, 6, 0, 4, "left", "top", true, 1),        // 20 signature box
        xf(0, 6, 0, 4, "left", "center", true, 1),     // 21 signature name/date line
        xf(0, 7, 0, 0, "left", "center", true, 0),     // 22 declaration
        xf(0, 2, 4, 1, "left", "center", true, 1),     // 23 claimant / period bar
        xf(164, 0, 8, 1, "right", "center", false, 1), // 24 manual money input
        xf(0, 2, 6, 3, "left", "center", true, 1),     // 25 total text (left)
        xf(165, 0, 0, 1, "center", "center", false, 0), // 26 date yyyy-mm-dd (no wrap)
        xf(165, 0, 5, 1, "center", "center", false, 0), // 27 date yyyy-mm-dd zebra (no wrap)
        xf(165, 0, 0, 1, "left", "center", false, 1),   // 28 metadata date yyyy-mm-dd
        xf(0, 2, 4, 5, "left", "center", false, 0),     // 29 metadata label left cap (no right border)
        xf(0, 2, 4, 6, "left", "center", true, 0),      // 30 metadata label right (unmerged, no left border)
    ];
    let mut cell_xfs = format!("<cellXfs count=\"{}\">", xfs.len());
    for x in &xfs {
        cell_xfs.push_str(x);
    }
    cell_xfs.push_str("</cellXfs>");

    let head = r##"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <numFmts count="2">
    <numFmt numFmtId="164" formatCode="#,##0.00"/>
    <numFmt numFmtId="165" formatCode="yyyy-mm-dd"/>
  </numFmts>
  <fonts count="9">
    <font><sz val="10"/><color rgb="FF0F172A"/><name val="Calibri"/><family val="2"/></font>
    <font><b/><sz val="13"/><color rgb="FFFFFFFF"/><name val="Calibri"/><family val="2"/></font>
    <font><b/><sz val="10"/><color rgb="FF0F172A"/><name val="Calibri"/><family val="2"/></font>
    <font><i/><sz val="9"/><color rgb="FF334155"/><name val="Calibri"/><family val="2"/></font>
    <font><b/><sz val="10"/><color rgb="FFFFFFFF"/><name val="Calibri"/><family val="2"/></font>
    <font><b/><sz val="12"/><color rgb="FF0F172A"/><name val="Calibri"/><family val="2"/></font>
    <font><sz val="9"/><color rgb="FF475569"/><name val="Calibri"/><family val="2"/></font>
    <font><i/><sz val="10"/><color rgb="FF0F172A"/><name val="Calibri"/><family val="2"/></font>
    <font><i/><sz val="9"/><color rgb="FF94A3B8"/><name val="Calibri"/><family val="2"/></font>
  </fonts>
  <fills count="9">
    <fill><patternFill patternType="none"/></fill>
    <fill><patternFill patternType="gray125"/></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FF0F172A"/><bgColor indexed="64"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FF334155"/><bgColor indexed="64"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFF1F5F9"/><bgColor indexed="64"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFF8FAFC"/><bgColor indexed="64"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFE2E8F0"/><bgColor indexed="64"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFF0F9FF"/><bgColor indexed="64"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFFEF9C3"/><bgColor indexed="64"/></patternFill></fill>
  </fills>
  <borders count="7">
    <border><left/><right/><top/><bottom/><diagonal/></border>
    <border>
      <left style="thin"><color rgb="FFCBD5E1"/></left>
      <right style="thin"><color rgb="FFCBD5E1"/></right>
      <top style="thin"><color rgb="FFCBD5E1"/></top>
      <bottom style="thin"><color rgb="FFCBD5E1"/></bottom>
      <diagonal/>
    </border>
    <border>
      <left style="dashed"><color rgb="FF94A3B8"/></left>
      <right style="dashed"><color rgb="FF94A3B8"/></right>
      <top style="dashed"><color rgb="FF94A3B8"/></top>
      <bottom style="dashed"><color rgb="FF94A3B8"/></bottom>
      <diagonal/>
    </border>
    <border>
      <left style="thin"><color rgb="FFCBD5E1"/></left>
      <right style="thin"><color rgb="FFCBD5E1"/></right>
      <top style="thin"><color rgb="FF0F172A"/></top>
      <bottom style="double"><color rgb="FF0F172A"/></bottom>
      <diagonal/>
    </border>
    <border>
      <left style="thin"><color rgb="FF475569"/></left>
      <right style="thin"><color rgb="FF475569"/></right>
      <top style="thin"><color rgb="FF475569"/></top>
      <bottom style="thin"><color rgb="FF475569"/></bottom>
      <diagonal/>
    </border>
    <border>
      <left style="thin"><color rgb="FFCBD5E1"/></left>
      <right/>
      <top style="thin"><color rgb="FFCBD5E1"/></top>
      <bottom style="thin"><color rgb="FFCBD5E1"/></bottom>
      <diagonal/>
    </border>
    <border>
      <left/>
      <right style="thin"><color rgb="FFCBD5E1"/></right>
      <top style="thin"><color rgb="FFCBD5E1"/></top>
      <bottom style="thin"><color rgb="FFCBD5E1"/></bottom>
      <diagonal/>
    </border>
  </borders>
  <cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>
"##;
    format!(
        "{head}  {cell_xfs}\n  <cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>\n</styleSheet>"
    )
}

/// Shared top frame for the landscape detail tabs:
/// merged empty logo box `A1:B3`, title banner (`C1..last, rows 1-2`), wrapped quick guide (`row 3`),
/// and Claimant / Period / Form header bar (`row 5`).
fn detail_frame(
    b: &mut SheetBuilder,
    last_col: u32,
    title: &str,
    guide: &str,
    split_a: u32,
    split_b: u32,
    form_text: &str,
) {
    b.merge(1, 1, 2, 3, S_LOGO, Some("COMPANY LOGO"));
    b.merge(3, 1, last_col, 2, S_TITLE, Some(title));
    b.merge(3, 3, last_col, 3, S_GUIDE, Some(guide));
    b.height(1, 20.0);
    b.height(2, 20.0);
    b.height(3, 28.0);
    b.height(4, 4.0);

    b.merge(1, 5, split_a, 5, S_BAR, None);
    b.fstr(
        1,
        5,
        S_BAR,
        "\"Claimant  \u{2022}  \"&IF(TRIM('Claim Summary'!C10&\"\")=\"\",\"\u{2014}\",TRIM('Claim Summary'!C10&\"\"))",
        "Claimant  \u{2022}  \u{2014}",
    );
    b.merge(split_a + 1, 5, split_b, 5, S_BAR, None);
    b.fstr(
        split_a + 1,
        5,
        S_BAR,
        "\"Period  \u{2022}  \"&IF(TRIM('Claim Summary'!E10&\"\")=\"\",\"\u{2014}\",TRIM('Claim Summary'!E10&\"\"))",
        "Period  \u{2022}  2026-12",
    );
    b.merge(split_b + 1, 5, last_col, 5, S_BAR, Some(form_text));
    b.height(5, 19.0);
    b.height(6, 4.0);
}

fn travel_page_name(page: usize) -> String {
    match page {
        0 => SHEET_TRAVEL.to_string(),
        1 => SHEET_TRAVEL_CONT.to_string(),
        n => format!("Travel & Mileage (Cont. {n})"),
    }
}

/// Returns `Some(page)` when `name` is `Travel & Mileage` (0), `Travel & Mileage (Cont.)` (1), or
/// `Travel & Mileage (Cont. N)` (N >= 2).
fn travel_page_index(name: &str) -> Option<usize> {
    let n = name.trim();
    if n.eq_ignore_ascii_case(SHEET_TRAVEL) {
        return Some(0);
    }
    let prefix = "Travel & Mileage (Cont.";
    if n.len() > prefix.len() && n[..prefix.len()].eq_ignore_ascii_case(prefix) && n.ends_with(')') {
        let rest = n[prefix.len()..n.len() - 1].trim();
        if rest.is_empty() {
            return Some(1);
        }
        return rest.parse::<usize>().ok().filter(|v| *v >= 2);
    }
    None
}

fn build_travel_sheet_xml(page: usize, selected: bool) -> String {
    let mut b = SheetBuilder::new();
    let first_no = page * TRAVEL_ROWS_PER_PAGE + 1;
    let last_no = first_no + TRAVEL_ROWS_PER_PAGE - 1;
    let (title, form_text, sub_title, total_label) = if page == 0 {
        (
            "TRAVELLING, MILEAGE, TOLL & PARKING CLAIM \u{2014} FORM SC 1".to_string(),
            "Form SC 1 \u{2014} Travel & Mileage".to_string(),
            format!("ITEMISED TRIPS \u{2014} Items {first_no} to {last_no}"),
            "SUBTOTAL \u{2014} Form SC 1 (RM)".to_string(),
        )
    } else if page == 1 {
        (
            "TRAVELLING, MILEAGE, TOLL & PARKING CLAIM \u{2014} FORM SC 1 (CONT.) \u{2014} OVERFLOW PAGE"
                .to_string(),
            "Form SC 1 (Cont.) \u{2014} Overflow".to_string(),
            format!("ITEMISED TRIPS \u{2014} Items {first_no} to {last_no}"),
            "SUBTOTAL \u{2014} Form SC 1 (Cont.) (RM)".to_string(),
        )
    } else {
        (
            format!(
                "TRAVELLING, MILEAGE, TOLL & PARKING CLAIM \u{2014} FORM SC 1 (CONT. {page}) \u{2014} OVERFLOW PAGE"
            ),
            format!("Form SC 1 (Cont. {page}) \u{2014} Overflow"),
            format!("ITEMISED TRIPS \u{2014} Items {first_no} to {last_no}"),
            format!("SUBTOTAL \u{2014} Form SC 1 (Cont. {page}) (RM)"),
        )
    };
    detail_frame(
        &mut b,
        14,
        &title,
        "QUICK GUIDE: One row per trip. Enter Distance (km), Trips (1 = One-Way, 2 = Two-Way), and Rate \
         (default RM 0.60/km); Auto Mileage and Line Total calculate automatically. Enter Toll, Parking, \
         and Meal Allowance in RM. Empty continuation pages are auto-hidden on PDF export.",
        5,
        10,
        &form_text,
    );
    b.merge(1, 7, 14, 7, S_SUBHDR, Some(&sub_title));
    b.height(7, 17.0);
    b.height(8, 4.0);

    let headers = [
        "No", "Date", "Time", "Origin (From)", "Destination (To)", "Business Purpose",
        "Distance (km)", "Trips (1/2)", "Rate (RM/km)", "Auto Mileage (RM)", "Toll (RM)",
        "Parking (RM)", "Meal Allow. (RM)", "Line Total (RM)",
    ];
    for (i, h) in headers.iter().enumerate() {
        b.text(i as u32 + 1, 9, S_HEADER, h);
    }
    b.height(9, 28.0);

    for k in 0..TRAVEL_ROWS_PER_PAGE as u32 {
        let r = TRAVEL_FIRST_ROW + k;
        let z = k % 2 == 1;
        let (t, c, d, m, n2) = if z {
            (S_TEXT_Z, S_CENTER_Z, S_DATE_Z, S_MONEY_Z, S_NUM2_Z)
        } else {
            (S_TEXT, S_CENTER, S_DATE, S_MONEY, S_NUM2)
        };
        b.num(1, r, c, &(first_no as u32 + k).to_string());
        b.blank(2, r, d);
        b.blank(3, r, c);
        for col in 4..=6 {
            b.blank(col, r, t);
        }
        b.blank(7, r, n2);
        b.num(8, r, c, "1");
        b.num(9, r, m, "0.6");
        b.fnum(10, r, m, &format!("ROUND(G{r}*H{r}*I{r},2)"), "0");
        b.blank(11, r, m);
        b.blank(12, r, m);
        b.blank(13, r, m);
        b.fnum(14, r, m, &format!("J{r}+K{r}+L{r}+M{r}"), "0");
        b.height(r, 25.0);
    }

    b.merge(1, TRAVEL_TOTAL_ROW, 13, TRAVEL_TOTAL_ROW, S_TOTAL_LBL, Some(&total_label));
    b.fnum(
        14,
        TRAVEL_TOTAL_ROW,
        S_TOTAL_MONEY,
        &format!("SUM(N{TRAVEL_FIRST_ROW}:N{TRAVEL_LAST_ROW})"),
        "0",
    );
    b.height(TRAVEL_TOTAL_ROW, 24.0);

    let widths = [5.0, 13.5, 9.5, 19.0, 21.0, 27.0, 10.0, 8.0, 10.0, 12.0, 10.0, 10.0, 11.0, 13.0];
    let dv = format!(
        "<dataValidations count=\"1\"><dataValidation type=\"list\" allowBlank=\"1\" showErrorMessage=\"1\" \
         errorTitle=\"Trips\" error=\"Enter 1 (one-way) or 2 (two-way).\" sqref=\"H{TRAVEL_FIRST_ROW}:H{TRAVEL_LAST_ROW}\">\
         <formula1>\"1,2\"</formula1></dataValidation></dataValidations>"
    );
    worksheet_xml(
        &b,
        &SheetOpts {
            tab_rgb: if page == 0 { "FF0F172A" } else { "FF64748B" },
            selected,
            widths: &widths,
            landscape: true,
            extra_after_merges: dv,
        },
    )
}

fn build_allowances_sheet_xml() -> String {
    let mut b = SheetBuilder::new();
    detail_frame(
        &mut b,
        12,
        "OUTSTATION SUBSISTENCE, LODGING & CLIENT ENTERTAINMENT \u{2014} FORMS SC 2, SC 3 & SC 4",
        "QUICK GUIDE: One row per trip or event. Subsistence = Days \u{00D7} Daily Rate (auto). Enter Lodging \
         (Form SC 3) and Client Entertainment (Form SC 4 — note Guest Name, Title & Organisation in Purpose) \
         in RM with receipt numbers. Line and column subtotals calculate automatically.",
        5,
        9,
        "Forms SC 2 \u{00B7} SC 3 \u{00B7} SC 4",
    );
    b.merge(1, 7, 12, 7, S_SUBHDR, Some("SUBSISTENCE \u{00B7} LODGING \u{00B7} ENTERTAINMENT \u{2014} 20 Itemised Lines"));
    b.height(7, 17.0);
    b.text(8, 8, S_HEADER, "Form SC 2");
    b.text(9, 8, S_HEADER, "Form SC 3");
    b.text(10, 8, S_HEADER, "Form SC 4");
    b.height(8, 16.0);

    let headers = [
        "No", "Date From", "Date To", "Days / Nights", "Destination / Hotel",
        "Purpose / Guest & Organisation", "Daily Rate (RM)", "Subsistence (RM)", "Lodging (RM)",
        "Entertainment (RM)", "Receipt No", "Line Total (RM)",
    ];
    for (i, h) in headers.iter().enumerate() {
        b.text(i as u32 + 1, 9, S_HEADER, h);
    }
    b.height(9, 28.0);

    for k in 0..20u32 {
        let r = 10 + k;
        let z = k % 2 == 1;
        let (t, c, d, m) = if z {
            (S_TEXT_Z, S_CENTER_Z, S_DATE_Z, S_MONEY_Z)
        } else {
            (S_TEXT, S_CENTER, S_DATE, S_MONEY)
        };
        b.num(1, r, c, &(k + 1).to_string());
        b.blank(2, r, d);
        b.blank(3, r, d);
        b.blank(4, r, c);
        b.blank(5, r, t);
        b.blank(6, r, t);
        b.blank(7, r, m);
        b.fnum(8, r, m, &format!("ROUND(D{r}*G{r},2)"), "0");
        b.blank(9, r, m);
        b.blank(10, r, m);
        b.blank(11, r, t);
        b.fnum(12, r, m, &format!("H{r}+I{r}+J{r}"), "0");
        b.height(r, 28.0);
    }
    b.merge(1, 30, 7, 30, S_TOTAL_LBL, Some("SUBTOTALS \u{2014} Forms SC 2, SC 3 & SC 4 (RM)"));
    b.fnum(8, 30, S_TOTAL_MONEY, "SUM(H10:H29)", "0");
    b.fnum(9, 30, S_TOTAL_MONEY, "SUM(I10:I29)", "0");
    b.fnum(10, 30, S_TOTAL_MONEY, "SUM(J10:J29)", "0");
    b.blank(11, 30, S_TOTAL_LBL);
    b.fnum(12, 30, S_TOTAL_MONEY, "SUM(L10:L29)", "0");
    b.height(30, 24.0);

    let widths = [5.0, 13.5, 13.5, 9.0, 24.0, 32.0, 11.0, 13.0, 13.0, 14.0, 14.5, 13.0];
    worksheet_xml(
        &b,
        &SheetOpts {
            tab_rgb: "FF0F172A",
            selected: false,
            widths: &widths,
            landscape: true,
            extra_after_merges: String::new(),
        },
    )
}

fn build_misc_sheet_xml() -> String {
    let mut b = SheetBuilder::new();
    detail_frame(
        &mut b,
        8,
        "MISCELLANEOUS & STOCK PURCHASES CLAIM \u{2014} FORM SC 5",
        "QUICK GUIDE: One row per receipt. Optionally enter a Warehouse SKU and Qty so FerroDesk can restock \
         inventory on employer approval. Insert your company logo inside the dashed box (top-left).",
        3,
        6,
        "Form SC 5 \u{2014} Misc & Stock",
    );
    b.merge(1, 7, 8, 7, S_SUBHDR, Some("MISCELLANEOUS & STOCK RECEIPTS \u{2014} 20 Itemised Lines"));
    b.height(7, 17.0);
    b.height(8, 4.0);

    let headers = [
        "No", "Date", "Vendor / Supplier", "Item / Purpose", "Warehouse SKU (Optional)", "Qty",
        "Amount (RM)", "Receipt / Invoice No",
    ];
    for (i, h) in headers.iter().enumerate() {
        b.text(i as u32 + 1, 9, S_HEADER, h);
    }
    b.height(9, 28.0);

    for k in 0..20u32 {
        let r = 10 + k;
        let z = k % 2 == 1;
        let (t, c, d, m) = if z {
            (S_TEXT_Z, S_CENTER_Z, S_DATE_Z, S_MONEY_Z)
        } else {
            (S_TEXT, S_CENTER, S_DATE, S_MONEY)
        };
        b.num(1, r, c, &(k + 1).to_string());
        b.blank(2, r, d);
        b.blank(3, r, t);
        b.blank(4, r, t);
        b.blank(5, r, t);
        b.blank(6, r, c);
        b.blank(7, r, m);
        b.blank(8, r, t);
        b.height(r, 26.0);
    }
    b.merge(1, 30, 6, 30, S_TOTAL_LBL, Some("SUBTOTAL \u{2014} Form SC 5 (RM)"));
    b.fnum(7, 30, S_TOTAL_MONEY, "SUM(G10:G29)", "0");
    b.blank(8, 30, S_TOTAL_LBL);
    b.height(30, 24.0);

    let widths = [5.0, 13.5, 24.0, 34.0, 22.0, 8.0, 14.0, 20.0];
    worksheet_xml(
        &b,
        &SheetOpts {
            tab_rgb: "FF0F172A",
            selected: false,
            widths: &widths,
            landscape: true,
            extra_after_merges: String::new(),
        },
    )
}

fn build_setup_sheet_xml() -> String {
    let mut b = SheetBuilder::new();
    b.merge(1, 1, 2, 1, S_TITLE, Some("COMPANY & EXPENSE CLAIM SETUP"));
    b.height(1, 32.0);
    b.merge(
        1,
        2,
        2,
        2,
        S_GUIDE,
        Some("Fill these fields once \u{2014} they populate the Claim Summary header automatically via formula ('Company Setup'!B3:B7). This tab is hidden automatically when exporting a claim to PDF."),
    );
    b.height(2, 32.0);
    let rows: [(&str, &str); 6] = [
        ("Company Name", ""),
        ("Business Reg No", ""),
        ("Address Line 1", ""),
        ("Phone", ""),
        ("Email", ""),
        ("Claim Prefix", "CLM-COMP-"),
    ];
    for (i, (k, v)) in rows.iter().enumerate() {
        let r = 3 + i as u32;
        b.text(1, r, S_LABEL, k);
        b.text(2, r, S_VALUE, v);
        b.height(r, if i == 2 { 32.0 } else { 22.0 });
    }
    let widths = [26.0, 54.0];
    worksheet_xml(
        &b,
        &SheetOpts {
            tab_rgb: "FF94A3B8",
            selected: false,
            widths: &widths,
            landscape: false,
            extra_after_merges: String::new(),
        },
    )
}

fn build_summary_sheet_xml() -> String {
    let mut b = SheetBuilder::new();
    let cs = "'Company Setup'";

    // --- Logo box (A1:B4) + Company Identity block (C1:E4 linked to 'Company Setup'!B3:B7) ---
    b.merge(1, 1, 2, 4, S_LOGO, Some("COMPANY LOGO"));
    b.merge(3, 1, 5, 1, S_CO_NAME, None);
    b.merge(3, 2, 5, 2, S_CO_TEXT, None);
    b.merge(3, 3, 5, 3, S_CO_TEXT, None);
    b.merge(3, 4, 5, 4, S_CO_TEXT, None);
    b.fstr(
        3,
        1,
        S_CO_NAME,
        &format!("IF(TRIM({cs}!B3&\"\")=\"\",\"Company Name (Set in Company Setup)\",TRIM({cs}!B3&\"\"))"),
        "Company Name (Set in Company Setup)",
    );
    b.fstr(
        3,
        2,
        S_CO_TEXT,
        &format!("IF(TRIM({cs}!B4&\"\")=\"\",\"\",\"Reg. No. \"&TRIM({cs}!B4&\"\"))"),
        "",
    );
    b.fstr(3, 3, S_CO_TEXT, &format!("TRIM({cs}!B5&\"\")"), "");
    b.fstr(
        3,
        4,
        S_CO_TEXT,
        &format!(
            "TRIM(IF(TRIM({cs}!B6&\"\")=\"\",\"\",\"Tel: \"&TRIM({cs}!B6&\"\"))\
             &IF(AND(TRIM({cs}!B6&\"\")<>\"\",TRIM({cs}!B7&\"\")<>\"\"),\"  |  \",\"\")\
             &IF(TRIM({cs}!B7&\"\")=\"\",\"\",\"Email: \"&TRIM({cs}!B7&\"\")))"
        ),
        "",
    );
    for r in 1..=4 {
        b.height(r, 19.0);
    }
    b.height(5, 6.0);

    // --- Title banner (A6:E6) + Wrapped Quick Guide (A7:E7) ---
    b.merge(1, 6, 5, 6, S_TITLE, Some("EXPENSE CLAIM FORM \u{2014} SUMMARY & EMPLOYER APPROVAL"));
    b.height(6, 32.0);
    b.merge(
        1,
        7,
        5,
        7,
        S_GUIDE,
        Some("QUICK GUIDE: Set Company Setup once, fill Claimant Details below & Tabs 2\u{2013}5 \u{2014} all totals calculate automatically. Export as A4 PDF and drop into FerroDesk \u{2192} Expense Claims for instant auto-tally verification."),
    );
    b.height(7, 32.0);

    // --- Claimant metadata block (A9:E13, unmerged B9:B13 labels so Excel PDF emits label + value together) ---
    b.merge(1, 8, 5, 8, S_SUBHDR, Some("CLAIMANT DETAILS"));
    b.height(8, 18.0);
    let pairs: [(&str, &str, &str, &str, usize, f64); 3] = [
        ("CLAIM_NO:", "CLM-COMP-0000", "SUBMISSION_DATE:", "2026-12-30", S_VALUE_DATE, 25.0),
        ("CLAIMANT:", "", "PERIOD:", "2026-12", S_VALUE, 25.0),
        ("POSITION / STAFF ID:", "", "DEPARTMENT:", "", S_VALUE, 28.0),
    ];
    for (i, (l1, v1, l2, v2, v2_style, ht)) in pairs.iter().enumerate() {
        let r = 9 + i as u32;
        b.blank(1, r, S_LABEL_L);
        b.text(2, r, S_LABEL_R, l1);
        b.text(3, r, S_VALUE, v1);
        b.text(4, r, S_LABEL, l2);
        b.text(5, r, *v2_style, v2);
        b.height(r, *ht);
    }
    b.blank(1, 12, S_LABEL_L);
    b.text(2, 12, S_LABEL_R, "ADDRESS:");
    b.merge(3, 12, 5, 12, S_VALUE, None);
    b.height(12, 28.0);
    b.blank(1, 13, S_LABEL_L);
    b.text(2, 13, S_LABEL_R, "PAYOUT BANK:");
    b.text(3, 13, S_VALUE, "");
    b.text(4, 13, S_LABEL, "ACCOUNT NO:");
    b.text(5, 13, S_VALUE, "");
    b.height(13, 28.0);

    // --- Summary table (A15:E22, 5 balanced cols fitting A4 Portrait natively) ---
    b.merge(1, 14, 5, 14, S_SUBHDR, Some("EXPENSE CLAIM SUMMARY"));
    b.height(14, 18.0);
    for (i, h) in ["No", "Expense Category", "Source Form", "Reference / Notes", "Amount (RM)"]
        .iter()
        .enumerate()
    {
        b.text(i as u32 + 1, 15, S_HEADER, h);
    }
    b.height(15, 26.0);

    let travel_formula = "'Travel & Mileage'!N35+'Travel & Mileage (Cont.)'!N35";
    let items: [(&str, &str, &str, &str, String); 4] = [
        (
            "1",
            "Travelling, Mileage, Toll & Parking Claim",
            "Form SC 1",
            "TRAVEL_TOTAL \u{2014} Mileage",
            travel_formula.to_string(),
        ),
        (
            "2",
            "Outstation Subsistence & Lodging Claim",
            "Form SC 2/3",
            "SUBSISTENCE_TOTAL \u{2014} Lodging",
            "'Allowances & Lodging'!H30+'Allowances & Lodging'!I30".to_string(),
        ),
        (
            "3",
            "Client Entertainment Claim",
            "Form SC 4",
            "ENTERTAINMENT_TOTAL \u{2014} Client",
            "'Allowances & Lodging'!J30".to_string(),
        ),
        (
            "4",
            "Miscellaneous & Stock Purchases Claim",
            "Form SC 5",
            "MISC_TOTAL \u{2014} Misc & Stock",
            "'Misc & Purchases'!G30".to_string(),
        ),
    ];
    for (i, (no, cat, form, note, formula)) in items.iter().enumerate() {
        let r = 16 + i as u32;
        let z = i % 2 == 1;
        let (t, c, m) = if z {
            (S_TEXT_Z, S_CENTER_Z, S_MONEY_Z)
        } else {
            (S_TEXT, S_CENTER, S_MONEY)
        };
        b.num(1, r, c, no);
        b.text(2, r, t, cat);
        b.text(3, r, c, form);
        b.text(4, r, t, note);
        b.fnum(5, r, m, formula, "0");
        b.height(r, 32.0);
    }
    b.blank(1, 20, S_TOTAL_TXT);
    b.text(2, 20, S_TOTAL_TXT, "Gross Claim Subtotal");
    b.text(3, 20, S_TOTAL_TXT, "Auto Sum");
    b.text(4, 20, S_TOTAL_TXT, "GROSS_TOTAL");
    b.fnum(5, 20, S_TOTAL_MONEY, "SUM(E16:E19)", "0");
    b.blank(1, 21, S_TEXT);
    b.text(2, 21, S_TEXT, "Less: Cash Advance Received (Voucher No: ________)");
    b.text(3, 21, S_CENTER, "Manual Input");
    b.text(4, 21, S_TEXT, "LESS_ADVANCE");
    b.num(5, 21, S_MONEY_INPUT, "0");
    b.blank(1, 22, S_TOTAL_TXT);
    b.text(2, 22, S_TOTAL_TXT, "Net Payable Reimbursement");
    b.text(3, 22, S_TOTAL_TXT, "Gross - Advance");
    b.text(4, 22, S_TOTAL_TXT, "NET_PAYABLE");
    b.fnum(5, 22, S_TOTAL_MONEY, "E20-E21", "0");
    b.height(20, 28.0);
    b.height(21, 34.0);
    b.height(22, 30.0);
    b.height(23, 8.0);

    // --- Claimant Declaration + 3-stage Employer Sign-Off Grid ---
    b.merge(
        1,
        24,
        5,
        24,
        S_DECL,
        Some("I acknowledge that the above claims are true and fair and were incurred for official business."),
    );
    b.height(24, 24.0);
    b.merge(1, 25, 5, 25, S_SUBHDR, Some("EMPLOYER SIGN-OFF & APPROVAL"));
    b.height(25, 18.0);
    b.merge(1, 26, 2, 26, S_HEADER, Some("Approval Stage"));
    b.merge(3, 26, 4, 26, S_HEADER, Some("Signature & Name"));
    b.text(5, 26, S_HEADER, "Date");
    b.height(26, 20.0);
    let stages = [
        "1. Submitted by Claimant",
        "2. Verified by Supervisor",
        "3. Approved by Employer / COO",
    ];
    for (i, stage) in stages.iter().enumerate() {
        let r1 = 27 + 2 * i as u32;
        let r2 = r1 + 1;
        b.merge(1, r1, 2, r2, S_LABEL, Some(stage));
        b.merge(3, r1, 4, r1, S_SIG, Some("Signature:"));
        b.merge(3, r2, 4, r2, S_SIG_LINE, Some("Name:"));
        b.merge(5, r1, 5, r2, S_SIG, Some("Date:"));
        b.height(r1, 44.0);
        b.height(r2, 20.0);
    }

    let widths = [5.0, 29.0, 17.0, 27.5, 15.5];
    worksheet_xml(
        &b,
        &SheetOpts {
            tab_rgb: "FF0F172A",
            selected: true,
            widths: &widths,
            landscape: false,
            extra_after_merges: String::new(),
        },
    )
}

fn build_claim_template_xlsx_bytes() -> Result<Vec<u8>, String> {
    let mut cursor = std::io::Cursor::new(Vec::<u8>::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

        let mut content_types = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
             <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
             <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
             <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
             <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>",
        );
        for i in 1..=6 {
            content_types.push_str(&format!(
                "<Override PartName=\"/xl/worksheets/sheet{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
            ));
        }
        content_types.push_str(
            "<Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>\
             <Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
             </Types>",
        );

        let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>
</Relationships>"#;

        let core_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties"
  xmlns:dc="http://purl.org/dc/elements/1.1/"
  xmlns:dcterms="http://purl.org/dc/terms/"
  xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <dc:creator>FerroDesk</dc:creator>
  <cp:lastModifiedBy>FerroDesk</cp:lastModifiedBy>
  <dc:title>Expense Claim Form Template</dc:title>
</cp:coreProperties>"#;

        let sheet_names = [
            SHEET_SUMMARY,
            SHEET_TRAVEL,
            SHEET_TRAVEL_CONT,
            SHEET_ALLOW,
            SHEET_MISC,
            SHEET_SETUP,
        ];
        let mut workbook_xml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
             <workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
             xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
             <bookViews><workbookView xWindow=\"0\" yWindow=\"0\" windowWidth=\"24000\" windowHeight=\"12000\" activeTab=\"0\"/></bookViews>\
             <sheets>",
        );
        for (i, name) in sheet_names.iter().enumerate() {
            let n = i + 1;
            workbook_xml.push_str(&format!(
                "<sheet name=\"{}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>",
                xml_escape(name)
            ));
        }
        workbook_xml.push_str("</sheets><calcPr calcId=\"191029\" fullCalcOnLoad=\"1\"/></workbook>");

        let mut wb_rels = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
             <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
        );
        for n in 1..=6 {
            wb_rels.push_str(&format!(
                "<Relationship Id=\"rId{n}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{n}.xml\"/>"
            ));
        }
        wb_rels.push_str(
            "<Relationship Id=\"rId7\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/></Relationships>",
        );

        let styles_xml = build_styles_xml();
        let sheets_xml = [
            build_summary_sheet_xml(),
            build_travel_sheet_xml(0, false),
            build_travel_sheet_xml(1, false),
            build_allowances_sheet_xml(),
            build_misc_sheet_xml(),
            build_setup_sheet_xml(),
        ];

        let mut files: Vec<(String, Vec<u8>)> = vec![
            ("[Content_Types].xml".to_string(), content_types.into_bytes()),
            ("_rels/.rels".to_string(), root_rels.as_bytes().to_vec()),
            ("docProps/core.xml".to_string(), core_xml.as_bytes().to_vec()),
            ("xl/workbook.xml".to_string(), workbook_xml.into_bytes()),
            ("xl/_rels/workbook.xml.rels".to_string(), wb_rels.into_bytes()),
            ("xl/styles.xml".to_string(), styles_xml.into_bytes()),
        ];
        for (i, xml) in sheets_xml.into_iter().enumerate() {
            files.push((format!("xl/worksheets/sheet{}.xml", i + 1), xml.into_bytes()));
        }

        for (name, bytes) in files {
            zip.start_file(name.as_str(), opts)
                .map_err(|e| format!("Failed to add {name} to claim template: {e}"))?;
            zip.write_all(&bytes)
                .map_err(|e| format!("Failed to write {name}: {e}"))?;
        }
        zip.finish()
            .map_err(|e| format!("Failed to finalize claim template ZIP: {e}"))?;
    }

    Ok(cursor.into_inner())
}

fn claim_template_is_current(path: &Path) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    let Ok(mut zip) = ZipArchive::new(file) else {
        return false;
    };
    let mut wb = String::new();
    match zip.by_name("xl/workbook.xml") {
        Ok(mut e) => {
            if e.read_to_string(&mut wb).is_err() {
                return false;
            }
        }
        Err(_) => return false,
    }
    wb.contains("Travel &amp; Mileage (Cont.)")
}

/// Force-(re)writes `<root>/Templete/Claim_Form_Template.xlsx` from the generator.
pub fn regenerate_claim_template(ssm_root: &Path) -> Result<PathBuf, String> {
    let tpl_dir = ssm_root.join("Templete");
    fs::create_dir_all(&tpl_dir).map_err(|e| format!("Failed to create Templete dir: {e}"))?;
    let path = tpl_dir.join(CLAIM_TEMPLATE_FILENAME);
    let bytes = build_claim_template_xlsx_bytes()?;
    fs::write(&path, bytes).map_err(|e| format!("Failed to write {}: {e}", path.display()))?;
    Ok(path)
}

/// Ensures the A4 print-ready 6-sheet claim template exists. Any legacy 5-sheet template
/// (missing `Travel & Mileage (Cont.)`) is automatically upgraded cleanly.
pub fn ensure_claim_template_exists(ssm_root: &Path) -> Result<PathBuf, String> {
    let tpl_dir = ssm_root.join("Templete");
    fs::create_dir_all(&tpl_dir).map_err(|e| format!("Failed to create Templete dir: {e}"))?;
    let path = tpl_dir.join(CLAIM_TEMPLATE_FILENAME);
    if path.is_file() && claim_template_is_current(&path) {
        return Ok(path);
    }
    regenerate_claim_template(ssm_root)
}

/* ============================================================================
   Travel Overflow: Auto-Duplicate (> 25 rows) / Auto-Hide-When-Empty Continuation Sheets
   ============================================================================ */

/// One itemised trip (Form SC 1 row).
#[derive(Clone, Debug, Default)]
pub struct ClaimTravelRow {
    pub date: String,
    pub time: String,
    pub origin: String,
    pub destination: String,
    pub purpose: String,
    pub distance_km: f64,
    /// 1 = one-way, 2 = two-way (0 is treated as 1).
    pub trips: i64,
    /// RM per km (0 falls back to RM 0.60).
    pub rate_rm: f64,
    pub toll_rm: f64,
    pub parking_rm: f64,
    pub meal_rm: f64,
}

type ZipEntries = Vec<(String, Vec<u8>)>;

fn read_zip_entries(path: &Path) -> Result<ZipEntries, String> {
    let file = File::open(path).map_err(|e| format!("Failed to open {}: {e}", path.display()))?;
    let mut zin = ZipArchive::new(file)
        .map_err(|e| format!("Failed to read ZIP {}: {e}", path.display()))?;
    let mut out = Vec::new();
    for i in 0..zin.len() {
        let mut entry = zin
            .by_index(i)
            .map_err(|e| format!("Failed to read ZIP entry #{i}: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        let mut bytes = Vec::new();
        entry
            .read_to_end(&mut bytes)
            .map_err(|e| format!("Failed to read {name}: {e}"))?;
        out.push((name, bytes));
    }
    Ok(out)
}

fn write_zip_entries_atomic(path: &Path, entries: &ZipEntries) -> Result<(), String> {
    let tmp = path.with_file_name(format!(
        ".{}.tmp.{}",
        path.file_name().and_then(|s| s.to_str()).unwrap_or("claim.xlsx"),
        std::process::id()
    ));
    {
        let f = File::create(&tmp).map_err(|e| format!("Failed to create temp workbook: {e}"))?;
        let mut zout = ZipWriter::new(f);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in entries {
            zout.start_file(name.as_str(), opts)
                .map_err(|e| format!("Failed to add {name}: {e}"))?;
            zout.write_all(bytes)
                .map_err(|e| format!("Failed to write {name}: {e}"))?;
        }
        zout.finish()
            .map_err(|e| format!("Failed to finalize workbook ZIP: {e}"))?;
    }
    if fs::rename(&tmp, path).is_err() {
        fs::copy(&tmp, path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("Failed to replace {}: {e}", path.display())
        })?;
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

fn entry_string(entries: &ZipEntries, name: &str) -> Option<String> {
    entries
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, b)| String::from_utf8_lossy(b).to_string())
}

fn set_entry(entries: &mut ZipEntries, name: &str, content: String) {
    if let Some(e) = entries.iter_mut().find(|(n, _)| n == name) {
        e.1 = content.into_bytes();
    } else {
        entries.push((name.to_string(), content.into_bytes()));
    }
}

fn tag_attr(tag: &str, name: &str) -> Option<String> {
    let pat = format!("{name}=\"");
    let mut from = 0usize;
    while let Some(pos) = tag[from..].find(&pat) {
        let abs = from + pos;
        let prev_ok = abs == 0 || matches!(tag.as_bytes()[abs - 1], b' ' | b'\t' | b'\n' | b'\r');
        if prev_ok {
            let start = abs + pat.len();
            let end = tag[start..].find('"')?;
            return Some(xml_unescape(&tag[start..start + end]));
        }
        from = abs + pat.len();
    }
    None
}

fn remove_tag_attr(tag: &str, name: &str) -> String {
    let pat = format!(" {name}=\"");
    if let Some(pos) = tag.find(&pat) {
        let start = pos + pat.len();
        if let Some(end) = tag[start..].find('"') {
            return format!("{}{}", &tag[..pos], &tag[start + end + 1..]);
        }
    }
    tag.to_string()
}

fn set_tag_attr(tag: &str, name: &str, value: &str) -> String {
    let cleaned = remove_tag_attr(tag, name);
    let insert_at = if cleaned.ends_with("/>") {
        cleaned.len() - 2
    } else {
        cleaned.len() - 1
    };
    format!(
        "{} {name}=\"{}\"{}",
        cleaned[..insert_at].trim_end(),
        xml_escape(value),
        &cleaned[insert_at..]
    )
}

#[derive(Clone, Debug)]
struct WbSheet {
    name: String,
    tag_start: usize,
    tag_end: usize,
    path: String,
}

fn parse_workbook_sheets(wb_xml: &str, rels_xml: &str) -> Vec<WbSheet> {
    let mut rel_targets: HashMap<String, String> = HashMap::new();
    let mut from = 0usize;
    while let Some(p) = rels_xml[from..].find("<Relationship ") {
        let start = from + p;
        let Some(e) = rels_xml[start..].find('>') else { break };
        let tag = &rels_xml[start..start + e + 1];
        if let (Some(id), Some(target)) = (tag_attr(tag, "Id"), tag_attr(tag, "Target")) {
            rel_targets.insert(id, target);
        }
        from = start + e + 1;
    }

    let mut out = Vec::new();
    let mut from = 0usize;
    while let Some(p) = wb_xml[from..].find("<sheet ") {
        let start = from + p;
        let Some(e) = wb_xml[start..].find("/>") else { break };
        let end = start + e + 2;
        let tag = &wb_xml[start..end];
        let rid = tag_attr(tag, "r:id").unwrap_or_default();
        let target = rel_targets.get(&rid).cloned().unwrap_or_default();
        let path = if let Some(stripped) = target.strip_prefix('/') {
            stripped.to_string()
        } else {
            format!("xl/{target}")
        };
        out.push(WbSheet {
            name: tag_attr(tag, "name").unwrap_or_default(),
            tag_start: start,
            tag_end: end,
            path,
        });
        from = end;
    }
    out
}

fn find_cell_range(xml: &str, cell: &str) -> Option<(usize, usize)> {
    let pat = format!("<c r=\"{cell}\"");
    let start = xml.find(&pat)?;
    let gt = start + xml[start..].find('>')?;
    let end = if xml.as_bytes()[gt - 1] == b'/' {
        gt + 1
    } else {
        gt + xml[gt..].find("</c>")? + 4
    };
    Some((start, end))
}

fn cell_style_attr(xml: &str, cell: &str) -> Option<String> {
    let (start, end) = find_cell_range(xml, cell)?;
    let gt = start + xml[start..end].find('>')?;
    tag_attr(&xml[start..gt + 1], "s")
}

fn replace_or_insert_cell(xml: &mut String, cell: &str, new_cell: &str) {
    if let Some((s, e)) = find_cell_range(xml, cell) {
        xml.replace_range(s..e, new_cell);
        return;
    }
    let row_num: String = cell.chars().filter(|c| c.is_ascii_digit()).collect();
    let row_pat = format!("<row r=\"{row_num}\"");
    if let Some(rs) = xml.find(&row_pat) {
        let gt = rs + xml[rs..].find('>').unwrap_or(0);
        if xml.as_bytes()[gt - 1] == b'/' {
            xml.replace_range(gt - 1..gt + 1, &format!(">{new_cell}</row>"));
        } else if let Some(re) = xml[gt..].find("</row>") {
            xml.insert_str(gt + re, new_cell);
        }
    } else if let Some(sd) = xml.find("</sheetData>") {
        xml.insert_str(sd, &format!("<row r=\"{row_num}\">{new_cell}</row>"));
    }
}

fn set_cell_blank_keep_style(xml: &mut String, cell: &str) {
    let s = cell_style_attr(xml, cell);
    let attr = s.map(|v| format!(" s=\"{v}\"")).unwrap_or_default();
    replace_or_insert_cell(xml, cell, &format!("<c r=\"{cell}\"{attr}/>"));
}

fn set_cell_text_keep_style(xml: &mut String, cell: &str, text: &str) {
    if text.trim().is_empty() {
        set_cell_blank_keep_style(xml, cell);
        return;
    }
    let s = cell_style_attr(xml, cell);
    let attr = s.map(|v| format!(" s=\"{v}\"")).unwrap_or_default();
    replace_or_insert_cell(
        xml,
        cell,
        &format!(
            "<c r=\"{cell}\"{attr} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
            xml_text_escape(text)
        ),
    );
}

fn set_cell_number_keep_style(xml: &mut String, cell: &str, v: f64) {
    let s = cell_style_attr(xml, cell);
    let attr = s.map(|x| format!(" s=\"{x}\"")).unwrap_or_default();
    replace_or_insert_cell(xml, cell, &format!("<c r=\"{cell}\"{attr}><v>{}</v></c>", fmt_num(v)));
}

fn set_formula_cached(xml: &mut String, cell: &str, v: f64) {
    let Some((s, e)) = find_cell_range(xml, cell) else { return };
    let seg = xml[s..e].to_string();
    let new_seg = if let (Some(a), Some(b)) = (seg.find("<v>"), seg.find("</v>")) {
        format!("{}<v>{}</v>{}", &seg[..a], fmt_num(v), &seg[b + 4..])
    } else if let Some(c) = seg.rfind("</c>") {
        format!("{}<v>{}</v>{}", &seg[..c], fmt_num(v), &seg[c..])
    } else {
        seg
    };
    xml.replace_range(s..e, &new_seg);
}

fn set_formula_cached_str(xml: &mut String, cell: &str, v: &str) {
    let Some((s, e)) = find_cell_range(xml, cell) else { return };
    let seg = xml[s..e].to_string();
    let escaped = xml_text_escape(v);
    let new_seg = if let (Some(a), Some(b)) = (seg.find("<v>"), seg.find("</v>")) {
        format!("{}<v>{escaped}</v>{}", &seg[..a], &seg[b + 4..])
    } else if let Some(c) = seg.rfind("</c>") {
        format!("{}<v>{escaped}</v>{}", &seg[..c], &seg[c..])
    } else {
        seg
    };
    xml.replace_range(s..e, &new_seg);
}

fn parse_shared_strings(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut from = 0usize;
    while let Some(p) = xml[from..].find("<si") {
        let start = from + p;
        let next = xml.as_bytes().get(start + 3).copied().unwrap_or(b'>');
        if next != b'>' && next != b' ' {
            from = start + 3;
            continue;
        }
        let Some(e) = xml[start..].find("</si>") else { break };
        let seg = &xml[start..start + e];
        let mut text = String::new();
        let mut tf = 0usize;
        while let Some(tp) = seg[tf..].find("<t") {
            let ts = tf + tp;
            let nb = seg.as_bytes().get(ts + 2).copied().unwrap_or(b'>');
            if nb != b'>' && nb != b' ' {
                tf = ts + 2;
                continue;
            }
            let Some(gt) = seg[ts..].find('>') else { break };
            let cs = ts + gt + 1;
            let Some(ce) = seg[cs..].find("</t>") else { break };
            text.push_str(&xml_unescape(&seg[cs..cs + ce]));
            tf = cs + ce + 4;
        }
        out.push(text);
        from = start + e + 5;
    }
    out
}

fn cell_text_value(xml: &str, cell: &str, sst: &[String]) -> String {
    let Some((s, e)) = find_cell_range(xml, cell) else {
        return String::new();
    };
    let seg = &xml[s..e];
    let Some(gt) = seg.find('>') else { return String::new() };
    let tag = &seg[..gt + 1];
    let t = tag_attr(tag, "t").unwrap_or_default();
    match t.as_str() {
        "inlineStr" => {
            let mut text = String::new();
            let mut f = 0usize;
            while let Some(tp) = seg[f..].find("<t") {
                let ts = f + tp;
                let nb = seg.as_bytes().get(ts + 2).copied().unwrap_or(b'>');
                if nb != b'>' && nb != b' ' {
                    f = ts + 2;
                    continue;
                }
                let Some(g) = seg[ts..].find('>') else { break };
                let cs = ts + g + 1;
                let Some(ce) = seg[cs..].find("</t>") else { break };
                text.push_str(&xml_unescape(&seg[cs..cs + ce]));
                f = cs + ce + 4;
            }
            text
        }
        "s" => {
            let idx = seg
                .find("<v>")
                .and_then(|a| seg[a + 3..].find("</v>").map(|b| seg[a + 3..a + 3 + b].trim().to_string()))
                .and_then(|v| v.parse::<usize>().ok());
            idx.and_then(|i| sst.get(i).cloned()).unwrap_or_default()
        }
        _ => seg
            .find("<v>")
            .and_then(|a| seg[a + 3..].find("</v>").map(|b| xml_unescape(&seg[a + 3..a + 3 + b])))
            .unwrap_or_default(),
    }
}

fn cell_number_value(xml: &str, cell: &str) -> f64 {
    let Some((s, e)) = find_cell_range(xml, cell) else {
        return 0.0;
    };
    let seg = &xml[s..e];
    seg.find("<v>")
        .and_then(|a| seg[a + 3..].find("</v>").map(|b| seg[a + 3..a + 3 + b].trim().to_string()))
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(0.0)
}

/// True when a Travel & Mileage data row (`10..34`) contains user input in `B..F` or `G/K/L/M`.
fn travel_row_has_data(xml: &str, row: u32, sst: &[String]) -> bool {
    for col in ["B", "C", "D", "E", "F"] {
        if !cell_text_value(xml, &format!("{col}{row}"), sst).trim().is_empty() {
            return true;
        }
    }
    for col in ["G", "K", "L", "M"] {
        if cell_number_value(xml, &format!("{col}{row}")).abs() > f64::EPSILON {
            return true;
        }
    }
    false
}

fn clear_travel_row(xml: &mut String, row: u32) {
    for col in ["B", "C", "D", "E", "F", "G", "K", "L", "M"] {
        set_cell_blank_keep_style(xml, &format!("{col}{row}"));
    }
    set_cell_number_keep_style(xml, &format!("H{row}"), 1.0);
    set_cell_number_keep_style(xml, &format!("I{row}"), 0.6);
    set_formula_cached(xml, &format!("J{row}"), 0.0);
    set_formula_cached(xml, &format!("N{row}"), 0.0);
}

fn travel_sheets_by_page(sheets: &[WbSheet]) -> BTreeMap<usize, WbSheet> {
    let mut m = BTreeMap::new();
    for s in sheets {
        if let Some(p) = travel_page_index(&s.name) {
            m.insert(p, s.clone());
        }
    }
    m
}

fn next_free_number(entries: &ZipEntries, prefix: &str, suffix: &str) -> u32 {
    let mut max = 0u32;
    for (n, _) in entries {
        if let Some(rest) = n.strip_prefix(prefix) {
            if let Some(num) = rest.strip_suffix(suffix) {
                if let Ok(v) = num.parse::<u32>() {
                    max = max.max(v);
                }
            }
        }
    }
    max + 1
}

fn next_free_number_in_rels(rels_xml: &str) -> u32 {
    let mut max = 0u32;
    let mut from = 0usize;
    while let Some(p) = rels_xml[from..].find("Id=\"rId") {
        let start = from + p + "Id=\"rId".len();
        let digits: String = rels_xml[start..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(v) = digits.parse::<u32>() {
            max = max.max(v);
        }
        from = start;
    }
    max + 1
}

/// Formula summing the Travel total (`N35`) of every `Travel & Mileage*` page.
fn travel_total_formula(pages: &[usize]) -> String {
    pages
        .iter()
        .map(|p| format!("'{}'!N{TRAVEL_TOTAL_ROW}", travel_page_name(*p)))
        .collect::<Vec<_>>()
        .join("+")
}

fn clone_continuation_sheet_xml(src_xml: &str, page: usize) -> String {
    let mut xml = src_xml.to_string();
    for k in 0..TRAVEL_ROWS_PER_PAGE as u32 {
        let r = TRAVEL_FIRST_ROW + k;
        clear_travel_row(&mut xml, r);
        set_cell_number_keep_style(
            &mut xml,
            &format!("A{r}"),
            (page * TRAVEL_ROWS_PER_PAGE) as f64 + k as f64 + 1.0,
        );
    }
    set_formula_cached(&mut xml, &format!("N{TRAVEL_TOTAL_ROW}"), 0.0);
    let first_no = page * TRAVEL_ROWS_PER_PAGE + 1;
    let last_no = first_no + TRAVEL_ROWS_PER_PAGE - 1;
    xml = xml.replace("(CONT.)", &format!("(CONT. {page})"));
    xml = xml.replace("(Cont.)", &format!("(Cont. {page})"));
    let old_range = format!(
        "Items {} to {}",
        TRAVEL_ROWS_PER_PAGE + 1,
        TRAVEL_ROWS_PER_PAGE * 2
    );
    xml = xml.replace(&old_range, &format!("Items {first_no} to {last_no}"));
    xml
}

/// Ensures `required_rows` itemised trips fit cleanly:
/// - `<= 25`: hides `Travel & Mileage (Cont.)` (and any extra continuation pages).
/// - `26..=50`: un-hides `Travel & Mileage (Cont.)`.
/// - `> 50`: duplicates into `Travel & Mileage (Cont. 2)`, `(Cont. 3)`, etc., numbering items
///   sequentially (`51..75`, `76..100`, ...) and updating `Claim Summary` `E16` to sum every
///   `Travel & Mileage*` sheet!
/// Returns the number of active continuation pages required.
pub fn ensure_travel_overflow_sheets(xlsx_path: &Path, required_rows: usize) -> Result<usize, String> {
    let mut entries = read_zip_entries(xlsx_path)?;
    let needed_cont = if required_rows <= TRAVEL_ROWS_PER_PAGE {
        0
    } else {
        (required_rows + TRAVEL_ROWS_PER_PAGE - 1) / TRAVEL_ROWS_PER_PAGE - 1
    };

    let mut wb_xml = entry_string(&entries, "xl/workbook.xml").ok_or("Missing xl/workbook.xml")?;
    let mut rels_xml =
        entry_string(&entries, "xl/_rels/workbook.xml.rels").ok_or("Missing workbook rels")?;
    let mut ct_xml = entry_string(&entries, "[Content_Types].xml").ok_or("Missing [Content_Types].xml")?;

    let sheets = parse_workbook_sheets(&wb_xml, &rels_xml);
    let pages = travel_sheets_by_page(&sheets);
    if !pages.contains_key(&0) {
        return Err("Workbook has no 'Travel & Mileage' sheet.".to_string());
    }

    // 1) Duplicate missing continuation sheets (page 2..=needed_cont)
    let max_existing = *pages.keys().max().unwrap_or(&0);
    if needed_cont > max_existing {
        let template_page = if pages.contains_key(&1) { 1 } else { max_existing };
        if template_page == 0 {
            return Err("Workbook has no 'Travel & Mileage (Cont.)' sheet to duplicate.".to_string());
        }
        let src = pages.get(&template_page).cloned().unwrap();
        let src_xml = entry_string(&entries, &src.path)
            .ok_or_else(|| format!("Missing sheet part {}", src.path))?;
        let src_tag = wb_xml[src.tag_start..src.tag_end].to_string();
        let mut sheet_id_max = 0u32;
        for s in &sheets {
            if let Some(id) = tag_attr(&wb_xml[s.tag_start..s.tag_end], "sheetId")
                .and_then(|v| v.parse::<u32>().ok())
            {
                sheet_id_max = sheet_id_max.max(id);
            }
        }
        for page in (max_existing + 1)..=needed_cont {
            let sheet_no = next_free_number(&entries, "xl/worksheets/sheet", ".xml");
            let new_path = format!("xl/worksheets/sheet{sheet_no}.xml");
            let rid_no = next_free_number_in_rels(&rels_xml);
            let new_rid = format!("rId{rid_no}");
            sheet_id_max += 1;

            set_entry(&mut entries, &new_path, clone_continuation_sheet_xml(&src_xml, page));

            rels_xml = rels_xml.replace(
                "</Relationships>",
                &format!(
                    "<Relationship Id=\"{new_rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{sheet_no}.xml\"/></Relationships>"
                ),
            );
            if !ct_xml.contains(&format!("/xl/worksheets/sheet{sheet_no}.xml")) {
                ct_xml = ct_xml.replace(
                    "</Types>",
                    &format!(
                        "<Override PartName=\"/xl/worksheets/sheet{sheet_no}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/></Types>"
                    ),
                );
            }

            let mut new_tag = remove_tag_attr(&src_tag, "state");
            new_tag = set_tag_attr(&new_tag, "name", &travel_page_name(page));
            new_tag = set_tag_attr(&new_tag, "sheetId", &sheet_id_max.to_string());
            new_tag = set_tag_attr(&new_tag, "r:id", &new_rid);

            let cur_sheets = parse_workbook_sheets(&wb_xml, &rels_xml);
            let cur_pages = travel_sheets_by_page(&cur_sheets);
            let last = cur_pages.values().max_by_key(|s| s.tag_end).cloned().unwrap();
            wb_xml.insert_str(last.tag_end, &new_tag);
        }
    }

    // 2) Visibility: needed continuation pages visible; empty overflow pages hidden
    let cur_sheets = parse_workbook_sheets(&wb_xml, &rels_xml);
    let cur_pages = travel_sheets_by_page(&cur_sheets);
    let mut page_list: Vec<(usize, WbSheet)> =
        cur_pages.iter().map(|(p, s)| (*p, s.clone())).collect();
    page_list.sort_by_key(|(_, s)| std::cmp::Reverse(s.tag_start));
    for (page, s) in &page_list {
        if *page == 0 {
            continue;
        }
        let tag = wb_xml[s.tag_start..s.tag_end].to_string();
        let new_tag = if *page <= needed_cont {
            remove_tag_attr(&tag, "state")
        } else {
            set_tag_attr(&tag, "state", "hidden")
        };
        wb_xml.replace_range(s.tag_start..s.tag_end, &new_tag);
    }

    // 3) Full recalc on load so Excel refreshes every cross-sheet total
    if !wb_xml.contains("fullCalcOnLoad") {
        if let Some(p) = wb_xml.find("<calcPr") {
            wb_xml.insert_str(p + "<calcPr".len(), " fullCalcOnLoad=\"1\"");
        } else {
            wb_xml = wb_xml.replace(
                "</workbook>",
                "<calcPr calcId=\"191029\" fullCalcOnLoad=\"1\"/></workbook>",
            );
        }
    }

    // 4) Claim Summary Travel Total formula sums every Travel & Mileage* sheet
    let final_sheets = parse_workbook_sheets(&wb_xml, &rels_xml);
    let final_pages = travel_sheets_by_page(&final_sheets);
    let page_ids: Vec<usize> = final_pages.keys().copied().collect();
    if let Some(summary) = final_sheets
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(SHEET_SUMMARY))
    {
        if let Some(mut s1) = entry_string(&entries, &summary.path) {
            let formula = travel_total_formula(&page_ids);
            let style =
                cell_style_attr(&s1, SUMMARY_TRAVEL_CELL).unwrap_or_else(|| S_MONEY.to_string());
            let cached = cell_number_value(&s1, SUMMARY_TRAVEL_CELL);
            replace_or_insert_cell(
                &mut s1,
                SUMMARY_TRAVEL_CELL,
                &format!(
                    "<c r=\"{SUMMARY_TRAVEL_CELL}\" s=\"{style}\"><f>{}</f><v>{}</v></c>",
                    xml_text_escape(&formula),
                    fmt_num(cached)
                ),
            );
            set_entry(&mut entries, &summary.path, s1);
        }
    }

    set_entry(&mut entries, "xl/workbook.xml", wb_xml);
    set_entry(&mut entries, "xl/_rels/workbook.xml.rels", rels_xml);
    set_entry(&mut entries, "[Content_Types].xml", ct_xml);
    write_zip_entries_atomic(xlsx_path, &entries)?;
    Ok(needed_cont)
}

/// Inspects populated itemised trips across all `Travel & Mileage*` sheets and updates visibility,
/// overflow duplication, and the `Claim Summary` formula. Returns active continuation sheet count.
pub fn sync_claim_travel_overflow(xlsx_path: &Path) -> Result<usize, String> {
    let entries = read_zip_entries(xlsx_path)?;
    let wb_xml = entry_string(&entries, "xl/workbook.xml").ok_or("Missing xl/workbook.xml")?;
    let rels_xml =
        entry_string(&entries, "xl/_rels/workbook.xml.rels").ok_or("Missing workbook rels")?;
    let sst = entry_string(&entries, "xl/sharedStrings.xml")
        .map(|x| parse_shared_strings(&x))
        .unwrap_or_default();
    let sheets = parse_workbook_sheets(&wb_xml, &rels_xml);
    let pages = travel_sheets_by_page(&sheets);

    let mut highest = 0usize;
    for (page, s) in &pages {
        let Some(xml) = entry_string(&entries, &s.path) else {
            continue;
        };
        for k in 0..TRAVEL_ROWS_PER_PAGE as u32 {
            if travel_row_has_data(&xml, TRAVEL_FIRST_ROW + k, &sst) {
                highest = highest.max(page * TRAVEL_ROWS_PER_PAGE + k as usize + 1);
            }
        }
    }
    ensure_travel_overflow_sheets(xlsx_path, highest)
}

/// Populates itemised trips across `Travel & Mileage` (1..25), `(Cont.)` (26..50), `(Cont. 2)` (51..75), ...
/// duplicating/un-hiding continuation sheets automatically and updating cached totals.
pub fn populate_claim_travel_rows(xlsx_path: &Path, rows: &[ClaimTravelRow]) -> Result<usize, String> {
    let needed_cont = ensure_travel_overflow_sheets(xlsx_path, rows.len())?;
    let mut entries = read_zip_entries(xlsx_path)?;
    let wb_xml = entry_string(&entries, "xl/workbook.xml").ok_or("Missing xl/workbook.xml")?;
    let rels_xml =
        entry_string(&entries, "xl/_rels/workbook.xml.rels").ok_or("Missing workbook rels")?;
    let sheets = parse_workbook_sheets(&wb_xml, &rels_xml);
    let pages = travel_sheets_by_page(&sheets);

    let mut grand_total = 0.0f64;
    for (page, s) in &pages {
        let Some(mut xml) = entry_string(&entries, &s.path) else {
            continue;
        };
        let mut page_total = 0.0f64;
        for k in 0..TRAVEL_ROWS_PER_PAGE {
            let r = TRAVEL_FIRST_ROW + k as u32;
            clear_travel_row(&mut xml, r);
            let idx = page * TRAVEL_ROWS_PER_PAGE + k;
            let Some(row) = rows.get(idx) else { continue };
            let trips = if row.trips <= 0 { 1 } else { row.trips } as f64;
            let rate = if row.rate_rm > 0.0 { row.rate_rm } else { 0.6 };
            set_cell_text_keep_style(&mut xml, &format!("B{r}"), &row.date);
            set_cell_text_keep_style(&mut xml, &format!("C{r}"), &row.time);
            set_cell_text_keep_style(&mut xml, &format!("D{r}"), &row.origin);
            set_cell_text_keep_style(&mut xml, &format!("E{r}"), &row.destination);
            set_cell_text_keep_style(&mut xml, &format!("F{r}"), &row.purpose);
            if row.distance_km > 0.0 {
                set_cell_number_keep_style(&mut xml, &format!("G{r}"), row.distance_km);
            }
            set_cell_number_keep_style(&mut xml, &format!("H{r}"), trips);
            set_cell_number_keep_style(&mut xml, &format!("I{r}"), rate);
            if row.toll_rm != 0.0 {
                set_cell_number_keep_style(&mut xml, &format!("K{r}"), row.toll_rm);
            }
            if row.parking_rm != 0.0 {
                set_cell_number_keep_style(&mut xml, &format!("L{r}"), row.parking_rm);
            }
            if row.meal_rm != 0.0 {
                set_cell_number_keep_style(&mut xml, &format!("M{r}"), row.meal_rm);
            }
            let mileage = round2(row.distance_km * trips * rate);
            let line = round2(mileage + row.toll_rm + row.parking_rm + row.meal_rm);
            set_formula_cached(&mut xml, &format!("J{r}"), mileage);
            set_formula_cached(&mut xml, &format!("N{r}"), line);
            page_total += line;
        }
        let page_total = round2(page_total);
        set_formula_cached(&mut xml, &format!("N{TRAVEL_TOTAL_ROW}"), page_total);
        grand_total += page_total;
        set_entry(&mut entries, &s.path, xml);
    }

    if let Some(summary) = sheets
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(SHEET_SUMMARY))
    {
        if let Some(mut s1) = entry_string(&entries, &summary.path) {
            let grand_total = round2(grand_total);
            set_formula_cached(&mut s1, SUMMARY_TRAVEL_CELL, grand_total);
            let gross = round2(
                grand_total
                    + cell_number_value(&s1, "E17")
                    + cell_number_value(&s1, "E18")
                    + cell_number_value(&s1, "E19"),
            );
            set_formula_cached(&mut s1, "E20", gross);
            let net = round2(gross - cell_number_value(&s1, "E21"));
            set_formula_cached(&mut s1, "E22", net);
            set_entry(&mut entries, &summary.path, s1);
        }
    }

    write_zip_entries_atomic(xlsx_path, &entries)?;
    Ok(needed_cont)
}

fn split_route(raw: Option<&str>) -> (String, String) {
    let s = raw.unwrap_or("").trim();
    if s.is_empty() {
        return (String::new(), String::new());
    }
    for sep in ["->", "\u{2192}", " to ", " - "] {
        if let Some((a, b)) = s.split_once(sep) {
            return (a.trim().to_string(), b.trim().to_string());
        }
    }
    (String::new(), s.to_string())
}

struct CompanySetupInfo {
    name: String,
    reg_no: String,
    address: String,
    phone: String,
    email: String,
    claim_prefix: String,
}

fn load_company_setup_info(conn: &Connection) -> CompanySetupInfo {
    let row = conn.query_row(
        "SELECT COALESCE(company_name, ''), COALESCE(ssm_reg_no, ''),
                COALESCE(address_line1, ''), COALESCE(address_line2, ''), COALESCE(address_line3, ''),
                COALESCE(phone, ''), COALESCE(email, ''), COALESCE(doc_prefix, 'COMP')
         FROM company_profile WHERE id = 1",
        [],
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, String>(7)?,
            ))
        },
    );

    match row {
        Ok((name, reg_no, a1, a2, a3, phone, email, doc_prefix)) => {
            let addr_parts: Vec<&str> = [a1.trim(), a2.trim(), a3.trim()]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect();
            let prefix_clean = doc_prefix.trim().to_uppercase();
            let claim_prefix = if prefix_clean.is_empty() {
                "CLM-COMP-".to_string()
            } else {
                format!("CLM-{prefix_clean}-")
            };
            CompanySetupInfo {
                name: name.trim().to_string(),
                reg_no: reg_no.trim().to_string(),
                address: addr_parts.join(", "),
                phone: phone.trim().to_string(),
                email: email.trim().to_string(),
                claim_prefix,
            }
        }
        Err(_) => CompanySetupInfo {
            name: String::new(),
            reg_no: String::new(),
            address: String::new(),
            phone: String::new(),
            email: String::new(),
            claim_prefix: "CLM-COMP-".to_string(),
        },
    }
}

/// Copies `Templete/Claim_Form_Template.xlsx` to `Claims/<claim_no>_Claim.xlsx`, populates
/// `Claim Summary`, `Travel & Mileage` (with automatic >25-row continuation overflow),
/// `Allowances & Lodging`, `Misc & Purchases`, and `Company Setup` (`B3:B7` from `company_profile`),
/// updates cached formula values, saves `expense_claims.xlsx_path` (relative to `ssm_root`),
/// and returns the absolute path to the generated workbook.
pub fn generate_claim_xlsx(
    conn: &Connection,
    ssm_root: &Path,
    claim_id: i64,
) -> Result<PathBuf, String> {
    let detail = get_expense_claim_detail(conn, claim_id)?;
    let claim = &detail.claim;

    let tpl_path = ensure_claim_template_exists(ssm_root)?;
    let claims_dir = ssm_root.join("Claims");
    fs::create_dir_all(&claims_dir)
        .map_err(|e| format!("Failed to create Claims directory: {e}"))?;

    let filename = format!("{}_Claim.xlsx", sanitize_filename(&claim.claim_no));
    let dest_path = claims_dir.join(&filename);
    fs::copy(&tpl_path, &dest_path).map_err(|e| {
        format!(
            "Failed to copy claim template {} -> {}: {e}",
            tpl_path.display(),
            dest_path.display()
        )
    })?;

    // Partition items by category; if a legacy DB row has header totals but zero line items,
    // synthesize clean summary rows so the generated workbook always matches SQLite totals.
    let mut travel_items: Vec<ExpenseClaimItemRecord> = Vec::new();
    let mut allow_items: Vec<ExpenseClaimItemRecord> = Vec::new();
    let mut misc_items: Vec<ExpenseClaimItemRecord> = Vec::new();

    for it in &detail.items {
        match it.category.as_str() {
            "TRAVEL" => travel_items.push(it.clone()),
            "SUBSISTENCE_LODGING" | "ENTERTAINMENT" => allow_items.push(it.clone()),
            _ => misc_items.push(it.clone()),
        }
    }

    if detail.items.is_empty() {
        let make_synth = |cat: &str, purpose: &str, amt: i64| ExpenseClaimItemRecord {
            id: 0,
            claim_id: claim.id,
            line_order: 1,
            category: cat.to_string(),
            item_date: Some(claim.submission_date.clone()),
            vendor_or_route: None,
            purpose: purpose.to_string(),
            distance_km: None,
            trip_multiplier: 1,
            rate_sen_per_km: 60,
            toll_sen: 0,
            parking_sen: 0,
            allowance_sen: 0,
            receipt_no: None,
            inventory_item_id: None,
            restock_qty: 0.0,
            amount_sen: amt,
        };
        if claim.travel_sen > 0 {
            travel_items.push(make_synth("TRAVEL", "Travel, Mileage, Toll & Parking", claim.travel_sen));
        }
        if claim.subsistence_lodging_sen > 0 {
            allow_items.push(make_synth(
                "SUBSISTENCE_LODGING",
                "Outstation Subsistence & Lodging",
                claim.subsistence_lodging_sen,
            ));
        }
        if claim.entertainment_sen > 0 {
            allow_items.push(make_synth(
                "ENTERTAINMENT",
                "Client Entertainment",
                claim.entertainment_sen,
            ));
        }
        if claim.misc_stock_sen > 0 {
            misc_items.push(make_synth(
                "MISC_STOCK",
                "Miscellaneous & Stock Purchases",
                claim.misc_stock_sen,
            ));
        }
    }

    // 1) Populate Travel & Mileage (+ automatic >25 row continuation sheets)
    let mut explicit_zero_rate_indices: Vec<usize> = Vec::new();
    let travel_rows: Vec<ClaimTravelRow> = travel_items
        .iter()
        .enumerate()
        .map(|(idx, it)| {
            let (origin, destination) = split_route(it.vendor_or_route.as_deref());
            let km = it.distance_km.unwrap_or(0.0).max(0.0);
            let trips = it.trip_multiplier.max(1);
            let rate_rm = it.rate_sen_per_km.max(0) as f64 / 100.0;
            let toll_rm = it.toll_sen.max(0) as f64 / 100.0;
            let parking_rm = it.parking_sen.max(0) as f64 / 100.0;
            let mut meal_rm = it.allowance_sen.max(0) as f64 / 100.0;

            if km > 0.0 && it.rate_sen_per_km == 0 {
                explicit_zero_rate_indices.push(idx);
            }
            // PDF-imported summary travel row (no breakdown components, only total amount_sen)
            if km <= 0.0 && it.toll_sen == 0 && it.parking_sen == 0 && it.allowance_sen == 0 && it.amount_sen > 0 {
                meal_rm = it.amount_sen as f64 / 100.0;
            }

            ClaimTravelRow {
                date: it
                    .item_date
                    .clone()
                    .unwrap_or_else(|| claim.submission_date.clone()),
                time: String::new(),
                origin,
                destination,
                purpose: it.purpose.clone(),
                distance_km: km,
                trips,
                rate_rm,
                toll_rm,
                parking_rm,
                meal_rm,
            }
        })
        .collect();

    populate_claim_travel_rows(&dest_path, &travel_rows)?;

    // 2) Patch remaining sheets (explicit 0-rate travel adjustments, Allowances & Lodging,
    //    Misc & Purchases, Company Setup B3:B7, and Claim Summary metadata + cached totals)
    let mut entries = read_zip_entries(&dest_path)?;
    let wb_xml = entry_string(&entries, "xl/workbook.xml").ok_or("Missing xl/workbook.xml")?;
    let rels_xml =
        entry_string(&entries, "xl/_rels/workbook.xml.rels").ok_or("Missing workbook rels")?;
    let sheets = parse_workbook_sheets(&wb_xml, &rels_xml);

    let claimant_banner = format!(
        "Claimant  \u{2022}  {}",
        if claim.claimant_name.trim().is_empty() {
            "\u{2014}"
        } else {
            claim.claimant_name.trim()
        }
    );
    let period_banner = format!(
        "Period  \u{2022}  {}",
        if claim.claim_period.trim().is_empty() {
            "\u{2014}"
        } else {
            claim.claim_period.trim()
        }
    );

    // 2a) Update Travel banners & handle any explicit 0.00 RM/km rate rows
    let travel_pages = travel_sheets_by_page(&sheets);
    let mut grand_travel_rm = 0.0f64;
    for (page, sheet) in &travel_pages {
        if let Some(mut xml) = entry_string(&entries, &sheet.path) {
            set_formula_cached_str(&mut xml, "A5", &claimant_banner);
            set_formula_cached_str(&mut xml, "F5", &period_banner);

            let mut page_dirty = false;
            for &idx in &explicit_zero_rate_indices {
                if idx / TRAVEL_ROWS_PER_PAGE == *page {
                    let k = idx % TRAVEL_ROWS_PER_PAGE;
                    let r = TRAVEL_FIRST_ROW + k as u32;
                    let row = &travel_rows[idx];
                    set_cell_number_keep_style(&mut xml, &format!("I{r}"), 0.0);
                    set_formula_cached(&mut xml, &format!("J{r}"), 0.0);
                    let line = round2(row.toll_rm + row.parking_rm + row.meal_rm);
                    set_formula_cached(&mut xml, &format!("N{r}"), line);
                    page_dirty = true;
                }
            }
            if page_dirty {
                let mut page_sum = 0.0f64;
                for k in 0..TRAVEL_ROWS_PER_PAGE as u32 {
                    page_sum += cell_number_value(&xml, &format!("N{}", TRAVEL_FIRST_ROW + k));
                }
                let page_sum = round2(page_sum);
                set_formula_cached(&mut xml, &format!("N{TRAVEL_TOTAL_ROW}"), page_sum);
                grand_travel_rm += page_sum;
            } else {
                grand_travel_rm += cell_number_value(&xml, &format!("N{TRAVEL_TOTAL_ROW}"));
            }
            set_entry(&mut entries, &sheet.path, xml);
        }
    }
    let grand_travel_rm = round2(grand_travel_rm);

    // 2b) Populate Allowances & Lodging (Form SC 2 / SC 3 / SC 4, rows 10..29)
    let mut allow_h_total = 0.0f64;
    let mut allow_i_total = 0.0f64;
    let mut allow_j_total = 0.0f64;
    if let Some(allow_sheet) = sheets
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(SHEET_ALLOW))
    {
        if let Some(mut xml) = entry_string(&entries, &allow_sheet.path) {
            set_formula_cached_str(&mut xml, "A5", &claimant_banner);
            set_formula_cached_str(&mut xml, "F5", &period_banner);

            const MAX_ALLOW_ROWS: usize = 20;
            for k in 0..MAX_ALLOW_ROWS {
                let r = 10 + k as u32;
                let Some(it) = allow_items.get(k) else { break };
                let is_overflow_last = k == MAX_ALLOW_ROWS - 1 && allow_items.len() > MAX_ALLOW_ROWS;
                let date_str = it
                    .item_date
                    .as_deref()
                    .unwrap_or(&claim.submission_date);
                set_cell_text_keep_style(&mut xml, &format!("B{r}"), date_str);
                set_cell_text_keep_style(&mut xml, &format!("E{r}"), it.vendor_or_route.as_deref().unwrap_or(""));
                let purpose = if is_overflow_last {
                    format!("{} (+{} more)", it.purpose, allow_items.len() - MAX_ALLOW_ROWS)
                } else {
                    it.purpose.clone()
                };
                set_cell_text_keep_style(&mut xml, &format!("F{r}"), &purpose);
                set_cell_text_keep_style(&mut xml, &format!("K{r}"), it.receipt_no.as_deref().unwrap_or(""));

                let mut sub_rm = 0.0f64;
                let mut lodg_rm = 0.0f64;
                let mut ent_rm = 0.0f64;

                let slice: &[ExpenseClaimItemRecord] = if is_overflow_last {
                    &allow_items[k..]
                } else {
                    std::slice::from_ref(it)
                };
                for entry in slice {
                    if entry.category == "ENTERTAINMENT" {
                        ent_rm += entry.amount_sen.max(0) as f64 / 100.0;
                    } else if entry.allowance_sen > 0 && entry.amount_sen > entry.allowance_sen {
                        sub_rm += entry.allowance_sen as f64 / 100.0;
                        lodg_rm += (entry.amount_sen - entry.allowance_sen) as f64 / 100.0;
                    } else {
                        sub_rm += entry.amount_sen.max(0) as f64 / 100.0;
                    }
                }
                sub_rm = round2(sub_rm);
                lodg_rm = round2(lodg_rm);
                ent_rm = round2(ent_rm);

                if sub_rm > 0.0 {
                    set_cell_number_keep_style(&mut xml, &format!("D{r}"), 1.0);
                    set_cell_number_keep_style(&mut xml, &format!("G{r}"), sub_rm);
                    set_formula_cached(&mut xml, &format!("H{r}"), sub_rm);
                }
                if lodg_rm > 0.0 {
                    set_cell_number_keep_style(&mut xml, &format!("I{r}"), lodg_rm);
                }
                if ent_rm > 0.0 {
                    set_cell_number_keep_style(&mut xml, &format!("J{r}"), ent_rm);
                }
                let line_rm = round2(sub_rm + lodg_rm + ent_rm);
                set_formula_cached(&mut xml, &format!("L{r}"), line_rm);

                allow_h_total += sub_rm;
                allow_i_total += lodg_rm;
                allow_j_total += ent_rm;
            }

            allow_h_total = round2(allow_h_total);
            allow_i_total = round2(allow_i_total);
            allow_j_total = round2(allow_j_total);
            let allow_l_total = round2(allow_h_total + allow_i_total + allow_j_total);
            set_formula_cached(&mut xml, "H30", allow_h_total);
            set_formula_cached(&mut xml, "I30", allow_i_total);
            set_formula_cached(&mut xml, "J30", allow_j_total);
            set_formula_cached(&mut xml, "L30", allow_l_total);
            set_entry(&mut entries, &allow_sheet.path, xml);
        }
    }

    // 2c) Populate Misc & Purchases (Form SC 5, rows 10..29)
    let mut misc_total_rm = 0.0f64;
    if let Some(misc_sheet) = sheets
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(SHEET_MISC))
    {
        if let Some(mut xml) = entry_string(&entries, &misc_sheet.path) {
            set_formula_cached_str(&mut xml, "A5", &claimant_banner);
            set_formula_cached_str(&mut xml, "D5", &period_banner);

            const MAX_MISC_ROWS: usize = 20;
            for k in 0..MAX_MISC_ROWS {
                let r = 10 + k as u32;
                let Some(it) = misc_items.get(k) else { break };
                let is_overflow_last = k == MAX_MISC_ROWS - 1 && misc_items.len() > MAX_MISC_ROWS;
                let date_str = it
                    .item_date
                    .as_deref()
                    .unwrap_or(&claim.submission_date);
                set_cell_text_keep_style(&mut xml, &format!("B{r}"), date_str);
                set_cell_text_keep_style(&mut xml, &format!("C{r}"), it.vendor_or_route.as_deref().unwrap_or(""));
                let purpose = if is_overflow_last {
                    format!("{} (+{} more)", it.purpose, misc_items.len() - MAX_MISC_ROWS)
                } else {
                    it.purpose.clone()
                };
                set_cell_text_keep_style(&mut xml, &format!("D{r}"), &purpose);

                if let Some(inv_id) = it.inventory_item_id {
                    if let Ok(sku) = conn.query_row(
                        "SELECT sku FROM inventory_items WHERE id = ?1",
                        params![inv_id],
                        |row| row.get::<_, String>(0),
                    ) {
                        set_cell_text_keep_style(&mut xml, &format!("E{r}"), &sku);
                    }
                }
                if it.restock_qty > 0.0 {
                    set_cell_number_keep_style(&mut xml, &format!("F{r}"), it.restock_qty);
                }

                let amt_rm = if is_overflow_last {
                    round2(
                        misc_items[k..]
                            .iter()
                            .map(|x| x.amount_sen.max(0) as f64 / 100.0)
                            .sum(),
                    )
                } else {
                    round2(it.amount_sen.max(0) as f64 / 100.0)
                };
                set_cell_number_keep_style(&mut xml, &format!("G{r}"), amt_rm);
                set_cell_text_keep_style(&mut xml, &format!("H{r}"), it.receipt_no.as_deref().unwrap_or(""));
                misc_total_rm += amt_rm;
            }

            misc_total_rm = round2(misc_total_rm);
            set_formula_cached(&mut xml, "G30", misc_total_rm);
            set_entry(&mut entries, &misc_sheet.path, xml);
        }
    }

    // 2d) Populate Company Setup B3:B8 from company_profile (zero hardcoded PII)
    let company = load_company_setup_info(conn);
    if let Some(setup_sheet) = sheets
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(SHEET_SETUP))
    {
        if let Some(mut xml) = entry_string(&entries, &setup_sheet.path) {
            set_cell_text_keep_style(&mut xml, "B3", &company.name);
            set_cell_text_keep_style(&mut xml, "B4", &company.reg_no);
            set_cell_text_keep_style(&mut xml, "B5", &company.address);
            set_cell_text_keep_style(&mut xml, "B6", &company.phone);
            set_cell_text_keep_style(&mut xml, "B7", &company.email);
            set_cell_text_keep_style(&mut xml, "B8", &company.claim_prefix);
            set_entry(&mut entries, &setup_sheet.path, xml);
        }
    }

    // 2e) Populate Claim Summary metadata + cached company header + cached financial totals
    if let Some(summary_sheet) = sheets
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(SHEET_SUMMARY))
    {
        if let Some(mut s1) = entry_string(&entries, &summary_sheet.path) {
            // Company identity cached formula values (C1:C4)
            let c1 = if company.name.is_empty() {
                "Company Name (Set in Company Setup)".to_string()
            } else {
                company.name.clone()
            };
            let c2 = if company.reg_no.is_empty() {
                String::new()
            } else {
                format!("Reg. No. {}", company.reg_no)
            };
            let c4 = match (company.phone.is_empty(), company.email.is_empty()) {
                (true, true) => String::new(),
                (false, true) => format!("Tel: {}", company.phone),
                (true, false) => format!("Email: {}", company.email),
                (false, false) => format!("Tel: {}  |  Email: {}", company.phone, company.email),
            };
            set_formula_cached_str(&mut s1, "C1", &c1);
            set_formula_cached_str(&mut s1, "C2", &c2);
            set_formula_cached_str(&mut s1, "C3", &company.address);
            set_formula_cached_str(&mut s1, "C4", &c4);

            // Claimant metadata cells
            set_cell_text_keep_style(&mut s1, "C9", &claim.claim_no);
            set_cell_text_keep_style(&mut s1, "E9", &claim.submission_date);
            set_cell_text_keep_style(&mut s1, "C10", &claim.claimant_name);
            set_cell_text_keep_style(&mut s1, "E10", &claim.claim_period);
            set_cell_text_keep_style(
                &mut s1,
                "C11",
                claim.staff_id_or_position.as_deref().unwrap_or(""),
            );
            set_cell_text_keep_style(&mut s1, "E11", claim.department.as_deref().unwrap_or(""));
            set_cell_text_keep_style(&mut s1, "C13", claim.payout_bank.as_deref().unwrap_or(""));
            set_cell_text_keep_style(
                &mut s1,
                "E13",
                claim.payout_account_no.as_deref().unwrap_or(""),
            );

            // Summary amounts + cached formula totals
            let sub_lodg_rm = round2(allow_h_total + allow_i_total);
            let ent_rm = allow_j_total;
            let gross_rm = round2(grand_travel_rm + sub_lodg_rm + ent_rm + misc_total_rm);
            let adv_rm = round2(claim.advance_deduction_sen.max(0) as f64 / 100.0);
            let net_rm = round2(gross_rm - adv_rm);

            set_formula_cached(&mut s1, "E16", grand_travel_rm);
            set_formula_cached(&mut s1, "E17", sub_lodg_rm);
            set_formula_cached(&mut s1, "E18", ent_rm);
            set_formula_cached(&mut s1, "E19", misc_total_rm);
            set_formula_cached(&mut s1, "E20", gross_rm);
            set_cell_number_keep_style(&mut s1, "E21", adv_rm);
            set_formula_cached(&mut s1, "E22", net_rm);

            set_entry(&mut entries, &summary_sheet.path, s1);
        }
    }

    write_zip_entries_atomic(&dest_path, &entries)?;

    let rel_path = format!("Claims/{filename}");
    conn.execute(
        "UPDATE expense_claims SET xlsx_path = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
        params![rel_path, claim_id],
    )
    .map_err(|e| format!("Failed to save expense_claims.xlsx_path for claim #{claim_id}: {e}"))?;

    Ok(dest_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_database;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_root(tag: &str) -> PathBuf {
        let ts = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("ferrodesk_claims_{tag}_{ts}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_generate_claim_template_xlsx_valid() {
        let root = make_temp_root("tpl");
        let path = ensure_claim_template_exists(&root).unwrap();
        assert!(path.is_file());
        let file = File::open(&path).unwrap();
        let mut z = zip::ZipArchive::new(file).unwrap();
        for req in [
            "xl/workbook.xml",
            "xl/styles.xml",
            "xl/worksheets/sheet1.xml",
            "xl/worksheets/sheet2.xml",
            "xl/worksheets/sheet3.xml",
            "xl/worksheets/sheet4.xml",
            "xl/worksheets/sheet5.xml",
            "xl/worksheets/sheet6.xml",
            "docProps/core.xml",
        ] {
            assert!(z.by_name(req).is_ok(), "Missing {req}");
        }

        let mut wb = String::new();
        z.by_name("xl/workbook.xml").unwrap().read_to_string(&mut wb).unwrap();
        for name in [
            "Claim Summary",
            "Travel &amp; Mileage",
            "Travel &amp; Mileage (Cont.)",
            "Allowances &amp; Lodging",
            "Misc &amp; Purchases",
            "Company Setup",
        ] {
            assert!(wb.contains(name), "Missing sheet {name} in workbook.xml");
        }

        let mut styles = String::new();
        z.by_name("xl/styles.xml").unwrap().read_to_string(&mut styles).unwrap();
        assert!(styles.contains("#,##0.00"));
        assert!(styles.contains("yyyy-mm-dd"));
        assert!(styles.contains("wrapText=\"1\""));
        assert!(styles.contains("style=\"dashed\""));
        assert!(styles.contains("style=\"double\""));

        let mut s1 = String::new();
        z.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut s1).unwrap();
        assert!(s1.contains("paperSize=\"9\" orientation=\"portrait\" fitToWidth=\"1\" fitToHeight=\"1\""));
        assert!(s1.contains("<pageSetUpPr fitToPage=\"1\"/>"));
        assert!(s1.contains("<mergeCell ref=\"A1:B4\"/>"), "Missing logo placeholder A1:B4");
        assert!(s1.contains("'Travel &amp; Mileage'!N35+'Travel &amp; Mileage (Cont.)'!N35"));
        assert!(s1.contains("'Allowances &amp; Lodging'!H30+'Allowances &amp; Lodging'!I30"));
        assert!(s1.contains("'Allowances &amp; Lodging'!J30"));
        assert!(s1.contains("'Misc &amp; Purchases'!G30"));
        assert!(s1.contains("SUM(E16:E19)"));
        assert!(s1.contains("E20-E21"));

        let mut s2 = String::new();
        z.by_name("xl/worksheets/sheet2.xml").unwrap().read_to_string(&mut s2).unwrap();
        assert!(s2.contains("paperSize=\"9\" orientation=\"landscape\" fitToWidth=\"1\" fitToHeight=\"1\""));
        assert!(s2.contains("<mergeCell ref=\"A1:B3\"/>"));
        assert!(s2.contains("SUM(N10:N34)"), "Travel sum must include row 10 (no skipped first row)");
        assert!(!s2.contains("#VALUE!"));

        let mut s3 = String::new();
        z.by_name("xl/worksheets/sheet3.xml").unwrap().read_to_string(&mut s3).unwrap();
        assert!(s3.contains("paperSize=\"9\" orientation=\"landscape\" fitToWidth=\"1\" fitToHeight=\"1\""));
        assert!(s3.contains("SUM(N10:N34)"));
        assert!(s3.contains("<v>26</v>"));

        let mut s4 = String::new();
        z.by_name("xl/worksheets/sheet4.xml").unwrap().read_to_string(&mut s4).unwrap();
        assert!(s4.contains("paperSize=\"9\" orientation=\"landscape\" fitToWidth=\"1\" fitToHeight=\"1\""));
        assert!(s4.contains("SUM(H10:H29)"));
        assert!(s4.contains("SUM(I10:I29)"));
        assert!(s4.contains("SUM(J10:J29)"));
        assert!(s4.contains("SUM(L10:L29)"));

        let mut s5 = String::new();
        z.by_name("xl/worksheets/sheet5.xml").unwrap().read_to_string(&mut s5).unwrap();
        assert!(s5.contains("paperSize=\"9\" orientation=\"landscape\" fitToWidth=\"1\" fitToHeight=\"1\""));
        assert!(s5.contains("SUM(G10:G29)"));

        let mut s6 = String::new();
        z.by_name("xl/worksheets/sheet6.xml").unwrap().read_to_string(&mut s6).unwrap();
        assert!(s6.contains("paperSize=\"9\" orientation=\"portrait\" fitToWidth=\"1\" fitToHeight=\"1\""));

        // Strict ZERO-PII check across every XML part
        let all_xml = format!("{wb}{styles}{s1}{s2}{s3}{s4}{s5}{s6}").to_uppercase();
        for forbidden in ["ELVIRA", "SYMMID", "ADHAM", "ADMNZ", "HELMI", "RINCHING", "LOMBONG"] {
            assert!(!all_xml.contains(forbidden), "PII token leaked into template: {forbidden}");
        }

        if let Ok(target_root) = std::env::var("FERRODESK_WRITE_CLAIM_TEMPLATE_ROOT") {
            let created = regenerate_claim_template(Path::new(&target_root)).unwrap();
            assert!(created.is_file());
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_travel_overflow_duplication_and_summary_formula() {
        let root = make_temp_root("overflow");
        let path = ensure_claim_template_exists(&root).unwrap();

        let make_rows = |count: usize| -> Vec<ClaimTravelRow> {
            (1..=count)
                .map(|i| ClaimTravelRow {
                    date: format!("2026-12-{:02}", ((i - 1) % 28) + 1),
                    time: "09:00".to_string(),
                    origin: "Office".to_string(),
                    destination: format!("Site {i}"),
                    purpose: format!("Inspection #{i}"),
                    distance_km: 10.0,
                    trips: 2,
                    rate_rm: 0.60,
                    toll_rm: 3.0,
                    parking_rm: 2.0,
                    meal_rm: 0.0,
                })
                .collect()
        };

        // 1) 8 rows -> 0 continuation sheets needed; Cont. is hidden in workbook.xml
        assert_eq!(populate_claim_travel_rows(&path, &make_rows(8)).unwrap(), 0);
        assert_eq!(sync_claim_travel_overflow(&path).unwrap(), 0);
        {
            let entries = read_zip_entries(&path).unwrap();
            let wb = entry_string(&entries, "xl/workbook.xml").unwrap();
            assert!(wb.contains("name=\"Travel &amp; Mileage (Cont.)\""));
            assert!(wb.contains("state=\"hidden\""));
        }

        // 2) 32 rows -> 1 continuation sheet active (un-hidden)
        assert_eq!(populate_claim_travel_rows(&path, &make_rows(32)).unwrap(), 1);
        assert_eq!(sync_claim_travel_overflow(&path).unwrap(), 1);
        {
            let entries = read_zip_entries(&path).unwrap();
            let wb = entry_string(&entries, "xl/workbook.xml").unwrap();
            assert!(!wb.contains("state=\"hidden\""), "Cont. sheet must be un-hidden for 32 rows");
        }

        // 3) 52 rows -> duplicates Travel & Mileage (Cont. 2) (items 51..75) & updates Claim Summary E16
        assert_eq!(populate_claim_travel_rows(&path, &make_rows(52)).unwrap(), 2);
        assert_eq!(sync_claim_travel_overflow(&path).unwrap(), 2);
        {
            let entries = read_zip_entries(&path).unwrap();
            let wb = entry_string(&entries, "xl/workbook.xml").unwrap();
            assert!(wb.contains("name=\"Travel &amp; Mileage (Cont. 2)\""));
            let s1 = entry_string(&entries, "xl/worksheets/sheet1.xml").unwrap();
            assert!(
                s1.contains("'Travel &amp; Mileage'!N35+'Travel &amp; Mileage (Cont.)'!N35+'Travel &amp; Mileage (Cont. 2)'!N35"),
                "Claim Summary E16 must sum all 3 Travel sheets; got: {s1}"
            );
            // Each row = 10*2*0.60 + 3 + 2 = RM 17.00 -> 52 rows = RM 884.00
            assert!((cell_number_value(&s1, "E16") - 884.0).abs() < 0.01);
            // Check item numbering on Cont. 2 starts at 51
            let rels = entry_string(&entries, "xl/_rels/workbook.xml.rels").unwrap();
            let sheets = parse_workbook_sheets(&wb, &rels);
            let cont2 = sheets
                .iter()
                .find(|s| s.name == "Travel & Mileage (Cont. 2)")
                .expect("Cont. 2 sheet missing");
            let c2_xml = entry_string(&entries, &cont2.path).unwrap();
            assert_eq!(cell_number_value(&c2_xml, "A10") as i64, 51);
            assert_eq!(cell_number_value(&c2_xml, "A34") as i64, 75);
            assert!(c2_xml.contains("Items 51 to 75"));
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_pdf_parse_tally_match_and_mismatch() {
        let matching_pdf = b"%PDF-1.4\n1 0 obj\n<< /Length 260 >>\nstream\nBT\n\
            (CLAIM_NO: CLM-COMP-0042) Tj T*\n\
            (CLAIMANT: Jordan Lee) Tj T*\n\
            (PERIOD: 2026-12) Tj T*\n\
            (TRAVEL_TOTAL: RM 350.00) Tj T*\n\
            (SUBSISTENCE_TOTAL: RM 120.00) Tj T*\n\
            (ENTERTAINMENT_TOTAL: RM 0.00) Tj T*\n\
            (MISC_TOTAL: RM 85.50) Tj T*\n\
            (LESS_ADVANCE: RM 100.00) Tj T*\n\
            (NET_PAYABLE: RM 455.50) Tj T*\nET\nendstream\nendobj\n%%EOF";

        let root = make_temp_root("match");
        let conn = init_database(&root).unwrap();
        let rec = ingest_pdf_bytes_into_db(&root, &conn, "claim_form.pdf", matching_pdf)
            .unwrap()
            .expect("should import");
        assert_eq!(rec.claim_no, "CLM-COMP-0042");
        assert_eq!(rec.tally_status, "VERIFIED_MATCH");
        assert_eq!(rec.computed_net_sen, 45550);
        assert_eq!(rec.tally_diff_sen, 0);

        // Duplicate must be skipped
        let dup = ingest_pdf_bytes_into_db(&root, &conn, "claim_form.pdf", matching_pdf).unwrap();
        assert!(dup.is_none());

        // Mismatch case
        let mismatch_pdf = b"%PDF-1.4\n1 0 obj\n<< /Length 220 >>\nstream\nBT\n\
            (CLAIM_NO: CLM-COMP-0043) Tj T*\n\
            (CLAIMANT: Morgan Tay) Tj T*\n\
            (TRAVEL_TOTAL: RM 200.00) Tj T*\n\
            (MISC_TOTAL: RM 50.00) Tj T*\n\
            (LESS_ADVANCE: RM 50.00) Tj T*\n\
            (NET_PAYABLE: RM 250.00) Tj T*\nET\nendstream\nendobj\n%%EOF";
        let bad = ingest_pdf_bytes_into_db(&root, &conn, "bad_claim.pdf", mismatch_pdf)
            .unwrap()
            .expect("should import flagged");
        assert_eq!(bad.tally_status, "MISMATCH_FLAGGED");
        assert_eq!(bad.computed_net_sen, 20000);
        assert_eq!(bad.stated_net_sen, 25000);
        assert_eq!(bad.tally_diff_sen, 5000);

        // Multi-line Excel PDF layout matching the 6-sheet Claim Summary structure
        let excel_style_text = "\
            CLAIM_NO:\nCLM-COMP-0099\nSUBMISSION_DATE:\n2026-12-30\n\
            CLAIMANT:\nAlex Tan\nPERIOD:\n2026-12\n\
            POSITION:\nField Support Engineer\nDEPARTMENT:\nOperations\n\
            1\nTravelling, Mileage, Toll & Parking Claim\nForm SC 1\nTRAVEL_TOTAL \u{2014} Travel & Mileage (+ Cont.)\n320.40\n\
            2\nOutstation Subsistence & Lodging Claim\nForm SC 2/3\nSUBSISTENCE_TOTAL \u{2014} Allowances & Lodging\n450.00\n\
            3\nClient Entertainment Claim\nForm SC 4\nENTERTAINMENT_TOTAL \u{2014} Allowances & Lodging\n185.00\n\
            4\nMiscellaneous & Stock Purchases Claim\nForm SC 5\nMISC_TOTAL \u{2014} Misc & Purchases\n94.60\n\
            Gross Claim Subtotal\nAuto Sum\nGROSS_TOTAL\n1,050.00\n\
            Less: Cash Advance Received (Voucher No: PV-012)\nManual Input\nLESS_ADVANCE\n100.00\n\
            Net Payable Reimbursement\nGross - Advance\nNET_PAYABLE\n950.00\n";
        let parsed = parse_claim_pdf_text(excel_style_text, "sample_normal.pdf");
        assert_eq!(parsed.claim_no.as_deref(), Some("CLM-COMP-0099"));
        assert_eq!(parsed.claimant_name, "Alex Tan");
        assert_eq!(parsed.staff_id_or_position.as_deref(), Some("Field Support Engineer"));
        assert_eq!(parsed.department.as_deref(), Some("Operations"));
        assert_eq!(parsed.claim_period, "2026-12");
        assert_eq!(parsed.submission_date, "2026-12-30");
        assert_eq!(parsed.travel_sen, 32040);
        assert_eq!(parsed.subsistence_lodging_sen, 45000);
        assert_eq!(parsed.entertainment_sen, 18500);
        assert_eq!(parsed.misc_stock_sen, 9460);
        assert_eq!(parsed.advance_deduction_sen, 10000);
        assert_eq!(parsed.stated_net_sen, 95000);
        let (_, _, status, diff, _) = evaluate_claim_tally(
            parsed.travel_sen,
            parsed.subsistence_lodging_sen,
            parsed.entertainment_sen,
            parsed.misc_stock_sen,
            parsed.advance_deduction_sen,
            parsed.stated_net_sen,
        );
        assert_eq!(status, "VERIFIED_MATCH");
        assert_eq!(diff, 0);

        // Real Excel COM PDF stream layout (unmerged metadata rows + US date + inline amounts)
        let real_excel_text = "\
            CLAIM_NO: CLM-COMP-0001 SUBMISSION_DATE: 12/30/2026\n\
            CLAIMANT: Alex Tan PERIOD: 2026-12\n\
            POSITION / STAFF ID: Field Support Engineer DEPARTMENT: Operations\n\
            PAYOUT BANK: Sample Bank Berhad ACCOUNT NO: 1234-5678-9012\n\
            1 Travelling, Mileage, Toll & Parking Claim Form SC 1 TRAVEL_TOTAL \u{2014} Mileage 427.60\n\
            2 Outstation Subsistence & Lodging Claim Form SC 2/3 SUBSISTENCE_TOTAL \u{2014} Lodging 655.00\n\
            3 Client Entertainment Claim Form SC 4 ENTERTAINMENT_TOTAL \u{2014} Client 145.50\n\
            4 Miscellaneous & Stock Purchases Claim Form SC 5 MISC_TOTAL \u{2014} Misc & Stock 186.50\n\
            Gross Claim Subtotal Auto Sum GROSS_TOTAL 1,414.60\n\
            Less: Cash Advance Received (Voucher No: ________) Manual Input LESS_ADVANCE 100.00\n\
            Net Payable Reimbursement Gross - Advance NET_PAYABLE 1,314.60\n";
        let parsed2 = parse_claim_pdf_text(real_excel_text, "sample_normal.pdf");
        assert_eq!(parsed2.claim_no.as_deref(), Some("CLM-COMP-0001"));
        assert_eq!(parsed2.claimant_name, "Alex Tan");
        assert_eq!(parsed2.staff_id_or_position.as_deref(), Some("Field Support Engineer"));
        assert_eq!(parsed2.department.as_deref(), Some("Operations"));
        assert_eq!(parsed2.claim_period, "2026-12");
        assert_eq!(parsed2.submission_date, "2026-12-30");
        assert_eq!(parsed2.travel_sen, 42760);
        assert_eq!(parsed2.subsistence_lodging_sen, 65500);
        assert_eq!(parsed2.entertainment_sen, 14550);
        assert_eq!(parsed2.misc_stock_sen, 18650);
        assert_eq!(parsed2.advance_deduction_sen, 10000);
        assert_eq!(parsed2.stated_net_sen, 131460);

        // Approve matched claim -> auto-posts to cashflow_entries
        let approved = approve_and_reimburse_claim(&conn, rec.id, "Finance Admin", "BANK_TRANSFER", Some("REF-123")).unwrap();
        assert_eq!(approved.claim.status, "APPROVED");
        assert!(approved.claim.cashflow_synced);
        let cf_count: i64 = conn.query_row("SELECT COUNT(*) FROM cashflow_entries", [], |r| r.get(0)).unwrap();
        assert_eq!(cf_count, 3); // Travel + Subsistence + Misc

        // PDF ingest also auto-generated Claims/<claim_no>_Claim.xlsx & synced CLM document status to Approved
        assert_eq!(approved.claim.xlsx_path.as_deref(), Some("Claims/CLM-COMP-0042_Claim.xlsx"));
        assert!(root.join("Claims").join("CLM-COMP-0042_Claim.xlsx").is_file());
        let doc_status: String = conn
            .query_row(
                "SELECT status FROM documents WHERE doc_type = 'CLM' AND doc_no = 'CLM-COMP-0042'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(doc_status, "Approved");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_generate_claim_xlsx_custom_rate_overflow_and_company_setup() {
        let root = make_temp_root("gen_xlsx");
        let conn = init_database(&root).unwrap();

        // Populate neutral company profile (zero hardcoded PII)
        conn.execute(
            "UPDATE company_profile
             SET company_name = 'Acme Engineering Sdn Bhd',
                 ssm_reg_no = '202601099999 (999999-X)',
                 address_line1 = '10 Jalan Industri',
                 address_line2 = '40000 Shah Alam',
                 address_line3 = 'Selangor',
                 phone = '03-5555-0100',
                 email = 'accounts@acme.example',
                 doc_prefix = 'ACME'
             WHERE id = 1",
            [],
        )
        .unwrap();

        // Seed a warehouse item so Misc & Purchases SKU lookup is verified
        conn.execute(
            "INSERT INTO inventory_items (sku, name, category, unit, quantity, in_stock_date)
             VALUES ('SKU-ACME-0001', 'Thermal Paste Tube', 'Component', 'pcs', 5, '2026-12-01')",
            [],
        )
        .unwrap();
        let inv_id = conn.last_insert_rowid();

        // Build 27 travel items (>25 -> overflow Cont. sheet) at custom RM 0.75/km + 1 zero-rate trip,
        // plus Subsistence, Entertainment, and Misc/Stock items.
        let mut items = Vec::new();
        for i in 1..=26 {
            items.push(NewClaimItemInput {
                category: "TRAVEL".to_string(),
                item_date: Some(format!("2026-12-{:02}", ((i - 1) % 28) + 1)),
                vendor_or_route: Some(format!("HQ -> Client Site {i}")),
                purpose: format!("Field visit #{i}"),
                distance_km: Some(20.0),
                trip_multiplier: Some(2),
                rate_sen_per_km: Some(75), // RM 0.75/km -> 20 * 2 * 0.75 = RM 30.00 + RM 4.00 toll = RM 34.00
                toll_sen: Some(400),
                parking_sen: Some(0),
                allowance_sen: Some(0),
                receipt_no: None,
                inventory_item_id: None,
                restock_qty: None,
                amount_sen: 0,
            });
        }
        // Row 27: explicit RM 0.00/km rate with toll RM 5.00 -> RM 5.00
        items.push(NewClaimItemInput {
            category: "TRAVEL".to_string(),
            item_date: Some("2026-12-27".to_string()),
            vendor_or_route: Some("HQ -> Depot".to_string()),
            purpose: "Company van trip (toll only)".to_string(),
            distance_km: Some(15.0),
            trip_multiplier: Some(1),
            rate_sen_per_km: Some(0),
            toll_sen: Some(500),
            parking_sen: Some(0),
            allowance_sen: Some(0),
            receipt_no: None,
            inventory_item_id: None,
            restock_qty: None,
            amount_sen: 0,
        });
        items.push(NewClaimItemInput {
            category: "SUBSISTENCE_LODGING".to_string(),
            item_date: Some("2026-12-12".to_string()),
            vendor_or_route: Some("Hotel Sample Ipoh".to_string()),
            purpose: "Outstation overnight stay".to_string(),
            distance_km: None,
            trip_multiplier: None,
            rate_sen_per_km: None,
            toll_sen: None,
            parking_sen: None,
            allowance_sen: Some(6000),
            receipt_no: Some("HTL-102".to_string()),
            inventory_item_id: None,
            restock_qty: None,
            amount_sen: 21000, // RM 60 subsistence + RM 150 lodging
        });
        items.push(NewClaimItemInput {
            category: "ENTERTAINMENT".to_string(),
            item_date: Some("2026-12-14".to_string()),
            vendor_or_route: Some("Restoran Demo".to_string()),
            purpose: "Client briefing lunch".to_string(),
            distance_km: None,
            trip_multiplier: None,
            rate_sen_per_km: None,
            toll_sen: None,
            parking_sen: None,
            allowance_sen: None,
            receipt_no: Some("ENT-55".to_string()),
            inventory_item_id: None,
            restock_qty: None,
            amount_sen: 12550,
        });
        items.push(NewClaimItemInput {
            category: "MISC_STOCK".to_string(),
            item_date: Some("2026-12-15".to_string()),
            vendor_or_route: Some("PartsMart".to_string()),
            purpose: "Thermal paste restock".to_string(),
            distance_km: None,
            trip_multiplier: None,
            rate_sen_per_km: None,
            toll_sen: None,
            parking_sen: None,
            allowance_sen: None,
            receipt_no: Some("INV-998".to_string()),
            inventory_item_id: Some(inv_id),
            restock_qty: Some(3.0),
            amount_sen: 4500,
        });

        let detail = create_expense_claim(
            &conn,
            &CreateClaimInput {
                claim_no: None,
                claimant_name: "Samira Noor".to_string(),
                staff_id_or_position: Some("Field Technician".to_string()),
                department: Some("Operations".to_string()),
                claim_period: "2026-12".to_string(),
                submission_date: "2026-12-28".to_string(),
                payout_bank: Some("Sample Bank".to_string()),
                payout_account_no: Some("1122-3344".to_string()),
                advance_deduction_sen: 10000, // RM 100.00
                stated_net_sen: None,
                notes: Some("December field claims".to_string()),
                items,
            },
        )
        .unwrap();

        // 26 * 3400 + 500 = 88900 sen (RM 889.00)
        assert_eq!(detail.claim.travel_sen, 88900);
        assert_eq!(detail.claim.subsistence_lodging_sen, 21000);
        assert_eq!(detail.claim.entertainment_sen, 12550);
        assert_eq!(detail.claim.misc_stock_sen, 4500);
        assert_eq!(detail.claim.gross_total_sen, 126950);
        assert_eq!(detail.claim.computed_net_sen, 116950);

        let xlsx_abs = generate_claim_xlsx(&conn, &root, detail.claim.id).unwrap();
        assert!(xlsx_abs.is_file());

        let reloaded = get_expense_claim_detail(&conn, detail.claim.id).unwrap();
        assert_eq!(
            reloaded.claim.xlsx_path.as_deref(),
            Some("Claims/CLM-ACME-0001_Claim.xlsx")
        );

        let entries = read_zip_entries(&xlsx_abs).unwrap();
        let wb = entry_string(&entries, "xl/workbook.xml").unwrap();
        let rels = entry_string(&entries, "xl/_rels/workbook.xml.rels").unwrap();
        let sheets = parse_workbook_sheets(&wb, &rels);

        // >25 travel rows -> Cont. sheet must NOT be hidden
        assert!(
            !wb.contains("state=\"hidden\""),
            "Travel & Mileage (Cont.) must be visible for 27 travel rows"
        );

        let s1 = entry_string(
            &entries,
            &sheets.iter().find(|s| s.name == SHEET_SUMMARY).unwrap().path,
        )
        .unwrap();
        assert_eq!(cell_text_value(&s1, "C9", &[]), "CLM-ACME-0001");
        assert_eq!(cell_text_value(&s1, "C10", &[]), "Samira Noor");
        assert_eq!(cell_text_value(&s1, "E10", &[]), "2026-12");
        assert_eq!(cell_text_value(&s1, "E9", &[]), "2026-12-28");
        assert!((cell_number_value(&s1, "E16") - 889.00).abs() < 0.01);
        assert!((cell_number_value(&s1, "E17") - 210.00).abs() < 0.01);
        assert!((cell_number_value(&s1, "E18") - 125.50).abs() < 0.01);
        assert!((cell_number_value(&s1, "E19") - 45.00).abs() < 0.01);
        assert!((cell_number_value(&s1, "E20") - 1269.50).abs() < 0.01);
        assert!((cell_number_value(&s1, "E21") - 100.00).abs() < 0.01);
        assert!((cell_number_value(&s1, "E22") - 1169.50).abs() < 0.01);
        assert!(s1.contains("Acme Engineering Sdn Bhd"));

        // Verify custom rate 0.75 on Travel & Mileage row 10, and explicit 0.0 rate on Cont. row 11
        let t1 = entry_string(
            &entries,
            &sheets.iter().find(|s| s.name == SHEET_TRAVEL).unwrap().path,
        )
        .unwrap();
        assert!((cell_number_value(&t1, "I10") - 0.75).abs() < 0.001);
        assert!((cell_number_value(&t1, "J10") - 30.00).abs() < 0.01);
        assert!((cell_number_value(&t1, "N10") - 34.00).abs() < 0.01);

        let t2 = entry_string(
            &entries,
            &sheets.iter().find(|s| s.name == SHEET_TRAVEL_CONT).unwrap().path,
        )
        .unwrap();
        assert!((cell_number_value(&t2, "I11") - 0.0).abs() < 0.001);
        assert!((cell_number_value(&t2, "J11") - 0.0).abs() < 0.001);
        assert!((cell_number_value(&t2, "N11") - 5.0).abs() < 0.01);

        // Verify Company Setup B3:B7 populated from company_profile
        let setup = entry_string(
            &entries,
            &sheets.iter().find(|s| s.name == SHEET_SETUP).unwrap().path,
        )
        .unwrap();
        assert_eq!(cell_text_value(&setup, "B3", &[]), "Acme Engineering Sdn Bhd");
        assert_eq!(cell_text_value(&setup, "B4", &[]), "202601099999 (999999-X)");
        assert_eq!(
            cell_text_value(&setup, "B5", &[]),
            "10 Jalan Industri, 40000 Shah Alam, Selangor"
        );
        assert_eq!(cell_text_value(&setup, "B6", &[]), "03-5555-0100");
        assert_eq!(cell_text_value(&setup, "B7", &[]), "accounts@acme.example");

        // Verify Misc & Purchases SKU lookup
        let misc = entry_string(
            &entries,
            &sheets.iter().find(|s| s.name == SHEET_MISC).unwrap().path,
        )
        .unwrap();
        assert_eq!(cell_text_value(&misc, "E10", &[]), "SKU-ACME-0001");
        assert!((cell_number_value(&misc, "G30") - 45.0).abs() < 0.01);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_claim_document_upsert_idempotency_and_two_way_status_sync() {
        let root = make_temp_root("sync_2way");
        let conn = init_database(&root).unwrap();

        let created = create_expense_claim(
            &conn,
            &CreateClaimInput {
                claim_no: Some("CLM-TEST-0001".to_string()),
                claimant_name: "Nadia Lim".to_string(),
                staff_id_or_position: None,
                department: Some("Sales".to_string()),
                claim_period: "2026-12".to_string(),
                submission_date: "2026-12-20".to_string(),
                payout_bank: None,
                payout_account_no: None,
                advance_deduction_sen: 0,
                stated_net_sen: None,
                notes: None,
                items: vec![NewClaimItemInput {
                    category: "TRAVEL".to_string(),
                    item_date: Some("2026-12-20".to_string()),
                    vendor_or_route: Some("Office -> Client".to_string()),
                    purpose: "Demo visit".to_string(),
                    distance_km: Some(50.0),
                    trip_multiplier: Some(2),
                    rate_sen_per_km: Some(65), // RM 0.65/km -> RM 65.00
                    toll_sen: Some(500),
                    parking_sen: Some(0),
                    allowance_sen: Some(0),
                    receipt_no: None,
                    inventory_item_id: None,
                    restock_qty: None,
                    amount_sen: 0,
                }],
            },
        )
        .unwrap();

        // 1) Backfill sync creates xlsx + CLM row; running again is idempotent and keeps existing xlsx
        let count1 = sync_all_claims_to_documents(&conn, &root).unwrap();
        assert_eq!(count1, 1);
        let xlsx_path = root.join("Claims").join("CLM-TEST-0001_Claim.xlsx");
        assert!(xlsx_path.is_file());
        let marker_mtime = fs::metadata(&xlsx_path).unwrap().modified().unwrap();

        let count2 = sync_all_claims_to_documents(&conn, &root).unwrap();
        assert_eq!(count2, 1);
        let doc_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM documents WHERE doc_type = 'CLM' AND doc_no = 'CLM-TEST-0001'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(doc_count, 1, "Upsert must be idempotent by doc_no");
        assert_eq!(
            fs::metadata(&xlsx_path).unwrap().modified().unwrap(),
            marker_mtime,
            "sync_all_claims_to_documents must not regenerate xlsx when already present"
        );

        let (doc_id, status, total_sen, rel_xlsx): (i64, String, i64, String) = conn
            .query_row(
                "SELECT id, status, total_sen, xlsx_path FROM documents WHERE doc_no = 'CLM-TEST-0001'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(status, "Submitted");
        assert_eq!(total_sen, 7000); // 50*2*65 + 500 = 7000 sen
        assert_eq!(rel_xlsx, "Claims/CLM-TEST-0001_Claim.xlsx");

        // 2) If xlsx is deleted from disk, backfill regenerates it
        fs::remove_file(&xlsx_path).unwrap();
        assert!(!xlsx_path.is_file());
        sync_all_claims_to_documents(&conn, &root).unwrap();
        assert!(xlsx_path.is_file(), "Missing xlsx must be regenerated on sync");

        // 3) FilingsView -> Reject sets expense_claims.status = 'REJECTED'
        conn.execute(
            "UPDATE documents SET status = 'Rejected' WHERE id = ?1",
            params![doc_id],
        )
        .unwrap();
        let rej_msg = sync_document_status_to_claim(&conn, doc_id, "Rejected", "Employer Admin").unwrap();
        assert!(rej_msg.is_some());
        let after_rej = get_expense_claim_detail(&conn, created.claim.id).unwrap();
        assert_eq!(after_rej.claim.status, "REJECTED");

        // 4) FilingsView -> Approve invokes approve_and_reimburse_claim + posts cashflow_entries
        conn.execute(
            "UPDATE documents SET status = 'Approved' WHERE id = ?1",
            params![doc_id],
        )
        .unwrap();
        let app_msg = sync_document_status_to_claim(&conn, doc_id, "Approved", "Employer Admin").unwrap();
        assert!(app_msg.is_some());
        let after_app = get_expense_claim_detail(&conn, created.claim.id).unwrap();
        assert_eq!(after_app.claim.status, "APPROVED");
        assert!(after_app.claim.cashflow_synced);
        assert_eq!(after_app.claim.approved_by.as_deref(), Some("Employer Admin"));
        let cf_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM cashflow_entries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(cf_count, 1);

        // 5) Deleting the claim also removes its CLM document row
        delete_expense_claim(&conn, created.claim.id).unwrap();
        let rem: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM documents WHERE doc_type = 'CLM' AND doc_no = 'CLM-TEST-0001'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rem, 0, "Deleting expense claim must remove its CLM document row");

        let _ = fs::remove_dir_all(&root);
    }
}
