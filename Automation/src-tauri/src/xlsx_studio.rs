use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use chrono::{DateTime, Local};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::excel::{xml_escape, xml_unescape};

pub const ALLOWED_XLSX_FOLDERS: &[&str] = &[
    "Templete",
    "Quatation",
    "Quotations",
    "Invoice",
    "Local Order",
    "Service Order",
];

const MAX_IMPORT_XLSX_BYTES: usize = 25 * 1024 * 1024; // 25 MB

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct XlsxFileEntry {
    pub rel_path: String,
    pub folder: String,
    pub filename: String,
    pub category: String,
    pub size_bytes: u64,
    pub modified_at: String,
    pub sheet_count: usize,
    pub sheet_names: Vec<String>,
    pub is_template: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct XlsxCellData {
    pub cell_ref: String,
    pub row: u32,
    pub col: u32,
    pub value: String,
    pub formula: Option<String>,
    pub cell_type: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct XlsxSheetData {
    pub index: usize,
    pub name: String,
    pub sheet_index: usize,
    pub max_row: u32,
    pub max_col: u32,
    pub cells: Vec<XlsxCellData>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct XlsxWorkbookData {
    pub rel_path: String,
    pub filename: String,
    pub sheets: Vec<XlsxSheetData>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct XlsxCellEdit {
    #[serde(default)]
    pub sheet_name: Option<String>,
    #[serde(default)]
    pub sheet_index: Option<usize>,
    pub cell_ref: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub formula: Option<String>,
    #[serde(default)]
    pub is_formula: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct XlsxSaveResult {
    pub rel_path: String,
    pub cells_updated: usize,
    pub message: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct XlsxSyncResult {
    pub rel_path: String,
    pub synced_target: String,
    pub message: String,
}

#[derive(Clone, Debug)]
struct SheetMeta {
    name: String,
    sheet_id: String,
    zip_path: String,
}

/// Parses an Excel cell reference like `"A1"` or `"AB42"` into 1-indexed `(row, col)`.
pub fn parse_cell_ref(cell_ref: &str) -> Result<(u32, u32, String), String> {
    let clean = cell_ref.trim().to_ascii_uppercase();
    if clean.is_empty() {
        return Err("Cell reference cannot be empty.".to_string());
    }
    let split_idx = clean
        .find(|c: char| c.is_ascii_digit())
        .ok_or_else(|| format!("Invalid cell reference '{cell_ref}': missing row number."))?;
    let col_part = &clean[..split_idx];
    let row_part = &clean[split_idx..];

    if col_part.is_empty()
        || !col_part.chars().all(|c| c.is_ascii_uppercase())
        || row_part.is_empty()
        || !row_part.chars().all(|c| c.is_ascii_digit())
    {
        return Err(format!("Invalid cell reference '{cell_ref}'."));
    }

    let mut col: u32 = 0;
    for b in col_part.bytes() {
        col = col
            .checked_mul(26)
            .and_then(|v| v.checked_add((b - b'A' + 1) as u32))
            .ok_or_else(|| format!("Column overflow in cell reference '{cell_ref}'."))?;
    }
    let row: u32 = row_part
        .parse()
        .map_err(|_| format!("Invalid row number in cell reference '{cell_ref}'."))?;

    if row == 0 || row > 1_048_576 || col == 0 || col > 16_384 {
        return Err(format!("Cell reference '{cell_ref}' is out of Excel bounds."));
    }
    Ok((row, col, clean))
}

/// Validates a relative `.xlsx` path strictly against path traversal, absolute paths, and symlink
/// escape outside `ssm_root`. Only `.xlsx` files inside the 5 allowed SSM folders are accepted.
/// Returns `(absolute_path, normalized_rel_path, folder_name)`.
pub fn validate_xlsx_rel_path(
    ssm_root: &Path,
    rel_path: &str,
) -> Result<(PathBuf, String, String), String> {
    let trimmed = rel_path.trim();
    if trimmed.is_empty() {
        return Err("Relative XLSX path cannot be empty.".to_string());
    }
    if trimmed.contains('\0') {
        return Err("Invalid NUL byte in XLSX path.".to_string());
    }

    let normalized_slashes = trimmed.replace('\\', "/");
    if normalized_slashes.starts_with('/')
        || normalized_slashes.starts_with("./")
        || normalized_slashes.contains(':')
    {
        return Err(format!(
            "Absolute or drive-qualified path is not allowed: '{rel_path}'"
        ));
    }

    let parts: Vec<&str> = normalized_slashes.split('/').collect();
    if parts.len() < 2 {
        return Err(format!(
            "XLSX path must be inside an allowed folder (e.g. 'Templete/file.xlsx'): '{rel_path}'"
        ));
    }

    for part in &parts {
        if part.is_empty() || *part == "." || *part == ".." {
            return Err(format!("Path traversal segment rejected in '{rel_path}'."));
        }
    }

    let folder_raw = parts[0];
    let folder = ALLOWED_XLSX_FOLDERS
        .iter()
        .copied()
        .find(|allowed| allowed.eq_ignore_ascii_case(folder_raw))
        .ok_or_else(|| {
            format!(
                "Folder '{folder_raw}' is not an allowed XLSX directory. Allowed: {}",
                ALLOWED_XLSX_FOLDERS.join(", ")
            )
        })?;

    let filename = *parts.last().unwrap();
    if filename.starts_with("~$") {
        return Err(format!(
            "Temporary Excel lock file cannot be opened: '{filename}'"
        ));
    }
    if !filename.to_ascii_lowercase().ends_with(".xlsx") {
        return Err(format!("Only .xlsx files are allowed: '{rel_path}'"));
    }

    let mut rel_buf = PathBuf::from(folder);
    for seg in &parts[1..] {
        let p = Path::new(seg);
        let mut comps = p.components();
        match (comps.next(), comps.next()) {
            (Some(Component::Normal(_)), None) => rel_buf.push(seg),
            _ => return Err(format!("Unsafe path component '{seg}' in '{rel_path}'.")),
        }
    }

    let abs_path = ssm_root.join(&rel_buf);

    // Symlink / junction escape check against canonicalized workspace root
    if let Ok(canon_root) = ssm_root.canonicalize() {
        let check_target = if abs_path.exists() {
            abs_path.canonicalize().ok()
        } else {
            // Walk up to deepest existing ancestor and ensure it stays inside canon_root
            let mut cur = abs_path.parent();
            let mut resolved = None;
            while let Some(dir) = cur {
                if dir.exists() {
                    resolved = dir.canonicalize().ok();
                    break;
                }
                cur = dir.parent();
            }
            resolved
        };
        if let Some(resolved_path) = check_target {
            if !resolved_path.starts_with(&canon_root) {
                return Err(format!(
                    "Path escapes workspace root via symlink/junction: '{rel_path}'"
                ));
            }
        }
    }

    let mut norm_parts = Vec::with_capacity(parts.len());
    norm_parts.push(folder);
    norm_parts.extend_from_slice(&parts[1..]);
    let normalized_rel = norm_parts.join("/");

    Ok((abs_path, normalized_rel, folder.to_string()))
}

fn validate_allowed_folder(folder: &str) -> Result<&'static str, String> {
    let trimmed = folder.trim();
    ALLOWED_XLSX_FOLDERS
        .iter()
        .copied()
        .find(|f| f.eq_ignore_ascii_case(trimmed))
        .ok_or_else(|| {
            format!(
                "Invalid target folder '{folder}'. Allowed: {}",
                ALLOWED_XLSX_FOLDERS.join(", ")
            )
        })
}

fn sanitize_xlsx_filename(raw: &str) -> Result<String, String> {
    let base = raw
        .trim()
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim();
    if base.is_empty() || base == "." || base == ".." {
        return Err("Filename cannot be empty.".to_string());
    }

    let stem = if base.to_ascii_lowercase().ends_with(".xlsx") {
        &base[..base.len() - 5]
    } else {
        base
    };

    let cleaned_stem: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' ' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches(|c: char| c == ' ' || c == '.')
        .to_string();

    if cleaned_stem.is_empty() || cleaned_stem.starts_with("~$") || cleaned_stem.contains("..") {
        return Err(format!("Filename '{raw}' is not valid after sanitization."));
    }

    Ok(format!("{cleaned_stem}.xlsx"))
}

fn extract_attr(tag: &str, attr: &str) -> Option<String> {
    let needle = format!("{attr}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end_rel = tag[start..].find('"')?;
    Some(xml_unescape(&tag[start..start + end_rel]))
}

fn parse_workbook_sheets(workbook_xml: &str, rels_xml: &str) -> Vec<SheetMeta> {
    let mut rel_map: HashMap<String, String> = HashMap::new();
    let mut cur = 0usize;
    while let Some(pos) = rels_xml[cur..].find("<Relationship ") {
        let start = cur + pos;
        let end = match rels_xml[start..].find('>') {
            Some(e) => start + e + 1,
            None => break,
        };
        let tag = &rels_xml[start..end];
        if let (Some(id), Some(target)) = (extract_attr(tag, "Id"), extract_attr(tag, "Target")) {
            let zip_path = if let Some(stripped) = target.strip_prefix('/') {
                stripped.to_string()
            } else if target.starts_with("xl/") {
                target
            } else {
                format!("xl/{}", target.trim_start_matches("./"))
            };
            rel_map.insert(id, zip_path);
        }
        cur = end;
    }

    let mut sheets = Vec::new();
    let mut s_cur = 0usize;
    while let Some(pos) = workbook_xml[s_cur..].find("<sheet ") {
        let start = s_cur + pos;
        let end = match workbook_xml[start..].find('>') {
            Some(e) => start + e + 1,
            None => break,
        };
        let tag = &workbook_xml[start..end];
        if let (Some(name), Some(rid)) = (extract_attr(tag, "name"), extract_attr(tag, "r:id")) {
            let sheet_id = extract_attr(tag, "sheetId")
                .unwrap_or_else(|| (sheets.len() + 1).to_string());
            if let Some(zip_path) = rel_map.get(&rid) {
                sheets.push(SheetMeta {
                    name,
                    sheet_id,
                    zip_path: zip_path.clone(),
                });
            }
        }
        s_cur = end;
    }
    sheets
}

fn extract_inline_text(fragment: &str) -> String {
    let mut out = String::new();
    let mut cur = 0usize;
    while let Some(rel) = fragment[cur..].find("<t") {
        let t_open = cur + rel;
        let Some(gt_rel) = fragment[t_open..].find('>') else {
            break;
        };
        let content_start = t_open + gt_rel + 1;
        // Ensure it's <t> or <t ...>, not <tab...>
        let tag_head = &fragment[t_open..content_start];
        let after_t = tag_head.as_bytes().get(2).copied();
        if !matches!(after_t, Some(b'>') | Some(b' ') | Some(b'/')) {
            cur = content_start;
            continue;
        }
        if tag_head.ends_with("/>") {
            cur = content_start;
            continue;
        }
        let Some(close_rel) = fragment[content_start..].find("</t>") else {
            break;
        };
        out.push_str(&xml_unescape(
            &fragment[content_start..content_start + close_rel],
        ));
        cur = content_start + close_rel + 4;
    }
    out
}

struct StudioSst {
    strings: Vec<String>,
    index_map: HashMap<String, usize>,
}

impl StudioSst {
    fn parse(xml: &str) -> Self {
        let mut strings = Vec::new();
        let mut index_map = HashMap::new();
        let mut cur = 0usize;

        while let Some(rel) = xml[cur..].find("<si") {
            let si_open = cur + rel;
            let Some(gt_rel) = xml[si_open..].find('>') else {
                break;
            };
            let tag = &xml[si_open..si_open + gt_rel + 1];
            let after_si = tag.as_bytes().get(3).copied();
            if !matches!(after_si, Some(b'>') | Some(b' ') | Some(b'/')) {
                cur = si_open + gt_rel + 1;
                continue;
            }
            let content_start = si_open + gt_rel + 1;
            let text_val = if tag.ends_with("/>") {
                cur = content_start;
                String::new()
            } else {
                let Some(close_rel) = xml[content_start..].find("</si>") else {
                    break;
                };
                let body = &xml[content_start..content_start + close_rel];
                cur = content_start + close_rel + 5;
                extract_inline_text(body)
            };
            let idx = strings.len();
            index_map.entry(text_val.clone()).or_insert(idx);
            strings.push(text_val);
        }

        Self { strings, index_map }
    }

    fn intern(&mut self, text: &str) -> usize {
        if let Some(&idx) = self.index_map.get(text) {
            return idx;
        }
        let idx = self.strings.len();
        self.strings.push(text.to_string());
        self.index_map.insert(text.to_string(), idx);
        idx
    }

    fn to_xml(&self, total_ref_count: usize) -> String {
        let mut out = String::with_capacity(self.strings.len() * 32 + 160);
        out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n");
        out.push_str(&format!(
            "<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" count=\"{}\" uniqueCount=\"{}\">",
            total_ref_count,
            self.strings.len()
        ));
        for s in &self.strings {
            let escaped = xml_escape(s);
            if s.starts_with(' ') || s.ends_with(' ') || s.contains('\n') || s.contains('\t') {
                out.push_str(&format!("<si><t xml:space=\"preserve\">{escaped}</t></si>"));
            } else {
                out.push_str(&format!("<si><t>{escaped}</t></si>"));
            }
        }
        out.push_str("</sst>");
        out
    }
}

fn count_shared_string_refs_in_sheets<'a>(sheets: impl IntoIterator<Item = &'a str>) -> usize {
    let mut count = 0usize;
    for xml in sheets {
        let mut cursor = 0usize;
        while let Some(c_rel) = xml[cursor..].find("<c ") {
            let c_start = cursor + c_rel;
            let Some(gt_rel) = xml[c_start..].find('>') else {
                break;
            };
            let open_tag = &xml[c_start..c_start + gt_rel + 1];
            if open_tag.contains("t=\"s\"") {
                count += 1;
            }
            cursor = c_start + gt_rel + 1;
        }
    }
    count
}

fn quick_sheet_names(path: &Path) -> Vec<String> {
    let Ok(f) = File::open(path) else {
        return Vec::new();
    };
    let Ok(mut z) = ZipArchive::new(f) else {
        return Vec::new();
    };
    let Ok(mut entry) = z.by_name("xl/workbook.xml") else {
        return Vec::new();
    };
    let mut wb = String::new();
    if entry.read_to_string(&mut wb).is_err() {
        return Vec::new();
    }
    let mut names = Vec::new();
    let mut cur = 0usize;
    while let Some(pos) = wb[cur..].find("<sheet ") {
        let start = cur + pos;
        let Some(end_rel) = wb[start..].find('>') else {
            break;
        };
        let tag = &wb[start..start + end_rel + 1];
        if let Some(name) = extract_attr(tag, "name") {
            names.push(name);
        }
        cur = start + end_rel + 1;
    }
    names
}

fn build_file_entry(
    abs_path: &Path,
    folder: &str,
    filename: &str,
) -> Result<XlsxFileEntry, String> {
    let meta = fs::metadata(abs_path)
        .map_err(|e| format!("Failed to stat {}: {e}", abs_path.display()))?;
    let modified_at = meta
        .modified()
        .ok()
        .map(|st| {
            let dt: DateTime<Local> = st.into();
            dt.format("%Y-%m-%d %H:%M:%S").to_string()
        })
        .unwrap_or_default();

    let sheet_names = quick_sheet_names(abs_path);
    let is_template = folder.eq_ignore_ascii_case("Templete");
    Ok(XlsxFileEntry {
        rel_path: format!("{folder}/{filename}"),
        folder: folder.to_string(),
        filename: filename.to_string(),
        category: if is_template {
            "template".to_string()
        } else {
            "filing".to_string()
        },
        size_bytes: meta.len(),
        modified_at,
        sheet_count: sheet_names.len(),
        sheet_names,
        is_template,
    })
}

/// Concise alias for `list_xlsx_files_inner`.
#[allow(dead_code)]
pub fn list_xlsx_files(ssm_root: &Path) -> Result<Vec<XlsxFileEntry>, String> {
    list_xlsx_files_inner(ssm_root)
}

/// Lists all `.xlsx` files across the 5 allowed SSM folders.
pub fn list_xlsx_files_inner(ssm_root: &Path) -> Result<Vec<XlsxFileEntry>, String> {
    let mut results = Vec::new();
    for folder in ALLOWED_XLSX_FOLDERS {
        let dir = ssm_root.join(folder);
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut folder_entries = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if name.starts_with("~$") || !name.to_ascii_lowercase().ends_with(".xlsx") {
                continue;
            }
            if let Ok(item) = build_file_entry(&path, folder, name) {
                folder_entries.push(item);
            }
        }
        folder_entries.sort_by(|a, b| {
            a.filename
                .to_ascii_lowercase()
                .cmp(&b.filename.to_ascii_lowercase())
        });
        results.extend(folder_entries);
    }
    Ok(results)
}

fn parse_worksheet_cells(xml: &str, sst: &StudioSst) -> (u32, u32, Vec<XlsxCellData>) {
    let mut cells = Vec::new();
    let mut max_row: u32 = 0;
    let mut max_col: u32 = 0;

    let Some(sd_open) = xml.find("<sheetData") else {
        return (0, 0, cells);
    };
    let Some(sd_gt) = xml[sd_open..].find('>') else {
        return (0, 0, cells);
    };
    if xml[sd_open..sd_open + sd_gt + 1].ends_with("/>") {
        return (0, 0, cells);
    }
    let sd_body_start = sd_open + sd_gt + 1;
    let sd_body_end = xml[sd_body_start..]
        .find("</sheetData>")
        .map(|rel| sd_body_start + rel)
        .unwrap_or(xml.len());
    let sheet_data = &xml[sd_body_start..sd_body_end];

    let mut shared_formulas: HashMap<String, String> = HashMap::new();
    let mut cur = 0usize;

    while let Some(c_rel) = sheet_data[cur..].find("<c ") {
        let c_start = cur + c_rel;
        let Some(gt_rel) = sheet_data[c_start..].find('>') else {
            break;
        };
        let open_tag = &sheet_data[c_start..c_start + gt_rel + 1];
        let body = if open_tag.ends_with("/>") {
            cur = c_start + gt_rel + 1;
            ""
        } else {
            let body_start = c_start + gt_rel + 1;
            let Some(close_rel) = sheet_data[body_start..].find("</c>") else {
                break;
            };
            cur = body_start + close_rel + 4;
            &sheet_data[body_start..body_start + close_rel]
        };

        let Some(raw_ref) = extract_attr(open_tag, "r") else {
            continue;
        };
        let Ok((row, col, cell_ref)) = parse_cell_ref(&raw_ref) else {
            continue;
        };

        let t_attr = extract_attr(open_tag, "t");

        // Parse optional <f ...>...</f> or <f .../>
        let mut formula: Option<String> = None;
        if let Some(f_pos) = body.find("<f") {
            let after_f = body.as_bytes().get(f_pos + 2).copied();
            if matches!(after_f, Some(b'>') | Some(b' ') | Some(b'/')) {
                if let Some(f_gt) = body[f_pos..].find('>') {
                    let f_open_tag = &body[f_pos..f_pos + f_gt + 1];
                    let si = extract_attr(f_open_tag, "si");
                    if f_open_tag.ends_with("/>") {
                        // Shared formula slave referencing master by si
                        if let Some(si_id) = si {
                            if let Some(master_f) = shared_formulas.get(&si_id) {
                                formula = Some(master_f.clone());
                            }
                        }
                    } else {
                        let f_content_start = f_pos + f_gt + 1;
                        if let Some(f_close_rel) = body[f_content_start..].find("</f>") {
                            let raw_f = xml_unescape(
                                &body[f_content_start..f_content_start + f_close_rel],
                            );
                            let clean_f = raw_f.trim().trim_start_matches('=').to_string();
                            if !clean_f.is_empty() {
                                if let Some(si_id) = si {
                                    shared_formulas.insert(si_id, clean_f.clone());
                                }
                                formula = Some(clean_f);
                            }
                        }
                    }
                }
            }
        }

        // Parse cell value
        let raw_v: Option<String> = if let Some(v_open) = body.find("<v>") {
            let v_start = v_open + 3;
            body[v_start..]
                .find("</v>")
                .map(|v_end| body[v_start..v_start + v_end].to_string())
        } else {
            None
        };

        let (value, base_type) = match t_attr.as_deref() {
            Some("s") => {
                let s = raw_v
                    .as_deref()
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .and_then(|idx| sst.strings.get(idx))
                    .cloned()
                    .unwrap_or_default();
                (s, "string")
            }
            Some("inlineStr") => {
                let s = if let Some(is_open) = body.find("<is") {
                    let is_end = body[is_open..]
                        .find("</is>")
                        .map(|e| is_open + e + 5)
                        .unwrap_or(body.len());
                    extract_inline_text(&body[is_open..is_end])
                } else {
                    extract_inline_text(body)
                };
                (s, "string")
            }
            Some("str") => (
                raw_v.map(|v| xml_unescape(&v)).unwrap_or_default(),
                "string",
            ),
            Some("b") => {
                let b = match raw_v.as_deref().map(str::trim) {
                    Some("1") => "TRUE".to_string(),
                    Some("0") => "FALSE".to_string(),
                    Some(other) => other.to_string(),
                    None => String::new(),
                };
                (b, "boolean")
            }
            Some("e") => (
                raw_v.map(|v| xml_unescape(&v)).unwrap_or_default(),
                "error",
            ),
            _ => {
                let v = raw_v.map(|v| xml_unescape(&v)).unwrap_or_default();
                let ty = if v.is_empty() { "empty" } else { "number" };
                (v, ty)
            }
        };

        if value.is_empty() && formula.is_none() {
            continue;
        }

        let cell_type = if formula.is_some() {
            "formula".to_string()
        } else {
            base_type.to_string()
        };

        if row > max_row {
            max_row = row;
        }
        if col > max_col {
            max_col = col;
        }

        cells.push(XlsxCellData {
            cell_ref,
            row,
            col,
            value,
            formula,
            cell_type,
        });
    }

    (max_row, max_col, cells)
}

/// Reads all sheets and populated cells from an `.xlsx` workbook inside the allowed workspace.
pub fn read_xlsx_workbook_inner(
    ssm_root: &Path,
    rel_path: &str,
) -> Result<XlsxWorkbookData, String> {
    let (abs_path, norm_rel, _) = validate_xlsx_rel_path(ssm_root, rel_path)?;
    if !abs_path.is_file() {
        return Err(format!("XLSX file not found: '{norm_rel}'"));
    }

    let file = File::open(&abs_path)
        .map_err(|e| format!("Failed to open '{}': {e}", abs_path.display()))?;
    let mut zin = ZipArchive::new(file)
        .map_err(|e| format!("Failed to read XLSX archive '{norm_rel}': {e}"))?;

    let read_opt = |zip: &mut ZipArchive<File>, name: &str| -> Option<String> {
        let mut entry = zip.by_name(name).ok()?;
        let mut s = String::new();
        entry.read_to_string(&mut s).ok()?;
        Some(s)
    };

    let wb_xml = read_opt(&mut zin, "xl/workbook.xml")
        .ok_or_else(|| format!("Malformed XLSX '{norm_rel}': missing xl/workbook.xml"))?;
    let rels_xml = read_opt(&mut zin, "xl/_rels/workbook.xml.rels")
        .ok_or_else(|| format!("Malformed XLSX '{norm_rel}': missing xl/_rels/workbook.xml.rels"))?;

    let sst = read_opt(&mut zin, "xl/sharedStrings.xml")
        .map(|xml| StudioSst::parse(&xml))
        .unwrap_or_else(|| StudioSst {
            strings: Vec::new(),
            index_map: HashMap::new(),
        });

    let sheet_metas = parse_workbook_sheets(&wb_xml, &rels_xml);
    let mut sheets = Vec::with_capacity(sheet_metas.len());

    for (idx, meta) in sheet_metas.iter().enumerate() {
        let xml = read_opt(&mut zin, &meta.zip_path).unwrap_or_default();
        let (max_row, max_col, cells) = parse_worksheet_cells(&xml, &sst);
        sheets.push(XlsxSheetData {
            index: idx,
            name: meta.name.clone(),
            sheet_index: idx,
            max_row,
            max_col,
            cells,
        });
    }

    let filename = abs_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&norm_rel)
        .to_string();

    Ok(XlsxWorkbookData {
        rel_path: norm_rel,
        filename,
        sheets,
    })
}

/// Concise alias for `read_xlsx_workbook_inner`.
#[allow(dead_code)]
pub fn read_xlsx_workbook(ssm_root: &Path, rel_path: &str) -> Result<XlsxWorkbookData, String> {
    read_xlsx_workbook_inner(ssm_root, rel_path)
}

fn should_store_as_number(val: &str) -> bool {
    let s = val.trim();
    if s.is_empty() || s.starts_with('+') {
        return false;
    }
    let unsigned = s.strip_prefix('-').unwrap_or(s);
    if unsigned.is_empty() {
        return false;
    }
    // Preserve leading-zero identifiers like "0120000000" or "0001" as text
    if unsigned.len() > 1 && unsigned.starts_with('0') && !unsigned.starts_with("0.") {
        return false;
    }
    // Preserve long integer codes (e.g., 14+ digit bank accounts / SSM numbers) as text
    let digit_count = unsigned.bytes().filter(|b| b.is_ascii_digit()).count();
    if digit_count > 14 && !unsigned.contains('.') {
        return false;
    }
    s.parse::<f64>().map(|n| n.is_finite()).unwrap_or(false)
}

fn build_cell_xml(
    cell_ref: &str,
    style_attr: &str,
    value: &str,
    formula: Option<&str>,
    sst: &mut Option<&mut StudioSst>,
) -> String {
    let clean_formula = formula
        .map(str::trim)
        .map(|f| f.trim_start_matches('=').trim())
        .filter(|f| !f.is_empty());

    if let Some(f_text) = clean_formula {
        let escaped_f = xml_escape(f_text);
        let trimmed_v = value.trim();
        if trimmed_v.is_empty() {
            return format!("<c r=\"{cell_ref}\"{style_attr}><f>{escaped_f}</f></c>");
        } else if should_store_as_number(trimmed_v) {
            return format!(
                "<c r=\"{cell_ref}\"{style_attr}><f>{escaped_f}</f><v>{trimmed_v}</v></c>"
            );
        } else {
            return format!(
                "<c r=\"{cell_ref}\"{style_attr} t=\"str\"><f>{escaped_f}</f><v>{}</v></c>",
                xml_escape(trimmed_v)
            );
        }
    }

    if value.is_empty() {
        return format!("<c r=\"{cell_ref}\"{style_attr}/>");
    }

    let trimmed = value.trim();
    if trimmed.eq_ignore_ascii_case("TRUE") {
        return format!("<c r=\"{cell_ref}\"{style_attr} t=\"b\"><v>1</v></c>");
    }
    if trimmed.eq_ignore_ascii_case("FALSE") {
        return format!("<c r=\"{cell_ref}\"{style_attr} t=\"b\"><v>0</v></c>");
    }
    if should_store_as_number(trimmed) {
        return format!("<c r=\"{cell_ref}\"{style_attr}><v>{trimmed}</v></c>");
    }

    if let Some(sst_table) = sst.as_deref_mut() {
        let idx = sst_table.intern(value);
        format!("<c r=\"{cell_ref}\"{style_attr} t=\"s\"><v>{idx}</v></c>")
    } else {
        let escaped = xml_escape(value);
        let space = if value.starts_with(' ') || value.ends_with(' ') || value.contains('\n') {
            " xml:space=\"preserve\""
        } else {
            ""
        };
        format!("<c r=\"{cell_ref}\"{style_attr} t=\"inlineStr\"><is><t{space}>{escaped}</t></is></c>")
    }
}

/// Inserts or updates a cell in a worksheet XML, preserving existing cell style (`s="..."`)
/// and maintaining strictly ascending OOXML row and column order.
fn upsert_cell_in_worksheet(
    xml: &str,
    row: u32,
    col: u32,
    cell_ref: &str,
    value: &str,
    formula: Option<&str>,
    sst: &mut Option<&mut StudioSst>,
) -> Result<String, String> {
    // 1. Expand self-closing <sheetData/> if present
    let working = if let Some(pos) = xml.find("<sheetData/>") {
        format!("{}<sheetData></sheetData>{}", &xml[..pos], &xml[pos + 12..])
    } else {
        xml.to_string()
    };

    let sd_open = working
        .find("<sheetData")
        .ok_or_else(|| "Worksheet XML missing <sheetData>.".to_string())?;
    let sd_gt = working[sd_open..]
        .find('>')
        .ok_or_else(|| "Malformed <sheetData> opening tag.".to_string())?;
    let sd_body_start = sd_open + sd_gt + 1;
    let sd_close_rel = working[sd_body_start..]
        .find("</sheetData>")
        .ok_or_else(|| "Worksheet XML missing </sheetData>.".to_string())?;
    let sd_body_end = sd_body_start + sd_close_rel;
    let sheet_data = &working[sd_body_start..sd_body_end];

    // 2. Scan rows inside <sheetData> to find target row or sorted insertion point
    let mut cur = 0usize;
    let mut found_row: Option<(usize, usize, String, Option<String>)> = None;
    let mut row_insert_offset = sheet_data.len();

    while let Some(r_rel) = sheet_data[cur..].find("<row ") {
        let r_start = cur + r_rel;
        let Some(r_gt) = sheet_data[r_start..].find('>') else {
            break;
        };
        let r_open_tag = &sheet_data[r_start..r_start + r_gt + 1];
        let (r_end, r_body_opt) = if r_open_tag.ends_with("/>") {
            (r_start + r_gt + 1, None)
        } else {
            let body_start = r_start + r_gt + 1;
            let Some(close_rel) = sheet_data[body_start..].find("</row>") else {
                break;
            };
            (
                body_start + close_rel + 6,
                Some(sheet_data[body_start..body_start + close_rel].to_string()),
            )
        };

        let existing_r = extract_attr(r_open_tag, "r")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);

        if existing_r == row {
            found_row = Some((r_start, r_end, r_open_tag.to_string(), r_body_opt));
            break;
        }
        if existing_r > row {
            row_insert_offset = r_start;
            break;
        }
        cur = r_end;
    }

    let new_sheet_data = if let Some((r_start, r_end, r_open_tag, r_body_opt)) = found_row {
        let clean_open_tag = if r_open_tag.ends_with("/>") {
            format!("{}>", &r_open_tag[..r_open_tag.len() - 2])
        } else {
            r_open_tag
        };
        let row_body = r_body_opt.unwrap_or_default();

        // Scan cells in this row to replace existing cell or insert in sorted col order
        let mut c_cur = 0usize;
        let mut replaced_cell: Option<(usize, usize, String)> = None;
        let mut col_insert_offset = row_body.len();

        while let Some(c_rel) = row_body[c_cur..].find("<c ") {
            let c_start = c_cur + c_rel;
            let Some(c_gt) = row_body[c_start..].find('>') else {
                break;
            };
            let c_open = &row_body[c_start..c_start + c_gt + 1];
            let c_end = if c_open.ends_with("/>") {
                c_start + c_gt + 1
            } else {
                let body_start = c_start + c_gt + 1;
                let Some(c_close_rel) = row_body[body_start..].find("</c>") else {
                    break;
                };
                body_start + c_close_rel + 4
            };

            let existing_col = extract_attr(c_open, "r")
                .and_then(|r| parse_cell_ref(&r).ok())
                .map(|(_, c, _)| c)
                .unwrap_or(0);

            if existing_col == col {
                let style_attr = extract_attr(c_open, "s")
                    .map(|s| format!(" s=\"{s}\""))
                    .unwrap_or_default();
                replaced_cell = Some((c_start, c_end, style_attr));
                break;
            }
            if existing_col > col {
                col_insert_offset = c_start;
                break;
            }
            c_cur = c_end;
        }

        let new_row_body = if let Some((c_start, c_end, style_attr)) = replaced_cell {
            let cell_xml = build_cell_xml(cell_ref, &style_attr, value, formula, sst);
            format!("{}{}{}", &row_body[..c_start], cell_xml, &row_body[c_end..])
        } else {
            let cell_xml = build_cell_xml(cell_ref, "", value, formula, sst);
            format!(
                "{}{}{}",
                &row_body[..col_insert_offset],
                cell_xml,
                &row_body[col_insert_offset..]
            )
        };

        let new_row = format!("{clean_open_tag}{new_row_body}</row>");
        format!("{}{}{}", &sheet_data[..r_start], new_row, &sheet_data[r_end..])
    } else {
        let cell_xml = build_cell_xml(cell_ref, "", value, formula, sst);
        let new_row = format!("<row r=\"{row}\">{cell_xml}</row>");
        format!(
            "{}{}{}",
            &sheet_data[..row_insert_offset],
            new_row,
            &sheet_data[row_insert_offset..]
        )
    };

    let mut out = String::with_capacity(working.len() + 128);
    out.push_str(&working[..sd_body_start]);
    out.push_str(&new_sheet_data);
    out.push_str(&working[sd_body_end..]);
    Ok(out)
}

fn build_workbook_calc_chain(
    sheet_metas: &[SheetMeta],
    sheet_xmls: &HashMap<String, String>,
) -> (String, usize) {
    let mut entries = String::new();
    let mut count = 0usize;

    for meta in sheet_metas {
        let Some(xml) = sheet_xmls.get(&meta.zip_path) else {
            continue;
        };
        let mut cursor = 0usize;
        while let Some(c_rel) = xml[cursor..].find("<c ") {
            let c_start = cursor + c_rel;
            let Some(gt_rel) = xml[c_start..].find('>') else {
                break;
            };
            let open_tag = &xml[c_start..c_start + gt_rel + 1];
            if open_tag.ends_with("/>") {
                cursor = c_start + gt_rel + 1;
                continue;
            }
            let body_start = c_start + gt_rel + 1;
            let Some(close_rel) = xml[body_start..].find("</c>") else {
                break;
            };
            let body = &xml[body_start..body_start + close_rel];
            if body.contains("<f>") || body.contains("<f ") {
                if let Some(cell_ref) = extract_attr(open_tag, "r") {
                    entries.push_str(&format!(
                        "<c r=\"{}\" i=\"{}\"/>",
                        cell_ref, meta.sheet_id
                    ));
                    count += 1;
                }
            }
            cursor = body_start + close_rel + 4;
        }
    }

    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<calcChain xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">{entries}</calcChain>"
    );
    (xml, count)
}

fn ensure_full_calc_on_load(workbook_xml: &str) -> String {
    if let Some(pos) = workbook_xml.find("<calcPr") {
        if let Some(gt_rel) = workbook_xml[pos..].find('>') {
            let tag = &workbook_xml[pos..pos + gt_rel + 1];
            if tag.contains("fullCalcOnLoad=") {
                return workbook_xml.to_string();
            }
            let updated_tag = if tag.ends_with("/>") {
                format!("{} fullCalcOnLoad=\"1\"/>", &tag[..tag.len() - 2])
            } else {
                format!("{} fullCalcOnLoad=\"1\">", &tag[..tag.len() - 1])
            };
            return format!(
                "{}{}{}",
                &workbook_xml[..pos],
                updated_tag,
                &workbook_xml[pos + gt_rel + 1..]
            );
        }
    }
    workbook_xml.to_string()
}

fn remove_xml_tag_containing(xml: &str, tag_prefix: &str, needle: &str) -> String {
    let mut out = xml.to_string();
    loop {
        let Some(pos) = out.find(needle) else {
            break;
        };
        let Some(start) = out[..pos].rfind(tag_prefix) else {
            break;
        };
        let Some(end_rel) = out[pos..].find('>') else {
            break;
        };
        let end = pos + end_rel + 1;
        out.replace_range(start..end, "");
    }
    out
}

fn unique_temp_path(target: &Path) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let stem = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("studio.xlsx");
    target.with_file_name(format!(".{stem}.tmp.{pid}.{nanos}"))
}

