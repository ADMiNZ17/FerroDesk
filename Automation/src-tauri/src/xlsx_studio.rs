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
    "Claims",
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

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct XlsxBorderEdge {
    pub style: String,
    pub color: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct XlsxBorders {
    pub top: Option<XlsxBorderEdge>,
    pub right: Option<XlsxBorderEdge>,
    pub bottom: Option<XlsxBorderEdge>,
    pub left: Option<XlsxBorderEdge>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct XlsxCellStyle {
    pub style_index: Option<usize>,
    pub font_name: Option<String>,
    pub font_size: Option<f64>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub font_color: Option<String>,
    pub bg_color: Option<String>,
    pub h_align: Option<String>,
    pub v_align: Option<String>,
    pub wrap_text: bool,
    pub num_fmt_id: Option<u32>,
    pub num_fmt: Option<String>,
    pub borders: Option<XlsxBorders>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct XlsxCellStyleOverride {
    pub font_name: Option<String>,
    pub font_size: Option<f64>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    pub font_color: Option<String>,
    pub bg_color: Option<String>,
    pub h_align: Option<String>,
    pub v_align: Option<String>,
    pub wrap_text: Option<bool>,
    pub num_fmt: Option<String>,
    /// Optional uniform border preset: "none" | "thin" | "medium" | "double_bottom"
    pub border_preset: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct XlsxMergeRange {
    pub ref_str: String,
    pub start_row: u32,
    pub start_col: u32,
    pub end_row: u32,
    pub end_col: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct XlsxPageSetup {
    pub orientation: Option<String>,
    pub paper_size: Option<u32>,
    pub scale: Option<u32>,
    pub fit_to_width: Option<u32>,
    pub fit_to_height: Option<u32>,
    pub fit_to_page: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct XlsxCellData {
    pub cell_ref: String,
    pub row: u32,
    pub col: u32,
    pub value: String,
    pub formula: Option<String>,
    pub cell_type: String,
    #[serde(default)]
    pub style: Option<XlsxCellStyle>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct XlsxSheetImage {
    pub id: String,
    /// `"in_cell"` (Excel 365 RichData) or `"over_cells"` (DrawingML anchor)
    pub placement: String,
    /// Origin cell ref, e.g. `"A1"` or `"D3"`
    pub cell_ref: String,
    pub from_row: u32,
    pub from_col: u32,
    pub to_row: u32,
    pub to_col: u32,
    pub alt_text: String,
    pub data_url: String,
    pub width_px: u32,
    pub height_px: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct XlsxImageSaveItem {
    pub sheet_index: usize,
    pub placement: String,
    pub cell_ref: String,
    pub from_row: u32,
    pub from_col: u32,
    pub to_row: u32,
    pub to_col: u32,
    pub alt_text: String,
    pub data_url: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct XlsxSheetData {
    #[serde(default)]
    pub index: usize,
    pub name: String,
    #[serde(default)]
    pub sheet_index: usize,
    #[serde(default)]
    pub max_row: u32,
    #[serde(default)]
    pub max_col: u32,
    #[serde(default)]
    pub cells: Vec<XlsxCellData>,
    #[serde(default)]
    pub merges: Vec<XlsxMergeRange>,
    #[serde(default)]
    pub col_widths: HashMap<u32, f64>,
    #[serde(default)]
    pub row_heights: HashMap<u32, f64>,
    #[serde(default)]
    pub page_setup: Option<XlsxPageSetup>,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub images: Vec<XlsxSheetImage>,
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
    #[serde(default)]
    pub style_override: Option<XlsxCellStyleOverride>,
    /// Optional merge range mutation: `"A1:C1"` adds a merge, `"-A1:C1"` removes it.
    #[serde(default)]
    pub merge_range: Option<String>,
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
    hidden: bool,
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
    let mut search_from = 0usize;
    while let Some(rel) = tag[search_from..].find(&needle) {
        let pos = search_from + rel;
        let boundary_ok = pos == 0
            || tag.as_bytes()[pos - 1].is_ascii_whitespace();
        if boundary_ok {
            let start = pos + needle.len();
            let end_rel = tag[start..].find('"')?;
            return Some(xml_unescape(&tag[start..start + end_rel]));
        }
        search_from = pos + 1;
    }
    None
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
            let hidden = matches!(
                extract_attr(tag, "state").as_deref(),
                Some("hidden") | Some("veryHidden")
            );
            if let Some(zip_path) = rel_map.get(&rid) {
                sheets.push(SheetMeta {
                    name,
                    sheet_id,
                    zip_path: zip_path.clone(),
                    hidden,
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

/* ============================================================================
   OOXML Styles, Colors (RGB / Indexed / Theme+Tint), Merges, Cols, Rows, PageSetup
   ============================================================================ */

const INDEXED_COLORS: [&str; 64] = [
    "#000000", "#FFFFFF", "#FF0000", "#00FF00", "#0000FF", "#FFFF00", "#FF00FF", "#00FFFF",
    "#000000", "#FFFFFF", "#FF0000", "#00FF00", "#0000FF", "#FFFF00", "#FF00FF", "#00FFFF",
    "#800000", "#008000", "#000080", "#808000", "#800080", "#008080", "#C0C0C0", "#808080",
    "#9999FF", "#993366", "#FFFFCC", "#CCFFFF", "#660066", "#FF8080", "#0066CC", "#CCCCFF",
    "#000080", "#FF00FF", "#FFFF00", "#00FFFF", "#800080", "#800000", "#008080", "#0000FF",
    "#00CCFF", "#CCFFFF", "#CCFFCC", "#FFFF99", "#99CCFF", "#FF99CC", "#CC99FF", "#FFCC99",
    "#3366FF", "#33CCCC", "#99CC00", "#FFCC00", "#FF9900", "#FF6600", "#666699", "#969696",
    "#003366", "#339966", "#003300", "#333300", "#993300", "#993366", "#333399", "#333333",
];

const DEFAULT_THEME_COLORS: [&str; 12] = [
    "#FFFFFF", // 0: lt1
    "#000000", // 1: dk1
    "#E7E6E6", // 2: lt2
    "#44546A", // 3: dk2
    "#4472C4", // 4: accent1
    "#ED7D31", // 5: accent2
    "#A5A5A5", // 6: accent3
    "#FFC000", // 7: accent4
    "#5B9BD5", // 8: accent5
    "#70AD47", // 9: accent6
    "#0563C1", // 10: hlink
    "#954F72", // 11: folHlink
];

fn parse_theme_palette(theme_xml: Option<&str>) -> Vec<String> {
    let mut palette: Vec<String> = DEFAULT_THEME_COLORS.iter().map(|s| s.to_string()).collect();
    let Some(xml) = theme_xml else {
        return palette;
    };
    let Some(cs_start) = xml.find("<a:clrScheme") else {
        return palette;
    };
    let cs_end = xml[cs_start..]
        .find("</a:clrScheme>")
        .map(|rel| cs_start + rel)
        .unwrap_or(xml.len());
    let scheme = &xml[cs_start..cs_end];

    let slots = [
        (0usize, "a:lt1"),
        (1, "a:dk1"),
        (2, "a:lt2"),
        (3, "a:dk2"),
        (4, "a:accent1"),
        (5, "a:accent2"),
        (6, "a:accent3"),
        (7, "a:accent4"),
        (8, "a:accent5"),
        (9, "a:accent6"),
        (10, "a:hlink"),
        (11, "a:folHlink"),
    ];
    for (idx, tag_name) in slots {
        let open = format!("<{tag_name}");
        let close = format!("</{tag_name}>");
        if let Some(s) = scheme.find(&open) {
            if let Some(e_rel) = scheme[s..].find(&close) {
                let frag = &scheme[s..s + e_rel];
                let hex = if let Some(p) = frag.find("<a:srgbClr") {
                    frag[p..].find('>').and_then(|g| extract_attr(&frag[p..p + g + 1], "val"))
                } else if let Some(p) = frag.find("<a:sysClr") {
                    frag[p..].find('>').and_then(|g| extract_attr(&frag[p..p + g + 1], "lastClr"))
                } else {
                    None
                };
                if let Some(h) = hex {
                    let clean = h.trim().trim_start_matches('#');
                    if clean.len() == 6 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
                        palette[idx] = format!("#{}", clean.to_ascii_uppercase());
                    }
                }
            }
        }
    }
    palette
}

fn parse_hex_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&clean[0..2], 16).ok()?;
    let g = u8::from_str_radix(&clean[2..4], 16).ok()?;
    let b = u8::from_str_radix(&clean[4..6], 16).ok()?;
    Some((r, g, b))
}

fn apply_ooxml_tint(hex: &str, tint: f64) -> String {
    let Some((r8, g8, b8)) = parse_hex_rgb(hex) else {
        return hex.to_string();
    };
    let r = r8 as f64 / 255.0;
    let g = g8 as f64 / 255.0;
    let b = b8 as f64 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let mut l = (max + min) / 2.0;
    let s = if d == 0.0 {
        0.0
    } else {
        d / (1.0 - (2.0 * l - 1.0).abs())
    };
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };

    let t = tint.clamp(-1.0, 1.0);
    l = if t < 0.0 {
        l * (1.0 + t)
    } else {
        l * (1.0 - t) + t
    }
    .clamp(0.0, 1.0);

    let (nr, ng, nb) = if s == 0.0 {
        (l, l, l)
    } else {
        let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
        let p = 2.0 * l - q;
        let hue2rgb = |mut tc: f64| -> f64 {
            if tc < 0.0 {
                tc += 1.0;
            }
            if tc > 1.0 {
                tc -= 1.0;
            }
            if tc < 1.0 / 6.0 {
                return p + (q - p) * 6.0 * tc;
            }
            if tc < 0.5 {
                return q;
            }
            if tc < 2.0 / 3.0 {
                return p + (q - p) * (2.0 / 3.0 - tc) * 6.0;
            }
            p
        };
        (hue2rgb(h + 1.0 / 3.0), hue2rgb(h), hue2rgb(h - 1.0 / 3.0))
    };

    format!(
        "#{:02X}{:02X}{:02X}",
        (nr * 255.0).round().clamp(0.0, 255.0) as u8,
        (ng * 255.0).round().clamp(0.0, 255.0) as u8,
        (nb * 255.0).round().clamp(0.0, 255.0) as u8
    )
}

fn resolve_ooxml_color_tag(tag: &str, theme_palette: &[String]) -> Option<String> {
    if let Some(rgb) = extract_attr(tag, "rgb") {
        let clean = rgb.trim().trim_start_matches('#');
        if clean.len() == 8 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
            if clean.eq_ignore_ascii_case("00000000") {
                return None;
            }
            return Some(format!("#{}", clean[2..8].to_ascii_uppercase()));
        } else if clean.len() == 6 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(format!("#{}", clean.to_ascii_uppercase()));
        }
    }
    if let Some(theme_str) = extract_attr(tag, "theme") {
        if let Ok(t_idx) = theme_str.trim().parse::<usize>() {
            let base = theme_palette
                .get(t_idx)
                .map(String::as_str)
                .unwrap_or("#000000");
            if let Some(tint_str) = extract_attr(tag, "tint") {
                if let Ok(tint) = tint_str.trim().parse::<f64>() {
                    return Some(apply_ooxml_tint(base, tint));
                }
            }
            return Some(base.to_string());
        }
    }
    if let Some(idx_str) = extract_attr(tag, "indexed") {
        if let Ok(idx) = idx_str.trim().parse::<usize>() {
            if idx < INDEXED_COLORS.len() {
                return Some(INDEXED_COLORS[idx].to_string());
            } else if idx == 64 {
                return Some("#000000".to_string());
            } else if idx == 65 {
                return Some("#FFFFFF".to_string());
            }
        }
    }
    None
}

fn builtin_num_fmt(id: u32) -> Option<&'static str> {
    match id {
        0 => Some("General"),
        1 => Some("0"),
        2 => Some("0.00"),
        3 => Some("#,##0"),
        4 => Some("#,##0.00"),
        9 => Some("0%"),
        10 => Some("0.00%"),
        11 => Some("0.00E+00"),
        14 => Some("dd/mm/yyyy"),
        15 => Some("d-mmm-yy"),
        16 => Some("d-mmm"),
        17 => Some("mmm-yy"),
        20 => Some("h:mm"),
        21 => Some("h:mm:ss"),
        22 => Some("dd/mm/yyyy h:mm"),
        37 => Some("#,##0;(#,##0)"),
        38 => Some("#,##0;[Red](#,##0)"),
        39 => Some("#,##0.00;(#,##0.00)"),
        40 => Some("#,##0.00;[Red](#,##0.00)"),
        44 => Some("\"RM \"#,##0.00"),
        49 => Some("@"),
        _ => None,
    }
}

fn extract_xml_section<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open_needle = format!("<{tag}");
    let mut search = 0usize;
    while let Some(rel) = xml[search..].find(&open_needle) {
        let start = search + rel;
        let next_b = xml.as_bytes().get(start + open_needle.len()).copied();
        if !matches!(next_b, Some(b'>') | Some(b' ') | Some(b'/')) {
            search = start + open_needle.len();
            continue;
        }
        let gt_rel = xml[start..].find('>')?;
        let open_tag = &xml[start..start + gt_rel + 1];
        if open_tag.ends_with("/>") {
            return Some("");
        }
        let body_start = start + gt_rel + 1;
        let close_needle = format!("</{tag}>");
        let close_rel = xml[body_start..].find(&close_needle)?;
        return Some(&xml[body_start..body_start + close_rel]);
    }
    None
}

fn iter_xml_elements<'a>(body: &'a str, tag: &str) -> Vec<(&'a str, &'a str)> {
    let mut out = Vec::new();
    let open_needle = format!("<{tag}");
    let close_needle = format!("</{tag}>");
    let mut cur = 0usize;
    while let Some(rel) = body[cur..].find(&open_needle) {
        let start = cur + rel;
        let next_b = body.as_bytes().get(start + open_needle.len()).copied();
        if !matches!(next_b, Some(b'>') | Some(b' ') | Some(b'/')) {
            cur = start + open_needle.len();
            continue;
        }
        let Some(gt_rel) = body[start..].find('>') else {
            break;
        };
        let open_tag = &body[start..start + gt_rel + 1];
        if open_tag.ends_with("/>") {
            out.push((open_tag, ""));
            cur = start + gt_rel + 1;
        } else {
            let inner_start = start + gt_rel + 1;
            let Some(close_rel) = body[inner_start..].find(&close_needle) else {
                break;
            };
            out.push((open_tag, &body[inner_start..inner_start + close_rel]));
            cur = inner_start + close_rel + close_needle.len();
        }
    }
    out
}

fn has_bool_flag_tag(body: &str, tag: &str) -> bool {
    for (open_tag, _) in iter_xml_elements(body, tag) {
        if let Some(val) = extract_attr(open_tag, "val") {
            let v = val.trim().to_ascii_lowercase();
            if v == "0" || v == "false" || v == "none" {
                return false;
            }
        }
        return true;
    }
    false
}

#[derive(Clone, Debug, Default)]
struct ParsedFont {
    name: Option<String>,
    size: Option<f64>,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    color: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct ParsedStylesheet {
    cell_styles: Vec<XlsxCellStyle>,
}

impl ParsedStylesheet {
    fn parse(styles_xml: Option<&str>, theme_xml: Option<&str>) -> Self {
        let Some(xml) = styles_xml else {
            return Self::default();
        };
        let theme_palette = parse_theme_palette(theme_xml);

        // 1. Custom <numFmts>
        let mut custom_num_fmts: HashMap<u32, String> = HashMap::new();
        if let Some(sec) = extract_xml_section(xml, "numFmts") {
            for (tag, _) in iter_xml_elements(sec, "numFmt") {
                if let (Some(id_s), Some(code)) = (
                    extract_attr(tag, "numFmtId"),
                    extract_attr(tag, "formatCode"),
                ) {
                    if let Ok(id) = id_s.parse::<u32>() {
                        custom_num_fmts.insert(id, code);
                    }
                }
            }
        }

        // 2. <fonts>
        let mut fonts: Vec<ParsedFont> = Vec::new();
        if let Some(sec) = extract_xml_section(xml, "fonts") {
            for (_, body) in iter_xml_elements(sec, "font") {
                let mut f = ParsedFont::default();
                f.bold = has_bool_flag_tag(body, "b");
                f.italic = has_bool_flag_tag(body, "i");
                f.underline = has_bool_flag_tag(body, "u");
                f.strike = has_bool_flag_tag(body, "strike");
                if let Some((sz_tag, _)) = iter_xml_elements(body, "sz").first() {
                    f.size = extract_attr(sz_tag, "val").and_then(|v| v.parse::<f64>().ok());
                }
                if let Some((nm_tag, _)) = iter_xml_elements(body, "name").first() {
                    f.name = extract_attr(nm_tag, "val");
                }
                if let Some((col_tag, _)) = iter_xml_elements(body, "color").first() {
                    f.color = resolve_ooxml_color_tag(col_tag, &theme_palette);
                }
                fonts.push(f);
            }
        }

        // 3. <fills>
        let mut fills: Vec<Option<String>> = Vec::new();
        if let Some(sec) = extract_xml_section(xml, "fills") {
            for (_, body) in iter_xml_elements(sec, "fill") {
                let mut bg: Option<String> = None;
                if let Some((pf_tag, pf_body)) = iter_xml_elements(body, "patternFill").first() {
                    let pt = extract_attr(pf_tag, "patternType")
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    if pt == "solid" {
                        if let Some((fg_tag, _)) = iter_xml_elements(pf_body, "fgColor").first() {
                            bg = resolve_ooxml_color_tag(fg_tag, &theme_palette);
                        }
                        if bg.is_none() {
                            if let Some((bg_tag, _)) = iter_xml_elements(pf_body, "bgColor").first()
                            {
                                bg = resolve_ooxml_color_tag(bg_tag, &theme_palette);
                            }
                        }
                    }
                }
                fills.push(bg);
            }
        }

        // 4. <borders>
        let mut borders: Vec<Option<XlsxBorders>> = Vec::new();
        if let Some(sec) = extract_xml_section(xml, "borders") {
            for (_, body) in iter_xml_elements(sec, "border") {
                let parse_side = |side: &str| -> Option<XlsxBorderEdge> {
                    let (s_tag, s_body) = iter_xml_elements(body, side).into_iter().next()?;
                    let st = extract_attr(s_tag, "style")?;
                    if st.is_empty() || st.eq_ignore_ascii_case("none") {
                        return None;
                    }
                    let color = iter_xml_elements(s_body, "color")
                        .first()
                        .and_then(|(ct, _)| resolve_ooxml_color_tag(ct, &theme_palette))
                        .or_else(|| Some("#334155".to_string()));
                    Some(XlsxBorderEdge { style: st, color })
                };
                let b = XlsxBorders {
                    top: parse_side("top"),
                    right: parse_side("right"),
                    bottom: parse_side("bottom"),
                    left: parse_side("left"),
                };
                if b.top.is_some() || b.right.is_some() || b.bottom.is_some() || b.left.is_some() {
                    borders.push(Some(b));
                } else {
                    borders.push(None);
                }
            }
        }

        // 5. <cellXfs>
        let mut cell_styles: Vec<XlsxCellStyle> = Vec::new();
        if let Some(sec) = extract_xml_section(xml, "cellXfs") {
            for (idx, (xf_tag, xf_body)) in iter_xml_elements(sec, "xf").into_iter().enumerate() {
                let mut st = XlsxCellStyle {
                    style_index: Some(idx),
                    ..Default::default()
                };
                if let Some(fid) = extract_attr(xf_tag, "fontId").and_then(|v| v.parse::<usize>().ok()) {
                    if let Some(f) = fonts.get(fid) {
                        st.font_name = f.name.clone();
                        st.font_size = f.size;
                        st.bold = f.bold;
                        st.italic = f.italic;
                        st.underline = f.underline;
                        st.strike = f.strike;
                        st.font_color = f.color.clone();
                    }
                }
                if let Some(flid) = extract_attr(xf_tag, "fillId").and_then(|v| v.parse::<usize>().ok()) {
                    if let Some(bg) = fills.get(flid) {
                        st.bg_color = bg.clone();
                    }
                }
                if let Some(bid) = extract_attr(xf_tag, "borderId").and_then(|v| v.parse::<usize>().ok()) {
                    if let Some(b) = borders.get(bid) {
                        st.borders = b.clone();
                    }
                }
                if let Some(nfid) = extract_attr(xf_tag, "numFmtId").and_then(|v| v.parse::<u32>().ok()) {
                    st.num_fmt_id = Some(nfid);
                    st.num_fmt = custom_num_fmts
                        .get(&nfid)
                        .cloned()
                        .or_else(|| builtin_num_fmt(nfid).map(ToString::to_string));
                }
                if let Some((al_tag, _)) = iter_xml_elements(xf_body, "alignment").first() {
                    st.h_align = extract_attr(al_tag, "horizontal");
                    st.v_align = extract_attr(al_tag, "vertical");
                    if let Some(wt) = extract_attr(al_tag, "wrapText") {
                        st.wrap_text = wt == "1" || wt.eq_ignore_ascii_case("true");
                    }
                }
                cell_styles.push(st);
            }
        }

        Self { cell_styles }
    }

    fn get(&self, idx: usize) -> Option<&XlsxCellStyle> {
        self.cell_styles.get(idx)
    }
}

fn style_has_visible_decoration(st: &XlsxCellStyle) -> bool {
    st.bg_color.is_some() || st.borders.is_some()
}

fn parse_worksheet_merges(xml: &str) -> Vec<XlsxMergeRange> {
    let mut merges = Vec::new();
    let Some(sec) = extract_xml_section(xml, "mergeCells") else {
        return merges;
    };
    for (tag, _) in iter_xml_elements(sec, "mergeCell") {
        let Some(ref_str) = extract_attr(tag, "ref") else {
            continue;
        };
        let mut parts = ref_str.split(':');
        let (Some(a), Some(b)) = (parts.next(), parts.next()) else {
            continue;
        };
        if let (Ok((r1, c1, _)), Ok((r2, c2, _))) = (parse_cell_ref(a), parse_cell_ref(b)) {
            merges.push(XlsxMergeRange {
                ref_str: ref_str.trim().to_ascii_uppercase(),
                start_row: r1.min(r2),
                start_col: c1.min(c2),
                end_row: r1.max(r2),
                end_col: c1.max(c2),
            });
        }
    }
    merges
}

fn parse_worksheet_col_widths(xml: &str) -> HashMap<u32, f64> {
    let mut widths = HashMap::new();
    let Some(sec) = extract_xml_section(xml, "cols") else {
        return widths;
    };
    for (tag, _) in iter_xml_elements(sec, "col") {
        let Some(min_c) = extract_attr(tag, "min").and_then(|v| v.parse::<u32>().ok()) else {
            continue;
        };
        let Some(max_c) = extract_attr(tag, "max").and_then(|v| v.parse::<u32>().ok()) else {
            continue;
        };
        let Some(w) = extract_attr(tag, "width").and_then(|v| v.parse::<f64>().ok()) else {
            continue;
        };
        if !w.is_finite() || w <= 0.0 {
            continue;
        }
        // Guard against full-sheet column ranges like min=10 max=16384
        let clamped_max = max_c.min(256);
        if min_c >= 1 && min_c <= clamped_max {
            for c in min_c..=clamped_max {
                widths.insert(c, w);
            }
        }
    }
    widths
}

fn parse_worksheet_row_heights(xml: &str) -> HashMap<u32, f64> {
    let mut heights = HashMap::new();
    let Some(sd_sec) = extract_xml_section(xml, "sheetData") else {
        return heights;
    };
    let mut cur = 0usize;
    while let Some(r_rel) = sd_sec[cur..].find("<row ") {
        let r_start = cur + r_rel;
        let Some(gt_rel) = sd_sec[r_start..].find('>') else {
            break;
        };
        let open_tag = &sd_sec[r_start..r_start + gt_rel + 1];
        if let (Some(r), Some(ht)) = (
            extract_attr(open_tag, "r").and_then(|v| v.parse::<u32>().ok()),
            extract_attr(open_tag, "ht").and_then(|v| v.parse::<f64>().ok()),
        ) {
            if ht.is_finite() && ht > 0.0 {
                heights.insert(r, ht);
            }
        }
        cur = r_start + gt_rel + 1;
    }
    heights
}

fn parse_worksheet_page_setup(xml: &str) -> Option<XlsxPageSetup> {
    let fit_to_page = extract_xml_section(xml, "sheetPr")
        .and_then(|sp| {
            iter_xml_elements(sp, "pageSetUpPr")
                .first()
                .and_then(|(t, _)| extract_attr(t, "fitToPage"))
        })
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    let ps_tag = iter_xml_elements(xml, "pageSetup").into_iter().next().map(|(t, _)| t);
    if ps_tag.is_none() && !fit_to_page {
        return None;
    }
    let mut setup = XlsxPageSetup {
        fit_to_page,
        ..Default::default()
    };
    if let Some(tag) = ps_tag {
        setup.orientation = extract_attr(tag, "orientation");
        setup.paper_size = extract_attr(tag, "paperSize").and_then(|v| v.parse::<u32>().ok());
        setup.scale = extract_attr(tag, "scale").and_then(|v| v.parse::<u32>().ok());
        setup.fit_to_width = extract_attr(tag, "fitToWidth").and_then(|v| v.parse::<u32>().ok());
        setup.fit_to_height = extract_attr(tag, "fitToHeight").and_then(|v| v.parse::<u32>().ok());
    }
    Some(setup)
}

fn parse_worksheet_cells(
    xml: &str,
    sst: &StudioSst,
    styles: &ParsedStylesheet,
    merges: &[XlsxMergeRange],
) -> (u32, u32, Vec<XlsxCellData>) {
    let mut cells = Vec::new();
    let mut max_row: u32 = 0;
    let mut max_col: u32 = 0;

    for m in merges {
        if m.end_row > max_row {
            max_row = m.end_row;
        }
        if m.end_col > max_col {
            max_col = m.end_col;
        }
    }

    let Some(sd_open) = xml.find("<sheetData") else {
        return (max_row, max_col, cells);
    };
    let Some(sd_gt) = xml[sd_open..].find('>') else {
        return (max_row, max_col, cells);
    };
    if xml[sd_open..sd_open + sd_gt + 1].ends_with("/>") {
        return (max_row, max_col, cells);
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
        let vm_attr = extract_attr(open_tag, "vm");
        let style_idx = extract_attr(open_tag, "s").and_then(|s| s.parse::<usize>().ok());
        let cell_style = style_idx.and_then(|idx| styles.get(idx)).cloned();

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
            Some("e") => {
                // Excel 365 RichData "Place in Cell" image cells serialize as t="e" vm="N" <v>#VALUE!</v>
                // without a formula. Treat as "rich_image" so GridCraft never renders #VALUE! or logs a formula error.
                if vm_attr.is_some() && formula.is_none() {
                    (String::new(), "rich_image")
                } else {
                    (
                        raw_v.map(|v| xml_unescape(&v)).unwrap_or_default(),
                        "error",
                    )
                }
            }
            _ => {
                let v = raw_v.map(|v| xml_unescape(&v)).unwrap_or_default();
                let ty = if v.is_empty() { "empty" } else { "number" };
                (v, ty)
            }
        };

        let keep_styled_empty = cell_style
            .as_ref()
            .map(style_has_visible_decoration)
            .unwrap_or(false);

        if value.is_empty() && formula.is_none() && !keep_styled_empty && base_type != "rich_image" {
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
            style: cell_style,
        });
    }

    (max_row, max_col, cells)
}

/* ============================================================================
   XLSX Image Parsers: Excel 365 RichData ("in_cell") + DrawingML ("over_cells")
   ============================================================================ */

fn mime_for_media_path(path: &str, bytes: &[u8]) -> &'static str {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else {
        "image/png"
    }
}

fn read_zip_bytes(zip: &mut ZipArchive<File>, path: &str) -> Option<Vec<u8>> {
    let mut entry = zip.by_name(path).ok()?;
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf).ok()?;
    Some(buf)
}