fn atomic_replace(tmp_path: &Path, target_path: &Path) -> Result<(), String> {
    if let Err(rename_err) = fs::rename(tmp_path, target_path) {
        fs::copy(tmp_path, target_path).map_err(|copy_err| {
            let _ = fs::remove_file(tmp_path);
            format!(
                "Failed to atomically save {} (rename: {rename_err}; copy: {copy_err})",
                target_path.display()
            )
        })?;
        let _ = fs::remove_file(tmp_path);
    }
    Ok(())
}

/// Atomically applies multi-sheet cell & formula edits to an `.xlsx` workbook, preserving styles,
/// merged cells, drawings, logos, richData, metadata, exact `sharedStrings.xml` counts, and a valid
/// `calcChain.xml`.
pub fn save_xlsx_edits_inner(
    ssm_root: &Path,
    rel_path: &str,
    edits: &[XlsxCellEdit],
) -> Result<XlsxSaveResult, String> {
    let (abs_path, norm_rel, _) = validate_xlsx_rel_path(ssm_root, rel_path)?;
    if !abs_path.is_file() {
        return Err(format!("XLSX file not found: '{norm_rel}'"));
    }
    if edits.is_empty() {
        return Ok(XlsxSaveResult {
            rel_path: norm_rel,
            cells_updated: 0,
            message: "No cell edits to save.".to_string(),
        });
    }

    let tmp_path = unique_temp_path(&abs_path);

    {
        let src_file = File::open(&abs_path)
            .map_err(|e| format!("Failed to open '{}': {e}", abs_path.display()))?;
        let mut zin = ZipArchive::new(src_file)
            .map_err(|e| format!("Failed to open XLSX ZIP '{norm_rel}': {e}"))?;

        let read_opt = |zip: &mut ZipArchive<File>, name: &str| -> Option<String> {
            let mut entry = zip.by_name(name).ok()?;
            let mut s = String::new();
            entry.read_to_string(&mut s).ok()?;
            Some(s)
        };

        let raw_wb = read_opt(&mut zin, "xl/workbook.xml")
            .ok_or_else(|| format!("Malformed XLSX '{norm_rel}': missing xl/workbook.xml"))?;
        let raw_rels = read_opt(&mut zin, "xl/_rels/workbook.xml.rels")
            .ok_or_else(|| format!("Malformed XLSX '{norm_rel}': missing xl/_rels/workbook.xml.rels"))?;
        let raw_ct = read_opt(&mut zin, "[Content_Types].xml");

        let sheet_metas = parse_workbook_sheets(&raw_wb, &raw_rels);
        let has_sst = zin.by_name("xl/sharedStrings.xml").is_ok();
        let has_calc_chain = zin.by_name("xl/calcChain.xml").is_ok();

        let mut sst_owned = if has_sst {
            read_opt(&mut zin, "xl/sharedStrings.xml").map(|s| StudioSst::parse(&s))
        } else {
            None
        };

        // Load all worksheets so SST reference count & calcChain stay exact across the workbook
        let mut sheet_xmls: HashMap<String, String> = HashMap::new();
        for meta in &sheet_metas {
            if let Some(xml) = read_opt(&mut zin, &meta.zip_path) {
                sheet_xmls.insert(meta.zip_path.clone(), xml);
            }
        }

        let mut applied_count = 0usize;
        for edit in edits {
            let meta = if let Some(ref sname) = edit.sheet_name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                sheet_metas
                    .iter()
                    .find(|m| m.name == *sname)
                    .or_else(|| {
                        sheet_metas
                            .iter()
                            .find(|m| m.name.eq_ignore_ascii_case(sname))
                    })
                    .ok_or_else(|| {
                        format!(
                            "Worksheet '{}' not found in workbook '{norm_rel}'.",
                            sname
                        )
                    })?
            } else if let Some(sidx) = edit.sheet_index {
                sheet_metas.get(sidx).ok_or_else(|| {
                    format!(
                        "Worksheet index {sidx} out of bounds (workbook '{norm_rel}' has {} sheet(s)).",
                        sheet_metas.len()
                    )
                })?
            } else {
                return Err(format!(
                    "Cell edit for '{}' must specify either sheet_name or sheet_index.",
                    edit.cell_ref
                ));
            };

            let (row, col, norm_cell_ref) = parse_cell_ref(&edit.cell_ref)?;
            let current_xml = sheet_xmls
                .get(&meta.zip_path)
                .cloned()
                .ok_or_else(|| format!("Missing worksheet XML '{}'", meta.zip_path))?;

            // Support BOTH { formula: Some("SUM(...)"), value: "" } AND { is_formula: true, value: "=SUM(...)" }
            let resolved_formula: Option<String> = edit
                .formula
                .as_deref()
                .map(str::trim)
                .map(|f| f.trim_start_matches('=').trim())
                .filter(|f| !f.is_empty())
                .map(ToString::to_string)
                .or_else(|| {
                    if edit.is_formula {
                        let f = edit.value.trim().trim_start_matches('=').trim();
                        if !f.is_empty() {
                            Some(f.to_string())
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                });

            let resolved_value: &str = if edit.is_formula && edit.formula.is_none() {
                ""
            } else {
                &edit.value
            };

            let updated_xml = {
                let mut sst_ref = sst_owned.as_mut();
                upsert_cell_in_worksheet(
                    &current_xml,
                    row,
                    col,
                    &norm_cell_ref,
                    resolved_value,
                    resolved_formula.as_deref(),
                    &mut sst_ref,
                )?
            };

            sheet_xmls.insert(meta.zip_path.clone(), updated_xml);
            applied_count += 1;
        }

        let new_wb = ensure_full_calc_on_load(&raw_wb);
        let new_sst = sst_owned.as_ref().map(|sst| {
            let refs = count_shared_string_refs_in_sheets(sheet_xmls.values().map(|s| s.as_str()));
            sst.to_xml(refs)
        });

        let (new_cc, formula_count) = build_workbook_calc_chain(&sheet_metas, &sheet_xmls);
        let drop_empty_cc = has_calc_chain && formula_count == 0;
        let new_rels = if drop_empty_cc {
            remove_xml_tag_containing(&raw_rels, "<Relationship ", "calcChain.xml")
        } else {
            raw_rels
        };
        let new_ct = raw_ct.map(|ct| {
            if drop_empty_cc {
                remove_xml_tag_containing(&ct, "<Override ", "calcChain.xml")
            } else {
                ct
            }
        });

        let dst_file = File::create(&tmp_path)
            .map_err(|e| format!("Failed to create temp XLSX {}: {e}", tmp_path.display()))?;
        let mut zout = ZipWriter::new(dst_file);

        for i in 0..zin.len() {
            let mut entry = zin
                .by_index(i)
                .map_err(|e| format!("Failed to iterate ZIP entry #{i}: {e}"))?;
            let name = entry.name().to_string();

            if name == "xl/calcChain.xml" && drop_empty_cc {
                continue;
            }

            let options = SimpleFileOptions::default().compression_method(entry.compression());
            zout.start_file(&name, options)
                .map_err(|e| format!("Failed to start ZIP entry {name}: {e}"))?;

            if name == "xl/workbook.xml" {
                zout.write_all(new_wb.as_bytes())
                    .map_err(|e| format!("Write error on {name}: {e}"))?;
            } else if name == "xl/_rels/workbook.xml.rels" {
                zout.write_all(new_rels.as_bytes())
                    .map_err(|e| format!("Write error on {name}: {e}"))?;
            } else if name == "[Content_Types].xml" {
                if let Some(ref ct) = new_ct {
                    zout.write_all(ct.as_bytes())
                        .map_err(|e| format!("Write error on {name}: {e}"))?;
                }
            } else if name == "xl/sharedStrings.xml" {
                if let Some(ref sst_xml) = new_sst {
                    zout.write_all(sst_xml.as_bytes())
                        .map_err(|e| format!("Write error on {name}: {e}"))?;
                }
            } else if name == "xl/calcChain.xml" {
                zout.write_all(new_cc.as_bytes())
                    .map_err(|e| format!("Write error on {name}: {e}"))?;
            } else if let Some(updated_sheet) = sheet_xmls.get(&name) {
                zout.write_all(updated_sheet.as_bytes())
                    .map_err(|e| format!("Write error on {name}: {e}"))?;
            } else {
                let mut buf = Vec::new();
                entry
                    .read_to_end(&mut buf)
                    .map_err(|e| format!("Failed to copy {name}: {e}"))?;
                zout.write_all(&buf)
                    .map_err(|e| format!("Write error on {name}: {e}"))?;
            }
        }

        zout.finish()
            .map_err(|e| format!("Failed to finalize temp XLSX {}: {e}", tmp_path.display()))?;

        let _ = applied_count;
    }

    atomic_replace(&tmp_path, &abs_path)?;

    Ok(XlsxSaveResult {
        rel_path: norm_rel,
        cells_updated: edits.len(),
        message: format!("Saved {} cell edit(s) cleanly.", edits.len()),
    })
}

/// Concise alias for `save_xlsx_edits_inner`.
#[allow(dead_code)]
pub fn save_xlsx_edits(
    ssm_root: &Path,
    rel_path: &str,
    edits: &[XlsxCellEdit],
) -> Result<XlsxSaveResult, String> {
    save_xlsx_edits_inner(ssm_root, rel_path, edits)
}

fn write_minimal_blank_xlsx(dest_path: &Path) -> Result<(), String> {
    let tmp_path = unique_temp_path(dest_path);

    {
        let file = File::create(&tmp_path)
            .map_err(|e| format!("Failed to create {}: {e}", tmp_path.display()))?;
        let mut zout = ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

        let entries: &[(&str, &str)] = &[
            (
                "[Content_Types].xml",
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
                 <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
                 <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
                 <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
                 <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
                 <Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>\
                 <Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>\
                 <Override PartName=\"/xl/sharedStrings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml\"/>\
                 </Types>",
            ),
            (
                "_rels/.rels",
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
                 <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                 <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
                 </Relationships>",
            ),
            (
                "xl/workbook.xml",
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
                 <workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
                 <sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets>\
                 <calcPr calcId=\"191029\" fullCalcOnLoad=\"1\"/>\
                 </workbook>",
            ),
            (
                "xl/_rels/workbook.xml.rels",
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
                 <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                 <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
                 <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\
                 <Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings\" Target=\"sharedStrings.xml\"/>\
                 </Relationships>",
            ),
            (
                "xl/styles.xml",
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
                 <styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
                 <fonts count=\"1\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts>\
                 <fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills>\
                 <borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders>\
                 <cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>\
                 <cellXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/></cellXfs>\
                 <cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>\
                 </styleSheet>",
            ),
            (
                "xl/sharedStrings.xml",
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
                 <sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" count=\"0\" uniqueCount=\"0\"></sst>",
            ),
            (
                "xl/worksheets/sheet1.xml",
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
                 <worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
                 <sheetData/>\
                 </worksheet>",
            ),
        ];

        for (name, content) in entries {
            zout.start_file(*name, opts)
                .map_err(|e| format!("Failed to write {name}: {e}"))?;
            zout.write_all(content.as_bytes())
                .map_err(|e| format!("Write error on {name}: {e}"))?;
        }

        zout.finish()
            .map_err(|e| format!("Failed to finalize blank XLSX: {e}"))?;
    }

    atomic_replace(&tmp_path, dest_path)
}

/// Creates a new `.xlsx` file in an allowed folder, either by duplicating an existing workspace
/// `.xlsx` (`copy_from_rel_path`) or generating a valid minimal blank OOXML workbook from scratch.
pub fn create_xlsx_file_inner(
    ssm_root: &Path,
    folder: &str,
    filename: &str,
    copy_from_rel_path: Option<&str>,
) -> Result<XlsxFileEntry, String> {
    let valid_folder = validate_allowed_folder(folder)?;
    let safe_filename = sanitize_xlsx_filename(filename)?;
    let target_rel = format!("{valid_folder}/{safe_filename}");
    let (target_abs, _, _) = validate_xlsx_rel_path(ssm_root, &target_rel)?;

    if target_abs.exists() {
        return Err(format!("File '{target_rel}' already exists."));
    }

    if let Some(parent) = target_abs.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create folder '{}': {e}", parent.display()))?;
    }

    if let Some(src_rel) = copy_from_rel_path.map(str::trim).filter(|s| !s.is_empty()) {
        let (src_abs, norm_src, _) = validate_xlsx_rel_path(ssm_root, src_rel)?;
        if !src_abs.is_file() {
            return Err(format!("Source template/workbook not found: '{norm_src}'"));
        }
        fs::copy(&src_abs, &target_abs)
            .map_err(|e| format!("Failed to duplicate '{norm_src}' to '{target_rel}': {e}"))?;
    } else {
        write_minimal_blank_xlsx(&target_abs)?;
    }

    build_file_entry(&target_abs, valid_folder, &safe_filename)
}

/// Concise alias for `create_xlsx_file_inner`.
#[allow(dead_code)]
pub fn create_xlsx_file(
    ssm_root: &Path,
    folder: &str,
    filename: &str,
    copy_from_rel_path: Option<&str>,
) -> Result<XlsxFileEntry, String> {
    create_xlsx_file_inner(ssm_root, folder, filename, copy_from_rel_path)
}

/// Imports a base64-encoded `.xlsx` file into an allowed folder after validating ZIP magic bytes
/// and the presence of `xl/workbook.xml`. Disambiguates filename automatically to avoid silent
/// overwrites.
pub fn import_xlsx_file_inner(
    ssm_root: &Path,
    folder: &str,
    filename: &str,
    base64_data: &str,
) -> Result<XlsxFileEntry, String> {
    let valid_folder = validate_allowed_folder(folder)?;
    let base_filename = sanitize_xlsx_filename(filename)?;

    let trimmed = base64_data.trim();
    let payload = if trimmed.starts_with("data:") {
        if let Some(idx) = trimmed.find(";base64,") {
            &trimmed[idx + 8..]
        } else {
            trimmed
        }
    } else {
        trimmed
    };
    let clean_b64: String = payload
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    if clean_b64.is_empty() {
        return Err("Imported XLSX base64 payload is empty.".to_string());
    }

    let bytes = BASE64_STANDARD
        .decode(&clean_b64)
        .map_err(|e| format!("Invalid base64 XLSX data: {e}"))?;

    if bytes.is_empty() || bytes.len() > MAX_IMPORT_XLSX_BYTES {
        return Err(format!(
            "Imported XLSX size invalid ({} bytes; max 25 MB).",
            bytes.len()
        ));
    }

    // Validate ZIP magic bytes ("PK\x03\x04" / empty archive / spanned)
    if bytes.len() < 4
        || bytes[0] != b'P'
        || bytes[1] != b'K'
        || !matches!((bytes[2], bytes[3]), (0x03, 0x04) | (0x05, 0x06) | (0x07, 0x08))
    {
        return Err("Invalid .xlsx file: missing ZIP header signature.".to_string());
    }

    {
        let mut archive = ZipArchive::new(Cursor::new(&bytes))
            .map_err(|e| format!("Invalid .xlsx ZIP archive: {e}"))?;
        if archive.by_name("xl/workbook.xml").is_err() {
            return Err("Invalid .xlsx archive: missing xl/workbook.xml.".to_string());
        }
    }

    let target_dir = ssm_root.join(valid_folder);
    fs::create_dir_all(&target_dir)
        .map_err(|e| format!("Failed to create folder '{}': {e}", target_dir.display()))?;

    // Avoid overwriting an existing file by appending _1, _2, ... when needed
    let stem = &base_filename[..base_filename.len() - 5];
    let mut final_filename = base_filename.clone();
    let mut suffix = 1usize;
    while target_dir.join(&final_filename).exists() {
        final_filename = format!("{stem}_{suffix}.xlsx");
        suffix += 1;
        if suffix > 9999 {
            return Err("Could not allocate unique filename for imported XLSX.".to_string());
        }
    }

    let target_rel = format!("{valid_folder}/{final_filename}");
    let (target_abs, _, _) = validate_xlsx_rel_path(ssm_root, &target_rel)?;
    let tmp_path = unique_temp_path(&target_abs);
    fs::write(&tmp_path, &bytes)
        .map_err(|e| format!("Failed to write temp imported XLSX: {e}"))?;
    atomic_replace(&tmp_path, &target_abs)?;

    build_file_entry(&target_abs, valid_folder, &final_filename)
}