fn resolve_rel_target(base_dir: &str, target: &str) -> String {
    let t = target.trim().replace('\\', "/");
    if let Some(stripped) = t.strip_prefix('/') {
        return stripped.to_string();
    }
    let mut parts: Vec<&str> = base_dir
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    for seg in t.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            parts.pop();
        } else {
            parts.push(seg);
        }
    }
    parts.join("/")
}

fn parse_rels_map(rels_xml: &str, base_dir: &str) -> HashMap<String, (String, String)> {
    let mut out = HashMap::new();
    for (tag, _) in iter_xml_elements(rels_xml, "Relationship") {
        if let (Some(id), Some(target)) = (extract_attr(tag, "Id"), extract_attr(tag, "Target")) {
            let rtype = extract_attr(tag, "Type").unwrap_or_default();
            let resolved = resolve_rel_target(base_dir, &target);
            out.insert(id, (rtype, resolved));
        }
    }
    out
}

#[derive(Clone, Debug)]
struct RichImageAsset {
    data_url: String,
    alt_text: String,
    width_px: u32,
    height_px: u32,
}

/// Parses Excel 365 RichData image definitions (`xl/metadata.xml` + `xl/richData/*` + `xl/media/*`)
/// returning a map from 1-based cell `vm` index -> `RichImageAsset`.
fn parse_workbook_rich_images(zip: &mut ZipArchive<File>) -> HashMap<usize, RichImageAsset> {
    let mut vm_to_asset: HashMap<usize, RichImageAsset> = HashMap::new();

    let read_str = |z: &mut ZipArchive<File>, name: &str| -> Option<String> {
        let mut entry = z.by_name(name).ok()?;
        let mut s = String::new();
        entry.read_to_string(&mut s).ok()?;
        Some(s)
    };

    let Some(meta_xml) = read_str(zip, "xl/metadata.xml") else {
        return vm_to_asset;
    };
    let Some(rv_xml) = read_str(zip, "xl/richData/rdrichvalue.xml") else {
        return vm_to_asset;
    };
    let Some(rv_rel_xml) = read_str(zip, "xl/richData/richValueRel.xml") else {
        return vm_to_asset;
    };
    let Some(rv_rel_rels_xml) = read_str(zip, "xl/richData/_rels/richValueRel.xml.rels") else {
        return vm_to_asset;
    };

    // 1. Parse richValueRel.xml.rels -> rId -> xl/media/imageN.ext
    let rel_map = parse_rels_map(&rv_rel_rels_xml, "xl/richData");

    // 2. Parse richValueRel.xml -> 0-based rel index -> media path
    let mut rel_idx_to_media: Vec<String> = Vec::new();
    for (tag, _) in iter_xml_elements(&rv_rel_xml, "rel") {
        if let Some(rid) = extract_attr(tag, "r:id").or_else(|| extract_attr(tag, "id")) {
            if let Some((_, media_path)) = rel_map.get(&rid) {
                rel_idx_to_media.push(media_path.clone());
            } else {
                rel_idx_to_media.push(String::new());
            }
        }
    }

    // 3. Determine key positions from rdrichvaluestructure.xml (defaults: img=0, text=2)
    let mut img_key_idx: usize = 0;
    let mut text_key_idx: Option<usize> = Some(2);
    if let Some(struct_xml) = read_str(zip, "xl/richData/rdrichvaluestructure.xml") {
        if let Some((_, s_body)) = iter_xml_elements(&struct_xml, "s").first() {
            let mut found_text = None;
            for (k_i, (k_tag, _)) in iter_xml_elements(s_body, "k").iter().enumerate() {
                if let Some(n) = extract_attr(k_tag, "n") {
                    if n.contains("LocalImageIdentifier") {
                        img_key_idx = k_i;
                    } else if n == "Text" || n == "AltText" {
                        found_text = Some(k_i);
                    }
                }
            }
            text_key_idx = found_text;
        }
    }

    // 4. Parse rdrichvalue.xml -> 0-based rv index -> (media_rel_idx, alt_text)
    let mut rv_list: Vec<(usize, String)> = Vec::new();
    for (_, rv_body) in iter_xml_elements(&rv_xml, "rv") {
        let vals: Vec<String> = iter_xml_elements(rv_body, "v")
            .into_iter()
            .map(|(_, inner)| xml_unescape(inner.trim()))
            .collect();
        let rel_i = vals
            .get(img_key_idx)
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(0);
        let alt = text_key_idx
            .and_then(|ti| vals.get(ti))
            .cloned()
            .unwrap_or_else(|| "Picture".to_string());
        rv_list.push((rel_i, alt));
    }

    // 5. Parse xl/metadata.xml: valueMetadata (1-based vm) -> futureMetadata index -> rv index
    let mut future_to_rv: Vec<usize> = Vec::new();
    if let Some(fm_sec) = extract_xml_section(&meta_xml, "futureMetadata") {
        for (_, bk_body) in iter_xml_elements(fm_sec, "bk") {
            let rv_i = iter_xml_elements(bk_body, "xlrd:rvb")
                .first()
                .and_then(|(tag, _)| extract_attr(tag, "i"))
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(future_to_rv.len());
            future_to_rv.push(rv_i);
        }
    }

    let mut vm_to_rv: Vec<usize> = Vec::new();
    if let Some(vm_sec) = extract_xml_section(&meta_xml, "valueMetadata") {
        for (_, bk_body) in iter_xml_elements(vm_sec, "bk") {
            let fm_i = iter_xml_elements(bk_body, "rc")
                .first()
                .and_then(|(tag, _)| extract_attr(tag, "v"))
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(vm_to_rv.len());
            let rv_i = future_to_rv.get(fm_i).copied().unwrap_or(fm_i);
            vm_to_rv.push(rv_i);
        }
    }

    // 6. Cache decoded media assets by path
    let mut media_cache: HashMap<String, (String, u32, u32)> = HashMap::new();
    for (vm_0, &rv_i) in vm_to_rv.iter().enumerate() {
        let Some((rel_i, alt_text)) = rv_list.get(rv_i) else {
            continue;
        };
        let Some(media_path) = rel_idx_to_media.get(*rel_i).filter(|p| !p.is_empty()) else {
            continue;
        };
        let (data_url, w, h) = if let Some(cached) = media_cache.get(media_path) {
            cached.clone()
        } else {
            let Some(bytes) = read_zip_bytes(zip, media_path) else {
                continue;
            };
            let mime = mime_for_media_path(media_path, &bytes);
            let (w, h) = crate::excel::parse_image_dimensions(&bytes).unwrap_or((240, 120));
            let b64 = BASE64_STANDARD.encode(&bytes);
            let url = format!("data:{mime};base64,{b64}");
            media_cache.insert(media_path.clone(), (url.clone(), w, h));
            (url, w, h)
        };
        vm_to_asset.insert(
            vm_0 + 1,
            RichImageAsset {
                data_url,
                alt_text: alt_text.clone(),
                width_px: w,
                height_px: h,
            },
        );
    }

    vm_to_asset
}