/// Concise alias for `import_xlsx_file_inner`.
#[allow(dead_code)]
pub fn import_xlsx_file(
    ssm_root: &Path,
    folder: &str,
    filename: &str,
    base64_bytes: &str,
) -> Result<XlsxFileEntry, String> {
    import_xlsx_file_inner(ssm_root, folder, filename, base64_bytes)
}

fn find_cell_value<'a>(sheet: &'a XlsxSheetData, cell_ref: &str) -> Option<&'a str> {
    sheet
        .cells
        .iter()
        .find(|c| c.cell_ref.eq_ignore_ascii_case(cell_ref))
        .map(|c| c.value.trim())
        .filter(|v| !v.is_empty())
}

fn parse_rm_to_sen(raw: &str) -> Option<i64> {
    let cleaned = raw
        .trim()
        .trim_start_matches("RM")
        .trim_start_matches("rm")
        .replace(',', "")
        .trim()
        .to_string();
    let val = cleaned.parse::<f64>().ok()?;
    if !val.is_finite() {
        return None;
    }
    Some((val * 100.0).round() as i64)
}

fn sync_company_setup_from_sheet(
    conn: &Connection,
    setup_sheet: &XlsxSheetData,
    rel_path: &str,
) -> Result<XlsxSyncResult, String> {
    let mut updated_fields = 0usize;

    let mut apply_text = |col: &str, cell_ref: &str| -> Result<(), String> {
        if let Some(val) = find_cell_value(setup_sheet, cell_ref) {
            let sql = format!(
                "UPDATE company_profile SET {col} = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = 1"
            );
            conn.execute(&sql, params![val])
                .map_err(|e| format!("Failed to sync company_profile.{col}: {e}"))?;
            updated_fields += 1;
        }
        Ok(())
    };

    apply_text("company_name", "C5")?;
    apply_text("ssm_reg_no", "C6")?;
    apply_text("address_line1", "C7")?;
    apply_text("address_line2", "C8")?;
    apply_text("address_line3", "C9")?;
    apply_text("phone", "C10")?;
    apply_text("email", "C11")?;
    apply_text("correspondence_address", "C12")?;
    apply_text("signatory_name", "C14")?;
    apply_text("signatory_title", "C15")?;
    apply_text("signatory_contact", "C16")?;

    let b17 = find_cell_value(setup_sheet, "B17")
        .unwrap_or("")
        .to_ascii_lowercase();
    let b18 = find_cell_value(setup_sheet, "B18")
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_delivery = b17.contains("delivery") || b18.contains("delivery");
    if !is_delivery {
        apply_text("bank_name", "C18")?;
        apply_text("bank_account_no", "C19")?;
        apply_text("bank_account_name", "C20")?;
    }

    if let Some(days_str) = find_cell_value(setup_sheet, "C22") {
        if let Ok(days) = days_str.parse::<f64>().map(|n| n.round() as i64) {
            if days > 0 {
                let b22 = find_cell_value(setup_sheet, "B22")
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let col_opt = if b22.contains("validity") {
                    Some("default_qt_days")
                } else if b22.contains("payment") {
                    Some("default_inv_days")
                } else if b22.contains("delivery") {
                    Some("default_lo_days")
                } else if b22.contains("service") {
                    Some("default_so_days")
                } else {
                    None
                };
                if let Some(col) = col_opt {
                    let sql = format!(
                        "UPDATE company_profile SET {col} = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = 1"
                    );
                    conn.execute(&sql, params![days])
                        .map_err(|e| format!("Failed to sync company_profile.{col}: {e}"))?;
                    updated_fields += 1;
                }
            }
        }
    }

    Ok(XlsxSyncResult {
        rel_path: rel_path.to_string(),
        synced_target: "company_profile".to_string(),
        message: format!(
            "Synced {updated_fields} Company Setup field(s) from '{rel_path}' into SQLite."
        ),
    })
}