fn col_index_to_letters(mut col: u32) -> String {
    let mut chars = Vec::new();
    while col > 0 {
        let rem = (col - 1) % 26;
        chars.push((b'A' + rem as u8) as char);
        col = (col - 1) / 26;
    }
    chars.into_iter().rev().collect()
}

fn parse_sheet_in_cell_images(
    sheet_idx: usize,
    sheet_xml: &str,
    merges: &[XlsxMergeRange],
    rich_map: &HashMap<usize, RichImageAsset>,
) -> Vec<XlsxSheetImage> {
    if rich_map.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let Some(sd_open) = sheet_xml.find("<sheetData") else {
        return out;
    };
    let Some(sd_gt) = sheet_xml[sd_open..].find('>') else {
        return out;
    };
    if sheet_xml[sd_open..sd_open + sd_gt + 1].ends_with("/>") {
        return out;
    }
    let sd_body_start = sd_open + sd_gt + 1;
    let sd_body_end = sheet_xml[sd_body_start..]
        .find("</sheetData>")
        .map(|rel| sd_body_start + rel)
        .unwrap_or(sheet_xml.len());
    let sheet_data = &sheet_xml[sd_body_start..sd_body_end];

    let mut cur = 0usize;
    while let Some(c_rel) = sheet_data[cur..].find("<c ") {
        let c_start = cur + c_rel;
        let Some(gt_rel) = sheet_data[c_start..].find('>') else {
            break;
        };
        let open_tag = &sheet_data[c_start..c_start + gt_rel + 1];
        cur = c_start + gt_rel + 1;

        let Some(vm_str) = extract_attr(open_tag, "vm") else {
            continue;
        };
        let Ok(vm_1based) = vm_str.trim().parse::<usize>() else {
            continue;
        };
        let Some(asset) = rich_map.get(&vm_1based) else {
            continue;
        };
        let Some(raw_ref) = extract_attr(open_tag, "r") else {
            continue;
        };
        let Ok((row, col, cell_ref)) = parse_cell_ref(&raw_ref) else {
            continue;
        };

        let (from_row, from_col, to_row, to_col, origin_ref) = merges
            .iter()
            .find(|m| row >= m.start_row && row <= m.end_row && col >= m.start_col && col <= m.end_col)
            .map(|m| {
                let oref = format!("{}{}", col_index_to_letters(m.start_col), m.start_row);
                (m.start_row, m.start_col, m.end_row, m.end_col, oref)
            })
            .unwrap_or((row, col, row, col, cell_ref));

        out.push(XlsxSheetImage {
            id: format!("in_cell_{sheet_idx}_{origin_ref}"),
            placement: "in_cell".to_string(),
            cell_ref: origin_ref,
            from_row,
            from_col,
            to_row,
            to_col,
            alt_text: asset.alt_text.clone(),
            data_url: asset.data_url.clone(),
            width_px: asset.width_px,
            height_px: asset.height_px,
        });
    }
    out
}