/// Re-reads an `.xlsx` workbook from disk (e.g. after editing in Microsoft Excel or Studio) and
/// syncs either `Company Setup` (for templates) or document totals/summary/status (for generated
/// filings) back into SQLite.
pub fn sync_xlsx_to_database_inner(
    ssm_root: &Path,
    conn: &Connection,
    rel_path: &str,
) -> Result<XlsxSyncResult, String> {
    let (_, norm_rel, folder) = validate_xlsx_rel_path(ssm_root, rel_path)?;
    let wb = read_xlsx_workbook_inner(ssm_root, &norm_rel)?;

    // 1. Template with 'Company Setup' sheet -> sync into company_profile
    if folder.eq_ignore_ascii_case("Templete") {
        if let Some(setup_sheet) = wb
            .sheets
            .iter()
            .find(|s| s.name.trim().eq_ignore_ascii_case("Company Setup"))
        {
            return sync_company_setup_from_sheet(conn, setup_sheet, &norm_rel);
        }
    }

    // 2. Generated filing matching documents.xlsx_path (or doc_no fallback)
    let matched_doc: Option<(i64, String)> = conn
        .query_row(
            "SELECT id, doc_no FROM documents WHERE LOWER(REPLACE(COALESCE(xlsx_path, ''), '\\', '/')) = LOWER(?1) LIMIT 1",
            params![norm_rel],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok()
        .or_else(|| {
            let candidate_no = wb
                .sheets
                .first()
                .and_then(|s1| find_cell_value(s1, "E9"))
                .or_else(|| wb.sheets.get(2).and_then(|s3| find_cell_value(s3, "B8")))?;
            conn.query_row(
                "SELECT id, doc_no FROM documents WHERE LOWER(doc_no) = LOWER(?1) LIMIT 1",
                params![candidate_no],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok()
        });

    if let Some((doc_id, doc_no)) = matched_doc {
        let s1 = wb.sheets.first();
        let s3 = wb.sheets.get(2);

        let subtotal_sen = s1
            .and_then(|s| find_cell_value(s, "E27"))
            .and_then(parse_rm_to_sen);
        let discount_sen = s1
            .and_then(|s| find_cell_value(s, "E28"))
            .and_then(parse_rm_to_sen);
        let total_sen = s1
            .and_then(|s| find_cell_value(s, "E29"))
            .and_then(parse_rm_to_sen)
            .or_else(|| {
                s3.and_then(|s| find_cell_value(s, "F8"))
                    .and_then(parse_rm_to_sen)
            });

        let summary = s3.and_then(|s| find_cell_value(s, "E8"));
        let status = s3.and_then(|s| find_cell_value(s, "G8"));
        let notes = s3.and_then(|s| find_cell_value(s, "H8"));

        let mut changes = 0usize;
        if let Some(sub) = subtotal_sen {
            conn.execute(
                "UPDATE documents SET subtotal_sen = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
                params![sub, doc_id],
            )
            .map_err(|e| format!("Failed to update subtotal_sen: {e}"))?;
            changes += 1;
        }
        if let Some(disc) = discount_sen {
            conn.execute(
                "UPDATE documents SET discount_sen = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
                params![disc, doc_id],
            )
            .map_err(|e| format!("Failed to update discount_sen: {e}"))?;
            changes += 1;
        }
        if let Some(tot) = total_sen {
            conn.execute(
                "UPDATE documents SET total_sen = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
                params![tot, doc_id],
            )
            .map_err(|e| format!("Failed to update total_sen: {e}"))?;
            changes += 1;
        }
        if let Some(sum) = summary {
            conn.execute(
                "UPDATE documents SET project_summary = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
                params![sum, doc_id],
            )
            .map_err(|e| format!("Failed to update project_summary: {e}"))?;
            changes += 1;
        }
        if let Some(st) = status {
            conn.execute(
                "UPDATE documents SET status = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
                params![st, doc_id],
            )
            .map_err(|e| format!("Failed to update status: {e}"))?;
            changes += 1;
        }
        if let Some(nt) = notes {
            conn.execute(
                "UPDATE documents SET notes = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
                params![nt, doc_id],
            )
            .map_err(|e| format!("Failed to update notes: {e}"))?;
            changes += 1;
        }

        return Ok(XlsxSyncResult {
            rel_path: norm_rel,
            synced_target: format!("document:{doc_no}"),
            message: format!("Synced {changes} field(s) into SQLite document '{doc_no}'."),
        });
    }

    // 3. Fallback if non-template workbook still contains a Company Setup sheet
    if let Some(setup_sheet) = wb
        .sheets
        .iter()
        .find(|s| s.name.trim().eq_ignore_ascii_case("Company Setup"))
    {
        return sync_company_setup_from_sheet(conn, setup_sheet, &norm_rel);
    }

    Ok(XlsxSyncResult {
        rel_path: norm_rel,
        synced_target: "none".to_string(),
        message: "Workbook reloaded cleanly; no matching SQLite document or Company Setup sheet found.".to_string(),
    })
}

/// Concise alias for `sync_xlsx_to_database_inner`.
#[allow(dead_code)]
pub fn sync_xlsx_to_database(
    ssm_root: &Path,
    conn: &Connection,
    rel_path: &str,
) -> Result<XlsxSyncResult, String> {
    sync_xlsx_to_database_inner(ssm_root, conn, rel_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_temp_workspace(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ferrodesk_xlsx_studio_test_{tag}_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        for f in ALLOWED_XLSX_FOLDERS {
            fs::create_dir_all(dir.join(f)).unwrap();
        }
        dir
    }

    #[test]
    fn test_path_traversal_validation() {
        let root = make_temp_workspace("paths");
        assert!(validate_xlsx_rel_path(&root, "Templete/test.xlsx").is_ok());
        assert!(validate_xlsx_rel_path(&root, "Quotations/QT-0001.xlsx").is_ok());
        assert!(validate_xlsx_rel_path(&root, "Local Order/LO-0001.xlsx").is_ok());

        // Reject traversal, absolute paths, disallowed folders, non-xlsx
        assert!(validate_xlsx_rel_path(&root, "../secret.xlsx").is_err());
        assert!(validate_xlsx_rel_path(&root, "Templete/../Database/workspace.db").is_err());
        assert!(validate_xlsx_rel_path(&root, "C:\\Windows\\test.xlsx").is_err());
        assert!(validate_xlsx_rel_path(&root, "/etc/passwd.xlsx").is_err());
        assert!(validate_xlsx_rel_path(&root, "Database/test.xlsx").is_err());
        assert!(validate_xlsx_rel_path(&root, "Templete/test.txt").is_err());
        assert!(validate_xlsx_rel_path(&root, "Templete/~$lock.xlsx").is_err());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_create_blank_read_edit_formulas_and_new_rows() {
        let root = make_temp_workspace("blank_crud");

        let created = create_xlsx_file_inner(&root, "Quatation", "Custom_Budget", None).unwrap();
        assert_eq!(created.rel_path, "Quatation/Custom_Budget.xlsx");
        assert_eq!(created.category, "filing");
        assert_eq!(created.sheet_count, 1);
        assert_eq!(created.sheet_names, vec!["Sheet1".to_string()]);
        assert!(!created.is_template);

        let wb0 = read_xlsx_workbook_inner(&root, &created.rel_path).unwrap();
        assert_eq!(wb0.filename, "Custom_Budget.xlsx");
        assert_eq!(wb0.sheets.len(), 1);
        assert_eq!(wb0.sheets[0].index, 0);
        assert_eq!(wb0.sheets[0].name, "Sheet1");
        assert!(wb0.sheets[0].cells.is_empty());

        // Test BOTH sheet_name+formula and sheet_index+is_formula edit shapes in one save
        let edits = vec![
            XlsxCellEdit {
                sheet_name: Some("Sheet1".to_string()),
                sheet_index: None,
                cell_ref: "B3".to_string(),
                value: "250.5".to_string(),
                formula: None,
                is_formula: false,
            },
            XlsxCellEdit {
                sheet_name: None,
                sheet_index: Some(0),
                cell_ref: "A1".to_string(),
                value: "ACME TEST SDN BHD".to_string(),
                formula: None,
                is_formula: false,
            },
            XlsxCellEdit {
                sheet_name: Some("Sheet1".to_string()),
                sheet_index: None,
                cell_ref: "B2".to_string(),
                value: "100".to_string(),
                formula: None,
                is_formula: false,
            },
            XlsxCellEdit {
                sheet_name: Some("Sheet1".to_string()),
                sheet_index: None,
                cell_ref: "A2".to_string(),
                value: "Item & Labor".to_string(),
                formula: None,
                is_formula: false,
            },
            XlsxCellEdit {
                sheet_name: None,
                sheet_index: Some(0),
                cell_ref: "B4".to_string(),
                value: "=SUM(B2:B3)".to_string(),
                formula: None,
                is_formula: true,
            },
            XlsxCellEdit {
                sheet_name: Some("Sheet1".to_string()),
                sheet_index: None,
                cell_ref: "C1".to_string(),
                value: "TRUE".to_string(),
                formula: None,
                is_formula: false,
            },
            XlsxCellEdit {
                sheet_name: Some("Sheet1".to_string()),
                sheet_index: None,
                cell_ref: "A10".to_string(),
                value: "00012345".to_string(),
                formula: None,
                is_formula: false,
            },
        ];

        let saved = save_xlsx_edits_inner(&root, &created.rel_path, &edits).unwrap();
        assert_eq!(saved.cells_updated, 7);

        let wb1 = read_xlsx_workbook_inner(&root, &created.rel_path).unwrap();
        let s1 = &wb1.sheets[0];
        assert_eq!(s1.max_row, 10);
        assert_eq!(s1.max_col, 3);

        let get_cell = |r: &str| s1.cells.iter().find(|c| c.cell_ref == r).unwrap();
        assert_eq!(get_cell("A1").value, "ACME TEST SDN BHD");
        assert_eq!(get_cell("A2").value, "Item & Labor");
        assert_eq!(get_cell("B2").value, "100");
        assert_eq!(get_cell("B2").cell_type, "number");
        assert_eq!(get_cell("B3").value, "250.5");
        assert_eq!(get_cell("B4").formula.as_deref(), Some("SUM(B2:B3)"));
        assert_eq!(get_cell("B4").cell_type, "formula");
        assert_eq!(get_cell("C1").value, "TRUE");
        assert_eq!(get_cell("C1").cell_type, "boolean");
        assert_eq!(get_cell("A10").value, "00012345");
        assert_eq!(get_cell("A10").cell_type, "string");

        // Verify row order in raw XML is strictly ascending (1, 2, 3, 4, 10)
        let f = File::open(root.join(&created.rel_path)).unwrap();
        let mut z = ZipArchive::new(f).unwrap();
        let mut s1_xml = String::new();
        z.by_name("xl/worksheets/sheet1.xml")
            .unwrap()
            .read_to_string(&mut s1_xml)
            .unwrap();
        let pos1 = s1_xml.find("<row r=\"1\"").unwrap();
        let pos2 = s1_xml.find("<row r=\"2\"").unwrap();
        let pos3 = s1_xml.find("<row r=\"3\"").unwrap();
        let pos4 = s1_xml.find("<row r=\"4\"").unwrap();
        let pos10 = s1_xml.find("<row r=\"10\"").unwrap();
        assert!(pos1 < pos2 && pos2 < pos3 && pos3 < pos4 && pos4 < pos10);

        // Verify import_xlsx_file_inner validates ZIP + workbook.xml and avoids silent overwrite
        let bytes = fs::read(root.join(&created.rel_path)).unwrap();
        let b64 = BASE64_STANDARD.encode(&bytes);
        let imported = import_xlsx_file_inner(&root, "Quatation", "Custom_Budget.xlsx", &b64).unwrap();
        assert_eq!(imported.rel_path, "Quatation/Custom_Budget_1.xlsx");

        let bad_zip = BASE64_STANDARD.encode(b"not a zip file");
        assert!(import_xlsx_file_inner(&root, "Quatation", "bad.xlsx", &bad_zip).is_err());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_real_template_copy_edit_preserves_assets_and_syncs_db() {
        let root = make_temp_workspace("real_tpl");
        let Ok(real_tpl) = crate::excel::resolve_template_path(&crate::db::resolve_ssm_root(), "QT") else {
            let _ = fs::remove_dir_all(&root);
            return;
        };
        fs::copy(&real_tpl, root.join("Templete/ACME_QT_Copy.xlsx")).unwrap();

        let listed = list_xlsx_files_inner(&root).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].category, "template");
        assert_eq!(listed[0].sheet_count, 3);
        assert_eq!(
            listed[0].sheet_names,
            vec!["Quotation", "Company Setup", "Quotation Log"]
        );
        assert!(listed[0].is_template);

        // Edit Company Setup C5 + add a new cell on Quotation sheet (row 42) in one multi-sheet save
        let edits = vec![
            XlsxCellEdit {
                sheet_name: Some("Company Setup".to_string()),
                sheet_index: None,
                cell_ref: "C5".to_string(),
                value: "ACME TEST SDN BHD".to_string(),
                formula: None,
                is_formula: false,
            },
            XlsxCellEdit {
                sheet_name: None,
                sheet_index: Some(1),
                cell_ref: "C18".to_string(),
                value: "TEST BANK BERHAD".to_string(),
                formula: None,
                is_formula: false,
            },
            XlsxCellEdit {
                sheet_name: Some("Quotation".to_string()),
                sheet_index: None,
                cell_ref: "B42".to_string(),
                value: "Studio Extra Row".to_string(),
                formula: None,
                is_formula: false,
            },
        ];
        let save_res = save_xlsx_edits_inner(&root, "Templete/ACME_QT_Copy.xlsx", &edits).unwrap();
        assert_eq!(save_res.cells_updated, 3);

        // Verify all critical OOXML parts + exact SST counts + calcChain preserved (logo-free template)
        let f = File::open(root.join("Templete/ACME_QT_Copy.xlsx")).unwrap();
        let mut z = ZipArchive::new(f).unwrap();
        for asset in [
            "[Content_Types].xml",
            "xl/workbook.xml",
            "xl/styles.xml",
            "xl/sharedStrings.xml",
            "xl/calcChain.xml",
            "xl/worksheets/sheet1.xml",
            "xl/worksheets/sheet2.xml",
            "xl/worksheets/sheet3.xml",
        ] {
            assert!(z.by_name(asset).is_ok(), "Missing asset {asset} after edit");
        }

        let mut s1 = String::new();
        let mut s2 = String::new();
        let mut s3 = String::new();
        let mut sst_xml = String::new();
        z.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut s1).unwrap();
        z.by_name("xl/worksheets/sheet2.xml").unwrap().read_to_string(&mut s2).unwrap();
        z.by_name("xl/worksheets/sheet3.xml").unwrap().read_to_string(&mut s3).unwrap();
        z.by_name("xl/sharedStrings.xml").unwrap().read_to_string(&mut sst_xml).unwrap();
        let expected_refs = count_shared_string_refs_in_sheets([s1.as_str(), s2.as_str(), s3.as_str()]);
        assert!(
            sst_xml.contains(&format!("count=\"{expected_refs}\"")),
            "SharedStrings count mismatch: expected {expected_refs}"
        );
        // Verify C5 retained its original style s="10"
        assert!(s2.contains("<c r=\"C5\" s=\"10\" t=\"s\">"));

        // Verify read-back
        let wb = read_xlsx_workbook_inner(&root, "Templete/ACME_QT_Copy.xlsx").unwrap();
        assert_eq!(wb.sheets.len(), 3);
        let setup_sheet = wb.sheets.iter().find(|s| s.name == "Company Setup").unwrap();
        assert_eq!(find_cell_value(setup_sheet, "C5"), Some("ACME TEST SDN BHD"));
        let qt_sheet = wb.sheets.iter().find(|s| s.name == "Quotation").unwrap();
        assert_eq!(find_cell_value(qt_sheet, "B42"), Some("Studio Extra Row"));

        // Verify sync_xlsx_to_database_inner syncs Company Setup into SQLite
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE company_profile (
                id INTEGER PRIMARY KEY,
                company_name TEXT, ssm_reg_no TEXT, address_line1 TEXT, address_line2 TEXT,
                address_line3 TEXT, correspondence_address TEXT, phone TEXT, email TEXT,
                signatory_name TEXT, signatory_title TEXT, signatory_contact TEXT,
                bank_name TEXT, bank_account_no TEXT, bank_account_name TEXT,
                default_qt_days INTEGER, default_inv_days INTEGER, default_lo_days INTEGER, default_so_days INTEGER,
                updated_at TEXT
            );
            INSERT INTO company_profile (id, company_name, bank_name) VALUES (1, 'OLD CO', 'OLD BANK');
            CREATE TABLE documents (
                id INTEGER PRIMARY KEY, doc_no TEXT, xlsx_path TEXT,
                subtotal_sen INTEGER, discount_sen INTEGER, total_sen INTEGER,
                project_summary TEXT, status TEXT, notes TEXT, updated_at TEXT
            );",
        )
        .unwrap();

        let sync_res =
            sync_xlsx_to_database_inner(&root, &conn, "Templete/ACME_QT_Copy.xlsx").unwrap();
        assert_eq!(sync_res.synced_target, "company_profile");
        let (co_name, bank): (String, String) = conn
            .query_row(
                "SELECT company_name, bank_name FROM company_profile WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(co_name, "ACME TEST SDN BHD");
        assert_eq!(bank, "TEST BANK BERHAD");

        // Verify generated filing sync (documents table totals, summary, status, notes)
        let filing_input = crate::excel::FilingExcelInput {
            doc_type: "QT".to_string(),
            doc_no: "QT-ACME-0001".to_string(),
            party_name: "Test Client".to_string(),
            party_org: "HQ".to_string(),
            party_phone: "+60 10-000 0000".to_string(),
            issue_date: "2026-12-23".to_string(),
            due_date: "2027-01-22".to_string(),
            reference_no: None,
            project_summary: "Initial Summary".to_string(),
            status: "Draft".to_string(),
            notes: "Initial Note".to_string(),
            items: vec![crate::excel::FilingItemInput {
                line_order: 1,
                is_checked: false,
                qty: 2.0,
                description: "Test Service Item".to_string(),
                unit_price_sen: 10000,
                amount_sen: 20000,
            }],
            subtotal_sen: 20000,
            discount_sen: 0,
            total_sen: 20000,
        };
        let (_, filing_rel) = crate::excel::generate_filing_xlsx(
            &crate::db::resolve_ssm_root(),
            &filing_input,
            Some(&root.join("Quatation")),
        )
        .unwrap();

        conn.execute(
            "INSERT INTO documents (id, doc_no, xlsx_path, subtotal_sen, discount_sen, total_sen, project_summary, status, notes)
             VALUES (1, 'QT-ACME-0001', ?1, 20000, 0, 20000, 'Initial Summary', 'Draft', 'Initial Note')",
            params![filing_rel],
        )
        .unwrap();

        // Simulate user editing totals & log sheet in Studio/Excel
        save_xlsx_edits_inner(
            &root,
            &filing_rel,
            &[
                XlsxCellEdit {
                    sheet_name: Some("Quotation".to_string()),
                    sheet_index: None,
                    cell_ref: "E27".to_string(),
                    value: "350.50".to_string(),
                    formula: Some("SUM(E15:E26)".to_string()),
                    is_formula: false,
                },
                XlsxCellEdit {
                    sheet_name: Some("Quotation".to_string()),
                    sheet_index: None,
                    cell_ref: "E28".to_string(),
                    value: "50.50".to_string(),
                    formula: None,
                    is_formula: false,
                },
                XlsxCellEdit {
                    sheet_name: Some("Quotation".to_string()),
                    sheet_index: None,
                    cell_ref: "E29".to_string(),
                    value: "300.00".to_string(),
                    formula: Some("E27-E28".to_string()),
                    is_formula: false,
                },
                XlsxCellEdit {
                    sheet_name: Some("Quotation Log".to_string()),
                    sheet_index: None,
                    cell_ref: "E8".to_string(),
                    value: "Updated Studio Summary".to_string(),
                    formula: None,
                    is_formula: false,
                },
                XlsxCellEdit {
                    sheet_name: Some("Quotation Log".to_string()),
                    sheet_index: None,
                    cell_ref: "G8".to_string(),
                    value: "Approved".to_string(),
                    formula: None,
                    is_formula: false,
                },
            ],
        )
        .unwrap();

        let doc_sync = sync_xlsx_to_database_inner(&root, &conn, &filing_rel).unwrap();
        assert_eq!(doc_sync.synced_target, "document:QT-ACME-0001");
        let (sub, disc, tot, summary, status): (i64, i64, i64, String, String) = conn
            .query_row(
                "SELECT subtotal_sen, discount_sen, total_sen, project_summary, status FROM documents WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!((sub, disc, tot), (35050, 5050, 30000));
        assert_eq!(summary, "Updated Studio Summary");
        assert_eq!(status, "Approved");

        let _ = fs::remove_dir_all(&root);
    }
}