fn extract_tag_i64(frag: &str, tag_with_ns: &str, tag_plain: &str) -> Option<i64> {
    for tag in [tag_with_ns, tag_plain] {
        let open = format!("<{tag}>");
        let close = format!("</{tag}>");
        if let Some(s) = frag.find(&open) {
            let v_start = s + open.len();
            if let Some(e_rel) = frag[v_start..].find(&close) {
                if let Ok(v) = frag[v_start..v_start + e_rel].trim().parse::<i64>() {
                    return Some(v);
                }
            }
        }
    }
    None
}

fn parse_sheet_over_cells_images(
    zip: &mut ZipArchive<File>,
    sheet_idx: usize,
    sheet_zip_path: &str,
) -> Vec<XlsxSheetImage> {
    let mut out = Vec::new();
    let (sheet_dir, sheet_file) = sheet_zip_path
        .rsplit_once('/')
        .unwrap_or(("xl/worksheets", sheet_zip_path));
    let sheet_rels_path = format!("{sheet_dir}/_rels/{sheet_file}.rels");

    let read_str = |z: &mut ZipArchive<File>, name: &str| -> Option<String> {
        let mut entry = z.by_name(name).ok()?;
        let mut s = String::new();
        entry.read_to_string(&mut s).ok()?;
        Some(s)
    };

    let Some(srels_xml) = read_str(zip, &sheet_rels_path) else {
        return out;
    };
    let srels_map = parse_rels_map(&srels_xml, sheet_dir);
    let drawing_paths: Vec<String> = srels_map
        .values()
        .filter(|(rtype, _)| rtype.ends_with("/drawing"))
        .map(|(_, path)| path.clone())
        .collect();

    let mut anchor_seq = 0usize;
    for drawing_path in drawing_paths {
        let Some(dxml) = read_str(zip, &drawing_path) else {
            continue;
        };
        let (d_dir, d_file) = drawing_path
            .rsplit_once('/')
            .unwrap_or(("xl/drawings", &drawing_path));
        let d_rels_path = format!("{d_dir}/_rels/{d_file}.rels");
        let Some(d_rels_xml) = read_str(zip, &d_rels_path) else {
            continue;
        };
        let d_rels = parse_rels_map(&d_rels_xml, d_dir);

        let mut anchor_bodies: Vec<(bool, &str)> = Vec::new();
        for (_, body) in iter_xml_elements(&dxml, "xdr:twoCellAnchor") {
            anchor_bodies.push((true, body));
        }
        for (_, body) in iter_xml_elements(&dxml, "twoCellAnchor") {
            anchor_bodies.push((true, body));
        }
        for (_, body) in iter_xml_elements(&dxml, "xdr:oneCellAnchor") {
            anchor_bodies.push((false, body));
        }
        for (_, body) in iter_xml_elements(&dxml, "oneCellAnchor") {
            anchor_bodies.push((false, body));
        }

        for (is_two_cell, body) in anchor_bodies {
            let from_frag = extract_xml_section(body, "xdr:from")
                .or_else(|| extract_xml_section(body, "from"));
            let Some(f_frag) = from_frag else {
                continue;
            };
            let fc0 = extract_tag_i64(f_frag, "xdr:col", "col").unwrap_or(0).max(0) as u32;
            let fr0 = extract_tag_i64(f_frag, "xdr:row", "row").unwrap_or(0).max(0) as u32;
            let from_col = fc0 + 1;
            let from_row = fr0 + 1;

            let (to_col, to_row) = if is_two_cell {
                if let Some(t_frag) = extract_xml_section(body, "xdr:to")
                    .or_else(|| extract_xml_section(body, "to"))
                {
                    let tc0 = extract_tag_i64(t_frag, "xdr:col", "col").unwrap_or(fc0 as i64).max(0) as u32;
                    let tr0 = extract_tag_i64(t_frag, "xdr:row", "row").unwrap_or(fr0 as i64).max(0) as u32;
                    let tc_off = extract_tag_i64(t_frag, "xdr:colOff", "colOff").unwrap_or(0);
                    let tr_off = extract_tag_i64(t_frag, "xdr:rowOff", "rowOff").unwrap_or(0);
                    let tc_inc = if tc_off > 0 || tc0 == fc0 { tc0 + 1 } else { tc0.max(from_col) };
                    let tr_inc = if tr_off > 0 || tr0 == fr0 { tr0 + 1 } else { tr0.max(from_row) };
                    (tc_inc.max(from_col), tr_inc.max(from_row))
                } else {
                    (from_col + 1, from_row + 2)
                }
            } else {
                (from_col + 2, from_row + 3)
            };

            // Find <a:blip r:embed="rId..."/>
            let blip_rid = iter_xml_elements(body, "a:blip")
                .into_iter()
                .chain(iter_xml_elements(body, "blip"))
                .find_map(|(tag, _)| extract_attr(tag, "r:embed").or_else(|| extract_attr(tag, "embed")));
            let Some(rid) = blip_rid else {
                continue;
            };
            let Some((_, media_path)) = d_rels.get(&rid) else {
                continue;
            };
            let Some(bytes) = read_zip_bytes(zip, media_path) else {
                continue;
            };
            let mime = mime_for_media_path(media_path, &bytes);
            let (width_px, height_px) =
                crate::excel::parse_image_dimensions(&bytes).unwrap_or((240, 120));
            let data_url = format!("data:{mime};base64,{}", BASE64_STANDARD.encode(&bytes));

            let alt_text = iter_xml_elements(body, "xdr:cNvPr")
                .into_iter()
                .chain(iter_xml_elements(body, "cNvPr"))
                .find_map(|(tag, _)| {
                    let descr = extract_attr(tag, "descr").unwrap_or_default();
                    let name = extract_attr(tag, "name").unwrap_or_default();
                    if !descr.is_empty() && !descr.starts_with("FerroDeskLogoBox:") {
                        Some(descr)
                    } else if !name.is_empty() {
                        Some(name)
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| "Picture".to_string());

            anchor_seq += 1;
            out.push(XlsxSheetImage {
                id: format!("over_{sheet_idx}_{anchor_seq}"),
                placement: "over_cells".to_string(),
                cell_ref: format!("{}{}", col_index_to_letters(from_col), from_row),
                from_row,
                from_col,
                to_row,
                to_col,
                alt_text,
                data_url,
                width_px,
                height_px,
            });
        }
    }
    out
}

/// Persists GridCraft workbook images (`"in_cell"` RichData and `"over_cells"` Drawings)
/// atomically back into the `.xlsx` file.
pub fn save_xlsx_images_inner(
    ssm_root: &Path,
    rel_path: &str,
    images: &[XlsxImageSaveItem],
) -> Result<XlsxSaveResult, String> {
    let (abs_path, norm_rel, _) = validate_xlsx_rel_path(ssm_root, rel_path)?;
    if !abs_path.is_file() {
        return Err(format!("XLSX file not found: '{norm_rel}'"));
    }

    let mut specs = Vec::with_capacity(images.len());
    for item in images {
        let b64_payload = if let Some((_, payload)) = item.data_url.split_once(";base64,") {
            payload.trim()
        } else {
            item.data_url.trim()
        };
        if b64_payload.is_empty() {
            continue;
        }
        let bytes = BASE64_STANDARD
            .decode(b64_payload)
            .map_err(|e| format!("Invalid image base64 payload: {e}"))?;
        if bytes.is_empty() {
            continue;
        }
        specs.push(crate::excel::WorkbookImageSpec {
            sheet_index: item.sheet_index,
            placement: item.placement.clone(),
            cell_ref: item.cell_ref.clone(),
            from_row: item.from_row,
            from_col: item.from_col,
            to_row: item.to_row,
            to_col: item.to_col,
            alt_text: item.alt_text.clone(),
            bytes,
        });
    }

    let saved = crate::excel::save_workbook_images_ooxml(&abs_path, &specs)?;
    Ok(XlsxSaveResult {
        rel_path: norm_rel,
        cells_updated: saved,
        message: format!("Saved {saved} image(s) to workbook."),
    })
}

/// Reads all sheets, styles, merges, col widths, row heights, pageSetup, images, and populated cells
/// from an `.xlsx` workbook inside the allowed workspace.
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

    let styles_xml = read_opt(&mut zin, "xl/styles.xml");
    let theme_xml = read_opt(&mut zin, "xl/theme/theme1.xml");
    let styles = ParsedStylesheet::parse(styles_xml.as_deref(), theme_xml.as_deref());
    let rich_images = parse_workbook_rich_images(&mut zin);

    let sheet_metas = parse_workbook_sheets(&wb_xml, &rels_xml);
    let mut sheets = Vec::with_capacity(sheet_metas.len());

    for (idx, meta) in sheet_metas.iter().enumerate() {
        let xml = read_opt(&mut zin, &meta.zip_path).unwrap_or_default();
        let merges = parse_worksheet_merges(&xml);
        let col_widths = parse_worksheet_col_widths(&xml);
        let row_heights = parse_worksheet_row_heights(&xml);
        let page_setup = parse_worksheet_page_setup(&xml);
        let (max_row, max_col, cells) = parse_worksheet_cells(&xml, &sst, &styles, &merges);
        let mut images = parse_sheet_in_cell_images(idx, &xml, &merges, &rich_images);
        let over_imgs = parse_sheet_over_cells_images(&mut zin, idx, &meta.zip_path);
        images.extend(over_imgs);
        sheets.push(XlsxSheetData {
            index: idx,
            name: meta.name.clone(),
            sheet_index: idx,
            max_row,
            max_col,
            cells,
            merges,
            col_widths,
            row_heights,
            page_setup,
            hidden: meta.hidden,
            images,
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

fn find_existing_cell_style_idx(xml: &str, cell_ref: &str) -> Option<usize> {
    let needle = format!("r=\"{cell_ref}\"");
    let pos = xml.find(&needle)?;
    let open_start = xml[..pos].rfind("<c ")?;
    let gt_rel = xml[open_start..].find('>')?;
    let open_tag = &xml[open_start..open_start + gt_rel + 1];
    extract_attr(open_tag, "s").and_then(|s| s.parse::<usize>().ok())
}

fn normalize_hex_argb(color: &str) -> Option<String> {
    let clean = color.trim().trim_start_matches('#');
    if clean.len() == 6 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(format!("FF{}", clean.to_ascii_uppercase()))
    } else if clean.len() == 8 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(clean.to_ascii_uppercase())
    } else {
        None
    }
}

fn append_xml_item_and_bump_count(
    xml: &str,
    section_tag: &str,
    item_xml: &str,
) -> Option<(String, usize)> {
    let open_needle = format!("<{section_tag}");
    let close_needle = format!("</{section_tag}>");
    let mut search = 0usize;
    let start = loop {
        let rel = xml[search..].find(&open_needle)?;
        let candidate = search + rel;
        let next_b = xml.as_bytes().get(candidate + open_needle.len()).copied();
        if matches!(next_b, Some(b'>') | Some(b' ') | Some(b'/')) {
            break candidate;
        }
        search = candidate + open_needle.len();
    };
    let gt_rel = xml[start..].find('>')?;
    let open_end = start + gt_rel + 1;
    let open_tag = &xml[start..open_end];
    let existing_count = extract_attr(open_tag, "count")
        .and_then(|c| c.parse::<usize>().ok())
        .unwrap_or(0);
    let new_idx = existing_count;
    let new_count = existing_count + 1;

    let updated_open = if let Some(c_pos) = open_tag.find("count=\"") {
        let val_start = c_pos + 7;
        let val_end = val_start + open_tag[val_start..].find('"')?;
        format!(
            "{}{}{}",
            &open_tag[..val_start],
            new_count,
            &open_tag[val_end..]
        )
    } else if open_tag.ends_with("/>") {
        format!(
            "{} count=\"{}\">",
            &open_tag[..open_tag.len() - 2],
            new_count
        )
    } else {
        format!(
            "{} count=\"{}\">",
            &open_tag[..open_tag.len() - 1],
            new_count
        )
    };

    if open_tag.ends_with("/>") {
        let open_clean = updated_open.trim_end_matches("/>").trim_end_matches('>');
        let out = format!(
            "{}{open_clean}>{item_xml}</{section_tag}>{}",
            &xml[..start],
            &xml[open_end..]
        );
        return Some((out, new_idx));
    }

    let close_rel = xml[open_end..].find(&close_needle)?;
    let close_pos = open_end + close_rel;
    let mut out = String::with_capacity(xml.len() + item_xml.len() + 32);
    out.push_str(&xml[..start]);
    out.push_str(&updated_open);
    out.push_str(&xml[open_end..close_pos]);
    out.push_str(item_xml);
    out.push_str(&xml[close_pos..]);
    Some((out, new_idx))
}

fn append_custom_num_fmt(xml: &str, format_code: &str) -> Option<(String, u32)> {
    // Check existing custom numFmts first
    let mut max_id = 163u32;
    if let Some(sec) = extract_xml_section(xml, "numFmts") {
        for (tag, _) in iter_xml_elements(sec, "numFmt") {
            if let (Some(id_s), Some(code)) = (
                extract_attr(tag, "numFmtId"),
                extract_attr(tag, "formatCode"),
            ) {
                if let Ok(id) = id_s.parse::<u32>() {
                    if code == format_code {
                        return Some((xml.to_string(), id));
                    }
                    if id > max_id {
                        max_id = id;
                    }
                }
            }
        }
    }
    let next_id = max_id + 1;
    let item = format!(
        "<numFmt numFmtId=\"{next_id}\" formatCode=\"{}\"/>",
        xml_escape(format_code)
    );
    if extract_xml_section(xml, "numFmts").is_some() {
        let (updated, _) = append_xml_item_and_bump_count(xml, "numFmts", &item)?;
        Some((updated, next_id))
    } else if let Some(fonts_pos) = xml.find("<fonts") {
        let mut out = String::with_capacity(xml.len() + item.len() + 40);
        out.push_str(&xml[..fonts_pos]);
        out.push_str(&format!("<numFmts count=\"1\">{item}</numFmts>"));
        out.push_str(&xml[fonts_pos..]);
        Some((out, next_id))
    } else {
        None
    }
}

fn apply_style_override_to_styles_xml(
    styles_xml: &str,
    parsed: &ParsedStylesheet,
    base_xf_idx: Option<usize>,
    ov: &XlsxCellStyleOverride,
) -> Option<(String, usize)> {
    let base = base_xf_idx
        .and_then(|idx| parsed.get(idx))
        .cloned()
        .unwrap_or_default();

    // Also pull base xf attributes so untouched indices are preserved verbatim
    let (mut base_font_id, mut base_fill_id, mut base_border_id, mut base_num_fmt_id) =
        (0usize, 0usize, 0usize, base.num_fmt_id.unwrap_or(0));
    if let Some(xf_idx) = base_xf_idx {
        if let Some(sec) = extract_xml_section(styles_xml, "cellXfs") {
            if let Some((xf_tag, _)) = iter_xml_elements(sec, "xf").get(xf_idx) {
                base_font_id = extract_attr(xf_tag, "fontId")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                base_fill_id = extract_attr(xf_tag, "fillId")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                base_border_id = extract_attr(xf_tag, "borderId")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                base_num_fmt_id = extract_attr(xf_tag, "numFmtId")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(base_num_fmt_id);
            }
        }
    }

    let mut working = styles_xml.to_string();

    // 1. Font override
    let font_changed = ov.font_name.is_some()
        || ov.font_size.is_some()
        || ov.bold.is_some()
        || ov.italic.is_some()
        || ov.underline.is_some()
        || ov.strike.is_some()
        || ov.font_color.is_some();
    let final_font_id = if font_changed {
        let bold = ov.bold.unwrap_or(base.bold);
        let italic = ov.italic.unwrap_or(base.italic);
        let underline = ov.underline.unwrap_or(base.underline);
        let strike = ov.strike.unwrap_or(base.strike);
        let size = ov.font_size.or(base.font_size).unwrap_or(11.0);
        let name = ov
            .font_name
            .as_deref()
            .or(base.font_name.as_deref())
            .unwrap_or("Calibri");
        let color_hex = ov
            .font_color
            .as_deref()
            .or(base.font_color.as_deref())
            .and_then(normalize_hex_argb);

        let mut f_xml = String::from("<font>");
        if bold {
            f_xml.push_str("<b/>");
        }
        if italic {
            f_xml.push_str("<i/>");
        }
        if underline {
            f_xml.push_str("<u/>");
        }
        if strike {
            f_xml.push_str("<strike/>");
        }
        f_xml.push_str(&format!("<sz val=\"{size}\"/>"));
        if let Some(argb) = color_hex {
            f_xml.push_str(&format!("<color rgb=\"{argb}\"/>"));
        }
        f_xml.push_str(&format!("<name val=\"{}\"/></font>", xml_escape(name)));
        let (next_xml, idx) = append_xml_item_and_bump_count(&working, "fonts", &f_xml)?;
        working = next_xml;
        idx
    } else {
        base_font_id
    };

    // 2. Fill override
    let final_fill_id = if let Some(ref bg) = ov.bg_color {
        if bg.is_empty() || bg.eq_ignore_ascii_case("none") || bg.eq_ignore_ascii_case("transparent") {
            0usize
        } else if let Some(argb) = normalize_hex_argb(bg) {
            let fill_xml = format!(
                "<fill><patternFill patternType=\"solid\"><fgColor rgb=\"{argb}\"/><bgColor indexed=\"64\"/></patternFill></fill>"
            );
            let (next_xml, idx) = append_xml_item_and_bump_count(&working, "fills", &fill_xml)?;
            working = next_xml;
            idx
        } else {
            base_fill_id
        }
    } else {
        base_fill_id
    };

    // 3. Border override
    let final_border_id = if let Some(ref preset) = ov.border_preset {
        let p = preset.trim().to_ascii_lowercase();
        let b_xml = match p.as_str() {
            "none" => "<border><left/><right/><top/><bottom/><diagonal/></border>".to_string(),
            "thin" => "<border><left style=\"thin\"><color rgb=\"FF94A3B8\"/></left><right style=\"thin\"><color rgb=\"FF94A3B8\"/></right><top style=\"thin\"><color rgb=\"FF94A3B8\"/></top><bottom style=\"thin\"><color rgb=\"FF94A3B8\"/></bottom><diagonal/></border>".to_string(),
            "medium" => "<border><left style=\"medium\"><color rgb=\"FF1E293B\"/></left><right style=\"medium\"><color rgb=\"FF1E293B\"/></right><top style=\"medium\"><color rgb=\"FF1E293B\"/></top><bottom style=\"medium\"><color rgb=\"FF1E293B\"/></bottom><diagonal/></border>".to_string(),
            "double_bottom" => "<border><left/><right/><top style=\"thin\"><color rgb=\"FF1E293B\"/></top><bottom style=\"double\"><color rgb=\"FF1E293B\"/></bottom><diagonal/></border>".to_string(),
            _ => String::new(),
        };
        if !b_xml.is_empty() {
            let (next_xml, idx) = append_xml_item_and_bump_count(&working, "borders", &b_xml)?;
            working = next_xml;
            idx
        } else {
            base_border_id
        }
    } else {
        base_border_id
    };

    // 4. Number format override
    let final_num_fmt_id = if let Some(ref nf) = ov.num_fmt {
        let trimmed = nf.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("General") {
            0u32
        } else if trimmed == "0" {
            1
        } else if trimmed == "0.00" {
            2
        } else if trimmed == "#,##0" {
            3
        } else if trimmed == "#,##0.00" {
            4
        } else if trimmed == "0%" {
            9
        } else if trimmed == "0.00%" {
            10
        } else if trimmed == "@" {
            49
        } else {
            let (next_xml, id) = append_custom_num_fmt(&working, trimmed)?;
            working = next_xml;
            id
        }
    } else {
        base_num_fmt_id
    };

    // 5. Alignment + XF entry
    let h_align = ov.h_align.as_deref().or(base.h_align.as_deref());
    let v_align = ov.v_align.as_deref().or(base.v_align.as_deref());
    let wrap_text = ov.wrap_text.unwrap_or(base.wrap_text);

    let mut align_attrs = String::new();
    if let Some(ha) = h_align.filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("general")) {
        align_attrs.push_str(&format!(" horizontal=\"{}\"", xml_escape(ha)));
    }
    if let Some(va) = v_align.filter(|s| !s.is_empty()) {
        align_attrs.push_str(&format!(" vertical=\"{}\"", xml_escape(va)));
    }
    if wrap_text {
        align_attrs.push_str(" wrapText=\"1\"");
    }

    let apply_align = if !align_attrs.is_empty() {
        " applyAlignment=\"1\""
    } else {
        ""
    };
    let xf_xml = if align_attrs.is_empty() {
        format!(
            "<xf numFmtId=\"{final_num_fmt_id}\" fontId=\"{final_font_id}\" fillId=\"{final_fill_id}\" borderId=\"{final_border_id}\" xfId=\"0\" applyNumberFormat=\"1\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\"/>"
        )
    } else {
        format!(
            "<xf numFmtId=\"{final_num_fmt_id}\" fontId=\"{final_font_id}\" fillId=\"{final_fill_id}\" borderId=\"{final_border_id}\" xfId=\"0\" applyNumberFormat=\"1\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\"{apply_align}><alignment{align_attrs}/></xf>"
        )
    };

    append_xml_item_and_bump_count(&working, "cellXfs", &xf_xml)
}

fn apply_merge_range_mutation(xml: &str, spec: &str) -> Result<String, String> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Ok(xml.to_string());
    }
    let (remove, raw_ref) = if let Some(rest) = trimmed.strip_prefix('-') {
        (true, rest.trim().to_ascii_uppercase())
    } else {
        (false, trimmed.to_ascii_uppercase())
    };
    let mut parts = raw_ref.split(':');
    let (Some(a), Some(b), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(format!("Invalid merge range '{spec}'. Expected 'A1:C1'."));
    };
    let (r1, c1, norm_a) = parse_cell_ref(a)?;
    let (r2, c2, norm_b) = parse_cell_ref(b)?;
    let norm_ref = if r1 < r2 || (r1 == r2 && c1 <= c2) {
        format!("{norm_a}:{norm_b}")
    } else {
        format!("{norm_b}:{norm_a}")
    };

    let mut existing: Vec<String> = parse_worksheet_merges(xml)
        .into_iter()
        .map(|m| m.ref_str)
        .collect();

    if remove {
        existing.retain(|r| !r.eq_ignore_ascii_case(&norm_ref));
    } else if !existing.iter().any(|r| r.eq_ignore_ascii_case(&norm_ref)) {
        existing.push(norm_ref);
    }

    let new_block = if existing.is_empty() {
        String::new()
    } else {
        let mut s = format!("<mergeCells count=\"{}\">", existing.len());
        for r in &existing {
            s.push_str(&format!("<mergeCell ref=\"{r}\"/>"));
        }
        s.push_str("</mergeCells>");
        s
    };

    if let Some(mc_start) = xml.find("<mergeCells") {
        let mc_end = if let Some(gt_rel) = xml[mc_start..].find('>') {
            let open_end = mc_start + gt_rel + 1;
            if xml[mc_start..open_end].ends_with("/>") {
                open_end
            } else if let Some(close_rel) = xml[open_end..].find("</mergeCells>") {
                open_end + close_rel + "</mergeCells>".len()
            } else {
                open_end
            }
        } else {
            mc_start
        };
        return Ok(format!("{}{}{}", &xml[..mc_start], new_block, &xml[mc_end..]));
    }

    if new_block.is_empty() {
        return Ok(xml.to_string());
    }

    // Insert right after </sheetData> (OOXML schema order: sheetData -> mergeCells -> pageMargins -> pageSetup)
    if let Some(sd_end_pos) = xml.find("</sheetData>") {
        let ins = sd_end_pos + "</sheetData>".len();
        return Ok(format!("{}{}{}", &xml[..ins], new_block, &xml[ins..]));
    }
    if let Some(sd_self) = xml.find("<sheetData/>") {
        let ins = sd_self + "<sheetData/>".len();
        return Ok(format!("{}{}{}", &xml[..ins], new_block, &xml[ins..]));
    }
    Ok(xml.to_string())
}

/// Inserts or updates a cell in a worksheet XML, preserving existing cell style (`s="..."`)
/// (or applying `forced_style_idx` when explicitly requested) and maintaining strictly ascending
/// OOXML row and column order.
fn upsert_cell_in_worksheet(
    xml: &str,
    row: u32,
    col: u32,
    cell_ref: &str,
    value: &str,
    formula: Option<&str>,
    forced_style_idx: Option<usize>,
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

    let forced_attr = forced_style_idx
        .map(|idx| format!(" s=\"{idx}\""))
        .unwrap_or_default();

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
                let style_attr = if forced_style_idx.is_some() {
                    forced_attr.clone()
                } else {
                    extract_attr(c_open, "s")
                        .map(|s| format!(" s=\"{s}\""))
                        .unwrap_or_default()
                };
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
            let cell_xml = build_cell_xml(cell_ref, &forced_attr, value, formula, sst);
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
        let cell_xml = build_cell_xml(cell_ref, &forced_attr, value, formula, sst);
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
        let raw_styles = read_opt(&mut zin, "xl/styles.xml");
        let raw_theme = read_opt(&mut zin, "xl/theme/theme1.xml");

        let sheet_metas = parse_workbook_sheets(&raw_wb, &raw_rels);
        let has_sst = zin.by_name("xl/sharedStrings.xml").is_ok();
        let has_calc_chain = zin.by_name("xl/calcChain.xml").is_ok();

        let mut sst_owned = if has_sst {
            read_opt(&mut zin, "xl/sharedStrings.xml").map(|s| StudioSst::parse(&s))
        } else {
            None
        };

        let mut updated_styles_xml: Option<String> = None;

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
            let mut current_xml = sheet_xmls
                .get(&meta.zip_path)
                .cloned()
                .ok_or_else(|| format!("Missing worksheet XML '{}'", meta.zip_path))?;

            // Optional merge range mutation
            if let Some(ref merge_spec) = edit.merge_range.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                current_xml = apply_merge_range_mutation(&current_xml, merge_spec)?;
            }

            // Optional inline style override (only mutates xl/styles.xml when requested!)
            let forced_style_idx = if let Some(ref ov) = edit.style_override {
                let current_styles = updated_styles_xml
                    .as_deref()
                    .or(raw_styles.as_deref());
                if let Some(s_xml) = current_styles {
                    let parsed_s = ParsedStylesheet::parse(Some(s_xml), raw_theme.as_deref());
                    let base_idx = find_existing_cell_style_idx(&current_xml, &norm_cell_ref);
                    if let Some((next_styles, new_xf_idx)) =
                        apply_style_override_to_styles_xml(s_xml, &parsed_s, base_idx, ov)
                    {
                        updated_styles_xml = Some(next_styles);
                        Some(new_xf_idx)
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            };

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
                    forced_style_idx,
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
            } else if name == "xl/styles.xml" && updated_styles_xml.is_some() {
                if let Some(ref s_xml) = updated_styles_xml {
                    zout.write_all(s_xml.as_bytes())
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

/// Atomically appends a new blank worksheet to an existing `.xlsx` workbook, preserving all
/// existing worksheets, styles, merges, drawings, sharedStrings, and calcChain.
pub fn add_xlsx_sheet_inner(
    ssm_root: &Path,
    rel_path: &str,
    requested_name: Option<&str>,
) -> Result<XlsxWorkbookData, String> {
    let (abs_path, norm_rel, _) = validate_xlsx_rel_path(ssm_root, rel_path)?;
    if !abs_path.is_file() {
        return Err(format!("XLSX file not found: '{norm_rel}'"));
    }

    let tmp_path = unique_temp_path(&abs_path);
    {
        let src_file = File::open(&abs_path)
            .map_err(|e| format!("Failed to open '{}': {e}", abs_path.display()))?;
        let mut zin = ZipArchive::new(src_file)
            .map_err(|e| format!("Failed to read XLSX archive '{norm_rel}': {e}"))?;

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
        let raw_ct = read_opt(&mut zin, "[Content_Types].xml")
            .ok_or_else(|| format!("Malformed XLSX '{norm_rel}': missing [Content_Types].xml"))?;

        let sheet_metas = parse_workbook_sheets(&raw_wb, &raw_rels);

        // Build sanitized unique sheet name (Excel max 31 chars, forbidden []:*?/\ )
        let cleaned_req: String = requested_name
            .unwrap_or("")
            .trim()
            .chars()
            .filter(|c| !matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\'))
            .take(31)
            .collect();
        let base_name = if cleaned_req.is_empty() {
            format!("Sheet{}", sheet_metas.len() + 1)
        } else {
            cleaned_req
        };
        let mut final_name = base_name.clone();
        let mut suffix = 2usize;
        while sheet_metas
            .iter()
            .any(|m| m.name.eq_ignore_ascii_case(&final_name))
        {
            let tail = format!(" ({suffix})");
            let prefix: String = base_name
                .chars()
                .take(31usize.saturating_sub(tail.len()))
                .collect();
            final_name = format!("{prefix}{tail}");
            suffix += 1;
        }

        // Next unused sheetId
        let max_sheet_id = sheet_metas
            .iter()
            .filter_map(|m| m.sheet_id.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        let new_sheet_id = max_sheet_id + 1;

        // Next unused rId in workbook.xml.rels
        let mut max_rid = 0u32;
        for (tag, _) in iter_xml_elements(&raw_rels, "Relationship") {
            if let Some(id) = extract_attr(tag, "Id") {
                if let Some(num) = id.strip_prefix("rId").and_then(|n| n.parse::<u32>().ok()) {
                    if num > max_rid {
                        max_rid = num;
                    }
                }
            }
        }
        let new_rid = format!("rId{}", max_rid + 1);

        // Next unused worksheet file path xl/worksheets/sheet{N}.xml
        let mut sheet_file_num = sheet_metas.len() + 1;
        while zin
            .by_name(&format!("xl/worksheets/sheet{sheet_file_num}.xml"))
            .is_ok()
        {
            sheet_file_num += 1;
        }
        let new_sheet_zip_path = format!("xl/worksheets/sheet{sheet_file_num}.xml");
        let new_sheet_rel_target = format!("worksheets/sheet{sheet_file_num}.xml");

        let sheets_close = raw_wb
            .find("</sheets>")
            .ok_or_else(|| "Malformed xl/workbook.xml: missing </sheets>.".to_string())?;
        let new_wb = format!(
            "{}<sheet name=\"{}\" sheetId=\"{}\" r:id=\"{}\"/>{}",
            &raw_wb[..sheets_close],
            xml_escape(&final_name),
            new_sheet_id,
            new_rid,
            &raw_wb[sheets_close..]
        );

        let rels_close = raw_rels
            .find("</Relationships>")
            .ok_or_else(|| "Malformed workbook.xml.rels: missing </Relationships>.".to_string())?;
        let new_rels = format!(
            "{}<Relationship Id=\"{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"{}\"/>{}",
            &raw_rels[..rels_close],
            new_rid,
            new_sheet_rel_target,
            &raw_rels[rels_close..]
        );

        let ct_close = raw_ct
            .find("</Types>")
            .ok_or_else(|| "Malformed [Content_Types].xml: missing </Types>.".to_string())?;
        let new_ct = format!(
            "{}<Override PartName=\"/{}\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>{}",
            &raw_ct[..ct_close],
            new_sheet_zip_path,
            &raw_ct[ct_close..]
        );

        let blank_sheet_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
            <worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
            <sheetData/>\
            <pageMargins left=\"0.5\" right=\"0.5\" top=\"0.5\" bottom=\"0.5\" header=\"0.3\" footer=\"0.3\"/>\
            <pageSetup paperSize=\"9\" orientation=\"portrait\"/>\
            </worksheet>";

        let dst_file = File::create(&tmp_path)
            .map_err(|e| format!("Failed to create temp XLSX {}: {e}", tmp_path.display()))?;
        let mut zout = ZipWriter::new(dst_file);

        for i in 0..zin.len() {
            let mut entry = zin
                .by_index(i)
                .map_err(|e| format!("Failed to iterate ZIP entry #{i}: {e}"))?;
            let name = entry.name().to_string();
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
                zout.write_all(new_ct.as_bytes())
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

        let new_opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zout.start_file(&new_sheet_zip_path, new_opts)
            .map_err(|e| format!("Failed to add worksheet {new_sheet_zip_path}: {e}"))?;
        zout.write_all(blank_sheet_xml.as_bytes())
            .map_err(|e| format!("Write error on {new_sheet_zip_path}: {e}"))?;

        zout.finish()
            .map_err(|e| format!("Failed to finalize temp XLSX {}: {e}", tmp_path.display()))?;
    }

    atomic_replace(&tmp_path, &abs_path)?;
    read_xlsx_workbook_inner(ssm_root, &norm_rel)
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
                ..Default::default()
            },
            XlsxCellEdit {
                sheet_name: None,
                sheet_index: Some(0),
                cell_ref: "A1".to_string(),
                value: "ACME TEST SDN BHD".to_string(),
                formula: None,
                is_formula: false,
                ..Default::default()
            },
            XlsxCellEdit {
                sheet_name: Some("Sheet1".to_string()),
                sheet_index: None,
                cell_ref: "B2".to_string(),
                value: "100".to_string(),
                formula: None,
                is_formula: false,
                ..Default::default()
            },
            XlsxCellEdit {
                sheet_name: Some("Sheet1".to_string()),
                sheet_index: None,
                cell_ref: "A2".to_string(),
                value: "Item & Labor".to_string(),
                formula: None,
                is_formula: false,
                ..Default::default()
            },
            XlsxCellEdit {
                sheet_name: None,
                sheet_index: Some(0),
                cell_ref: "B4".to_string(),
                value: "=SUM(B2:B3)".to_string(),
                formula: None,
                is_formula: true,
                ..Default::default()
            },
            XlsxCellEdit {
                sheet_name: Some("Sheet1".to_string()),
                sheet_index: None,
                cell_ref: "C1".to_string(),
                value: "TRUE".to_string(),
                formula: None,
                is_formula: false,
                ..Default::default()
            },
            XlsxCellEdit {
                sheet_name: Some("Sheet1".to_string()),
                sheet_index: None,
                cell_ref: "A10".to_string(),
                value: "00012345".to_string(),
                formula: None,
                is_formula: false,
                ..Default::default()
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
                ..Default::default()
            },
            XlsxCellEdit {
                sheet_name: None,
                sheet_index: Some(1),
                cell_ref: "C18".to_string(),
                value: "TEST BANK BERHAD".to_string(),
                formula: None,
                is_formula: false,
                ..Default::default()
            },
            XlsxCellEdit {
                sheet_name: Some("Quotation".to_string()),
                sheet_index: None,
                cell_ref: "B42".to_string(),
                value: "Studio Extra Row".to_string(),
                formula: None,
                is_formula: false,
                ..Default::default()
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
                    ..Default::default()
                },
                XlsxCellEdit {
                    sheet_name: Some("Quotation".to_string()),
                    sheet_index: None,
                    cell_ref: "E28".to_string(),
                    value: "50.50".to_string(),
                    formula: None,
                    is_formula: false,
                    ..Default::default()
                },
                XlsxCellEdit {
                    sheet_name: Some("Quotation".to_string()),
                    sheet_index: None,
                    cell_ref: "E29".to_string(),
                    value: "300.00".to_string(),
                    formula: Some("E27-E28".to_string()),
                    is_formula: false,
                    ..Default::default()
                },
                XlsxCellEdit {
                    sheet_name: Some("Quotation Log".to_string()),
                    sheet_index: None,
                    cell_ref: "E8".to_string(),
                    value: "Updated Studio Summary".to_string(),
                    formula: None,
                    is_formula: false,
                    ..Default::default()
                },
                XlsxCellEdit {
                    sheet_name: Some("Quotation Log".to_string()),
                    sheet_index: None,
                    cell_ref: "G8".to_string(),
                    value: "Approved".to_string(),
                    formula: None,
                    is_formula: false,
                    ..Default::default()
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

    #[test]
    fn test_styles_merges_cols_rows_pagesetup_and_add_sheet() {
        let root = make_temp_workspace("rich_styles");
        // 1. Test theme+tint, indexed, and rgb color resolution in ParsedStylesheet
        let sample_styles = r##"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
        <styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
          <numFmts count="1">
            <numFmt numFmtId="165" formatCode="&quot;RM &quot;#,##0.00"/>
          </numFmts>
          <fonts count="3">
            <font><sz val="11"/><color theme="1"/><name val="Calibri"/></font>
            <font><b/><i/><u/><sz val="14"/><color rgb="FFFFFFFF"/><name val="Segoe UI"/></font>
            <font><sz val="10"/><color indexed="2"/><name val="Calibri"/></font>
          </fonts>
          <fills count="4">
            <fill><patternFill patternType="none"/></fill>
            <fill><patternFill patternType="gray125"/></fill>
            <fill><patternFill patternType="solid"><fgColor rgb="FF1E293B"/></patternFill></fill>
            <fill><patternFill patternType="solid"><fgColor theme="4" tint="0.5"/></patternFill></fill>
          </fills>
          <borders count="2">
            <border><left/><right/><top/><bottom/><diagonal/></border>
            <border>
              <left style="thin"><color rgb="FFCBD5E1"/></left>
              <right style="thin"><color rgb="FFCBD5E1"/></right>
              <top style="medium"><color rgb="FF1E293B"/></top>
              <bottom style="double"><color rgb="FF1E293B"/></bottom>
              <diagonal/>
            </border>
          </borders>
          <cellXfs count="3">
            <xf numFmtId="0" fontId="0" fillId="0" borderId="0"/>
            <xf numFmtId="165" fontId="1" fillId="2" borderId="1" applyAlignment="1">
              <alignment horizontal="center" vertical="center" wrapText="1"/>
            </xf>
            <xf numFmtId="9" fontId="2" fillId="3" borderId="0"/>
          </cellXfs>
        </styleSheet>"##;

        let parsed = ParsedStylesheet::parse(Some(sample_styles), None);
        assert_eq!(parsed.cell_styles.len(), 3);
        let st0 = parsed.get(0).unwrap();
        assert_eq!(st0.bg_color, None);
        assert_eq!(st0.font_color.as_deref(), Some("#000000"));
        let st1 = parsed.get(1).unwrap();
        assert!(st1.bold && st1.italic && st1.underline);
        assert_eq!(st1.font_name.as_deref(), Some("Segoe UI"));
        assert_eq!(st1.font_size, Some(14.0));
        assert_eq!(st1.font_color.as_deref(), Some("#FFFFFF"));
        assert_eq!(st1.bg_color.as_deref(), Some("#1E293B"));
        assert_eq!(st1.h_align.as_deref(), Some("center"));
        assert_eq!(st1.v_align.as_deref(), Some("center"));
        assert!(st1.wrap_text);
        assert_eq!(st1.num_fmt.as_deref(), Some("\"RM \"#,##0.00"));
        let b1 = st1.borders.as_ref().unwrap();
        assert_eq!(b1.bottom.as_ref().unwrap().style, "double");
        assert_eq!(b1.top.as_ref().unwrap().style, "medium");

        let st2 = parsed.get(2).unwrap();
        assert_eq!(st2.font_color.as_deref(), Some("#FF0000")); // indexed=2
        assert!(st2.bg_color.as_deref().unwrap().starts_with('#')); // theme=4 tint=0.5
        assert_ne!(st2.bg_color.as_deref(), Some("#4472C4")); // tinted lighter!
        assert_eq!(st2.num_fmt.as_deref(), Some("0%"));

        // 2. Test style override + merge_range + add_xlsx_sheet on a real blank workbook
        let created = create_xlsx_file_inner(&root, "Claims", "Style_Test", None).unwrap();
        save_xlsx_edits_inner(
            &root,
            &created.rel_path,
            &[XlsxCellEdit {
                sheet_name: Some("Sheet1".to_string()),
                sheet_index: Some(0),
                cell_ref: "A1".to_string(),
                value: "Monthly Budget".to_string(),
                formula: None,
                is_formula: false,
                style_override: Some(XlsxCellStyleOverride {
                    bold: Some(true),
                    font_size: Some(16.0),
                    font_color: Some("#1E3A5F".to_string()),
                    bg_color: Some("#E2E8F0".to_string()),
                    h_align: Some("center".to_string()),
                    wrap_text: Some(true),
                    border_preset: Some("thin".to_string()),
                    ..Default::default()
                }),
                merge_range: Some("A1:D1".to_string()),
            }],
        )
        .unwrap();

        let wb = read_xlsx_workbook_inner(&root, &created.rel_path).unwrap();
        let sh = &wb.sheets[0];
        assert_eq!(sh.merges.len(), 1);
        assert_eq!(sh.merges[0].ref_str, "A1:D1");
        assert_eq!(sh.merges[0].end_col, 4);
        let a1 = sh.cells.iter().find(|c| c.cell_ref == "A1").unwrap();
        let a1s = a1.style.as_ref().unwrap();
        assert!(a1s.bold);
        assert_eq!(a1s.font_size, Some(16.0));
        assert_eq!(a1s.font_color.as_deref(), Some("#1E3A5F"));
        assert_eq!(a1s.bg_color.as_deref(), Some("#E2E8F0"));
        assert_eq!(a1s.h_align.as_deref(), Some("center"));
        assert!(a1s.wrap_text);
        assert!(a1s.borders.is_some());

        // Add a second worksheet and confirm Sheet1 merges & styles survive untouched
        let wb2 = add_xlsx_sheet_inner(&root, &created.rel_path, Some("Summary")).unwrap();
        assert_eq!(wb2.sheets.len(), 2);
        assert_eq!(wb2.sheets[1].name, "Summary");
        assert_eq!(wb2.sheets[0].merges.len(), 1);
        assert_eq!(
            wb2.sheets[0]
                .cells
                .iter()
                .find(|c| c.cell_ref == "A1")
                .unwrap()
                .style
                .as_ref()
                .unwrap()
                .bg_color
                .as_deref(),
            Some("#E2E8F0")
        );

        // 3. Also verify real Quotation_Template parses styles, merges, col_widths, row_heights, page_setup
        if let Ok(real_tpl) = crate::excel::resolve_template_path(&crate::db::resolve_ssm_root(), "QT") {
            fs::copy(&real_tpl, root.join("Templete/QT_Style_Audit.xlsx")).unwrap();
            let qtwb = read_xlsx_workbook_inner(&root, "Templete/QT_Style_Audit.xlsx").unwrap();
            let s0 = &qtwb.sheets[0];
            assert!(!s0.merges.is_empty(), "Expected merged cells in Quotation template");
            assert!(!s0.col_widths.is_empty(), "Expected col_widths in Quotation template");
            assert!(!s0.row_heights.is_empty(), "Expected row_heights in Quotation template");
            assert!(s0.page_setup.is_some(), "Expected page_setup in Quotation template");
            assert_eq!(s0.page_setup.as_ref().unwrap().paper_size, Some(9));
            assert!(s0.cells.iter().any(|c| c.style.is_some()), "Expected parsed styles on cells");
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_richdata_in_cell_and_over_cells_roundtrip_and_zero_formula_errors() {
        let root = std::env::temp_dir().join(format!(
            "ferrodesk_xlsx_studio_images_rt_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("Templete")).unwrap();

        let claim_tpl = crate::claims::regenerate_claim_template(&root).unwrap();

        // Build synthetic 1949x554 landscape PNG & 1024x1024 square PNG
        let mut land_png = vec![
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let mut sq_png = land_png.clone();
        land_png[16..20].copy_from_slice(&1949u32.to_be_bytes());
        land_png[20..24].copy_from_slice(&554u32.to_be_bytes());
        sq_png[16..20].copy_from_slice(&1024u32.to_be_bytes());
        sq_png[20..24].copy_from_slice(&1024u32.to_be_bytes());

        let land = crate::excel::LogoAsset {
            variant: "landscape",
            bytes: &land_png,
            width: 1949,
            height: 554,
            aspect_ratio: 1949.0 / 554.0,
        };
        let port = crate::excel::LogoAsset {
            variant: "portrait",
            bytes: &sq_png,
            width: 1024,
            height: 1024,
            aspect_ratio: 1.0,
        };

        // 1. Auto-place logos in Claim_Form_Template via Excel 365 native RichData ("in_cell")
        crate::excel::sync_template_logos_smart(&claim_tpl, Some(&land), Some(&port))
            .unwrap()
            .expect("Expected smart logo sync result");

        // 2. Read back in GridCraft via read_xlsx_workbook_inner
        let wb = read_xlsx_workbook_inner(&root, "Templete/Claim_Form_Template.xlsx").unwrap();
        assert_eq!(wb.sheets[0].images.len(), 1);
        let img0 = &wb.sheets[0].images[0];
        assert_eq!(img0.placement, "in_cell");
        assert_eq!(img0.cell_ref, "A1");
        assert_eq!((img0.from_row, img0.from_col, img0.to_row, img0.to_col), (1, 1, 4, 2));
        assert_eq!(img0.alt_text, "Company Logo");
        assert_eq!((img0.width_px, img0.height_px), (1949, 554));
        assert!(img0.data_url.starts_with("data:image/png;base64,"));

        // Detail sheets (sheets 1..=4) should have square/portrait 1024x1024 in A1:B3
        for idx in 1..=4 {
            assert_eq!(wb.sheets[idx].images.len(), 1);
            let dimg = &wb.sheets[idx].images[0];
            assert_eq!(dimg.placement, "in_cell");
            assert_eq!((dimg.from_row, dimg.from_col, dimg.to_row, dimg.to_col), (1, 1, 3, 2));
            assert_eq!((dimg.width_px, dimg.height_px), (1024, 1024));
        }

        // CRITICAL: A1 cell must be cell_type="rich_image" with empty value (NEVER "#VALUE!"),
        // and gridcraft_engine MUST report 0 formula audit errors!
        let a1 = wb.sheets[0].cells.iter().find(|c| c.cell_ref == "A1").unwrap();
        assert_eq!(a1.cell_type, "rich_image");
        assert_eq!(a1.value, "");
        let eval = crate::gridcraft_engine::evaluate_workbook(&wb, &[]);
        assert_eq!(
            eval.error_count, 0,
            "RichData in_cell images must NEVER trigger Formula Audit errors: {:?}",
            eval.errors
        );

        // 3. Toggle Sheet 0 logo to "over_cells" while keeping Sheet 1 logo "in_cell", and save!
        let save_items = vec![
            XlsxImageSaveItem {
                sheet_index: 0,
                placement: "over_cells".to_string(),
                cell_ref: "A1".to_string(),
                from_row: 1,
                from_col: 1,
                to_row: 4,
                to_col: 2,
                alt_text: "Company Logo".to_string(),
                data_url: img0.data_url.clone(),
            },
            XlsxImageSaveItem {
                sheet_index: 1,
                placement: "in_cell".to_string(),
                cell_ref: "A1".to_string(),
                from_row: 1,
                from_col: 1,
                to_row: 3,
                to_col: 2,
                alt_text: "Company Logo".to_string(),
                data_url: wb.sheets[1].images[0].data_url.clone(),
            },
        ];
        let saved =
            save_xlsx_images_inner(&root, "Templete/Claim_Form_Template.xlsx", &save_items)
                .unwrap();
        assert_eq!(saved.cells_updated, 2);

        // 4. Re-read workbook: Sheet 0 is now "over_cells", Sheet 1 is still "in_cell", 0 formula errors!
        let wb2 = read_xlsx_workbook_inner(&root, "Templete/Claim_Form_Template.xlsx").unwrap();
        assert_eq!(wb2.sheets[0].images.len(), 1);
        assert_eq!(wb2.sheets[0].images[0].placement, "over_cells");
        assert_eq!(wb2.sheets[0].images[0].from_row, 1);
        assert_eq!(wb2.sheets[0].images[0].from_col, 1);
        assert_eq!(wb2.sheets[1].images.len(), 1);
        assert_eq!(wb2.sheets[1].images[0].placement, "in_cell");
        assert_eq!(wb2.sheets[1].images[0].cell_ref, "A1");
        assert_eq!(wb2.sheets[2].images.len(), 0);
        let eval2 = crate::gridcraft_engine::evaluate_workbook(&wb2, &[]);
        assert_eq!(eval2.error_count, 0);

        let _ = fs::remove_dir_all(&root);
    }
}
