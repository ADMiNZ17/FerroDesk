use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

#[derive(Clone, Debug)]
pub struct FilingItemInput {
    pub line_order: i64,
    pub is_checked: bool,
    pub qty: f64,
    pub description: String,
    pub unit_price_sen: i64,
    pub amount_sen: i64,
}

#[derive(Clone, Debug)]
pub struct FilingExcelInput {
    pub doc_type: String,
    pub doc_no: String,
    pub party_name: String,
    pub party_org: String,
    pub party_phone: String,
    pub issue_date: String,
    pub due_date: String,
    pub reference_no: Option<String>,
    pub project_summary: String,
    pub status: String,
    pub notes: String,
    pub items: Vec<FilingItemInput>,
    pub subtotal_sen: i64,
    pub discount_sen: i64,
    pub total_sen: i64,
}

pub fn template_spec(doc_type: &str) -> Result<(&'static str, &'static str, &'static str, &'static str), String> {
    // Returns (template_filename, output_dir_name, filename_suffix, placeholder_doc_no)
    match doc_type {
        "QT" => Ok(("Quotation_Template.xlsx", "Quatation", "Quotation", "QT-COMP-0000")),
        "INV" => Ok(("Invoice_Template.xlsx", "Invoice", "Invoice", "INV-COMP-0000")),
        "LO" => Ok(("Local_Order_Template.xlsx", "Local Order", "Local_Order", "LO-COMP-0000")),
        "SO_ITEMIZED" => Ok(("Service_Order_Itemized_Template.xlsx", "Service Order", "Service_Order", "SO-COMP-0000")),
        "SO_PACKAGE" => Ok(("Service_Order_Package_Template.xlsx", "Service Order", "Service_Order", "SO-COMP-0000")),
        "CLM" => Ok(("Claim_Form_Template.xlsx", "Claims", "Claim_Form", "CLM-COMP-0000")),
        _ => Err(format!("Unknown document type: {doc_type}")),
    }
}

pub fn legacy_template_filename(doc_type: &str) -> Option<&'static str> {
    match doc_type {
        "QT" => Some("ADMNZ_Quotation_Template.xlsx"),
        "INV" => Some("ADMNZ_Invoice_Template.xlsx"),
        "LO" => Some("ADMNZ_Local_Order_Template.xlsx"),
        "SO_ITEMIZED" => Some("ADMNZ_Service_Order_Itemized_Template.xlsx"),
        "SO_PACKAGE" => Some("ADMNZ_Service_Order_Package_Template.xlsx"),
        _ => None,
    }
}

/// Resolves the template `.xlsx` path, preferring normalized neutral filenames (`Quotation_Template.xlsx`, etc.)
/// and gracefully falling back to legacy `ADMNZ_*_Template.xlsx` if present in the user's workspace.
pub fn resolve_template_path(ssm_root: &Path, doc_type: &str) -> Result<PathBuf, String> {
    let (tpl_file, _, _, _) = template_spec(doc_type)?;
    let tpl_dir = ssm_root.join("Templete");
    let primary = tpl_dir.join(tpl_file);
    if primary.is_file() {
        return Ok(primary);
    }
    if let Some(legacy_name) = legacy_template_filename(doc_type) {
        let legacy = tpl_dir.join(legacy_name);
        if legacy.is_file() {
            return Ok(legacy);
        }
    }
    Err(format!(
        "Template not found for {doc_type}: checked '{}'{}",
        primary.display(),
        legacy_template_filename(doc_type)
            .map(|l| format!(" and '{}'", tpl_dir.join(l).display()))
            .unwrap_or_default()
    ))
}

pub fn sanitize_filename(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn xml_unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

pub fn iso_to_excel_serial(iso: &str) -> Result<i64, String> {
    let d = NaiveDate::parse_from_str(iso.trim(), "%Y-%m-%d")
        .map_err(|e| format!("Invalid date '{iso}' (expected YYYY-MM-DD): {e}"))?;
    let epoch = NaiveDate::from_ymd_opt(1899, 12, 30).unwrap();
    Ok((d - epoch).num_days())
}

pub fn sen_to_excel_num(sen: i64) -> String {
    if sen == 0 {
        return "0".to_string();
    }
    let sign = if sen < 0 { "-" } else { "" };
    let abs = sen.abs();
    let rm = abs / 100;
    let cents = abs % 100;
    if cents == 0 {
        format!("{sign}{rm}")
    } else if cents % 10 == 0 {
        format!("{sign}{rm}.{}", cents / 10)
    } else {
        format!("{sign}{rm}.{cents:02}")
    }
}

fn qty_to_excel_num(qty: f64) -> String {
    if (qty.fract()).abs() < 1e-9 {
        format!("{}", qty.round() as i64)
    } else {
        let s = format!("{qty:.4}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

struct SharedStringsTable {
    strings: Vec<String>,
    index_map: HashMap<String, usize>,
}

impl SharedStringsTable {
    fn parse(xml: &str) -> Result<Self, String> {
        let mut strings = Vec::new();
        let mut index_map = HashMap::new();
        let mut cursor = 0usize;

        while let Some(si_start_rel) = xml[cursor..].find("<si>") {
            let si_start = cursor + si_start_rel + 4;
            let si_end_rel = xml[si_start..]
                .find("</si>")
                .ok_or_else(|| "Malformed sharedStrings.xml: missing </si>".to_string())?;
            let si_body = &xml[si_start..si_start + si_end_rel];

            let mut text_val = String::new();
            let mut t_cursor = 0usize;
            while let Some(t_open_rel) = si_body[t_cursor..].find("<t") {
                let t_open = t_cursor + t_open_rel;
                let gt_rel = si_body[t_open..]
                    .find('>')
                    .ok_or_else(|| "Malformed <t> in sharedStrings.xml".to_string())?;
                let content_start = t_open + gt_rel + 1;
                if si_body[t_open..content_start].ends_with("/>") {
                    t_cursor = content_start;
                    continue;
                }
                let t_close_rel = si_body[content_start..]
                    .find("</t>")
                    .ok_or_else(|| "Malformed sharedStrings.xml: missing </t>".to_string())?;
                text_val.push_str(&xml_unescape(&si_body[content_start..content_start + t_close_rel]));
                t_cursor = content_start + t_close_rel + 4;
            }

            let idx = strings.len();
            index_map.entry(text_val.clone()).or_insert(idx);
            strings.push(text_val);
            cursor = si_start + si_end_rel + 5;
        }

        Ok(Self { strings, index_map })
    }

    fn replace_doc_no_placeholders(&mut self, doc_type: &str, placeholder_doc_no: &str, new_doc_no: &str) {
        let prefix_tag = match doc_type {
            "QT" => "QT-",
            "INV" => "INV-",
            "LO" => "LO-",
            "SO_ITEMIZED" | "SO_PACKAGE" => "SO-",
            _ => "",
        };
        let legacy_placeholder = format!("{prefix_tag}ADMNZ-0000");

        let matching_indices: Vec<usize> = self
            .strings
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                s.as_str() == placeholder_doc_no
                    || s.as_str() == legacy_placeholder.as_str()
                    || (!prefix_tag.is_empty()
                        && s.starts_with(prefix_tag)
                        && s.ends_with("-0000"))
            })
            .map(|(i, _)| i)
            .collect();

        for idx in matching_indices {
            let old = self.strings[idx].clone();
            if self.index_map.get(&old) == Some(&idx) {
                self.index_map.remove(&old);
            }
            self.strings[idx] = new_doc_no.to_string();
            self.index_map.entry(new_doc_no.to_string()).or_insert(idx);
        }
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
            if s.starts_with(' ') || s.ends_with(' ') || s.contains('\n') {
                out.push_str(&format!("<si><t xml:space=\"preserve\">{escaped}</t></si>"));
            } else {
                out.push_str(&format!("<si><t>{escaped}</t></si>"));
            }
        }
        out.push_str("</sst>");
        out
    }
}

/// Replaces a single cell tag `<c r="{cell_ref}" .../>` or `<c r="{cell_ref}" ...>...</c>`.
fn replace_cell(xml: &str, cell_ref: &str, replacement: &str) -> Result<String, String> {
    let needle = format!("<c r=\"{cell_ref}\"");
    let start = xml
        .find(&needle)
        .ok_or_else(|| format!("Cell {cell_ref} not found in worksheet XML"))?;
    let after_name = start + needle.len();
    let next_ch = xml[after_name..].chars().next();
    if next_ch != Some(' ') && next_ch != Some('>') && next_ch != Some('/') {
        return Err(format!("Ambiguous match for cell {cell_ref}"));
    }

    // Find end of opening tag
    let rest = &xml[start..];
    let gt_pos = rest
        .find('>')
        .ok_or_else(|| format!("Unclosed tag for cell {cell_ref}"))?;
    let end = if rest.as_bytes()[gt_pos - 1] == b'/' {
        start + gt_pos + 1
    } else {
        let close_rel = xml[start + gt_pos + 1..]
            .find("</c>")
            .ok_or_else(|| format!("Missing </c> for cell {cell_ref}"))?;
        start + gt_pos + 1 + close_rel + 4
    };

    let mut out = String::with_capacity(xml.len() + replacement.len());
    out.push_str(&xml[..start]);
    out.push_str(replacement);
    out.push_str(&xml[end..]);
    Ok(out)
}

/// Replaces an entire `<row r="{row_num}" ...>...</row>` element.
fn replace_row(xml: &str, row_num: usize, replacement: &str) -> Result<String, String> {
    let needle = format!("<row r=\"{row_num}\" ");
    let start = xml
        .find(&needle)
        .ok_or_else(|| format!("Row {row_num} not found in worksheet XML"))?;
    let close_rel = xml[start..]
        .find("</row>")
        .ok_or_else(|| format!("Missing </row> for row {row_num}"))?;
    let end = start + close_rel + 6;

    let mut out = String::with_capacity(xml.len() + replacement.len());
    out.push_str(&xml[..start]);
    out.push_str(replacement);
    out.push_str(&xml[end..]);
    Ok(out)
}

/// Counts how many `<c ... t="s" ...>` cells exist across the provided sheet XML strings.
fn count_shared_string_refs(sheets: &[&str]) -> usize {
    let mut count = 0usize;
    for xml in sheets {
        let mut cursor = 0usize;
        while let Some(c_rel) = xml[cursor..].find("<c r=\"") {
            let c_start = cursor + c_rel;
            let gt_rel = match xml[c_start..].find('>') {
                Some(g) => g,
                None => break,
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

/// Scans every cell with a `<f` tag in Sheet 1 & Sheet 3 and produces a 1-to-1 `xl/calcChain.xml`.
fn build_calc_chain(sheet1_xml: &str, sheet3_xml: &str) -> String {
    let mut entries = String::new();
    for (sheet_id, xml) in [("1", sheet1_xml), ("3", sheet3_xml)] {
        let mut cursor = 0usize;
        while let Some(c_rel) = xml[cursor..].find("<c r=\"") {
            let c_start = cursor + c_rel;
            let ref_start = c_start + 6;
            let ref_end_rel = match xml[ref_start..].find('"') {
                Some(pos) => pos,
                None => break,
            };
            let cell_ref = &xml[ref_start..ref_start + ref_end_rel];

            let gt_rel = match xml[c_start..].find('>') {
                Some(pos) => pos,
                None => break,
            };
            if xml.as_bytes()[c_start + gt_rel - 1] == b'/' {
                cursor = c_start + gt_rel + 1;
                continue;
            }
            let close_rel = match xml[c_start + gt_rel + 1..].find("</c>") {
                Some(pos) => pos,
                None => break,
            };
            let body = &xml[c_start + gt_rel + 1..c_start + gt_rel + 1 + close_rel];
            if body.contains("<f>") || body.contains("<f ") {
                entries.push_str(&format!("<c r=\"{cell_ref}\" i=\"{sheet_id}\"/>"));
            }
            cursor = c_start + gt_rel + 1 + close_rel + 4;
        }
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<calcChain xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">{entries}</calcChain>"
    )
}

fn update_sheet1(
    raw_s1: &str,
    input: &FilingExcelInput,
    sst: &mut SharedStringsTable,
) -> Result<String, String> {
    let mut s1 = raw_s1.to_string();
    let issue_serial = iso_to_excel_serial(&input.issue_date)?;
    let due_serial = iso_to_excel_serial(&input.due_date)?;

    // Document number E9 (works with any custom prefix / placeholder in template)
    if !input.doc_no.trim().is_empty() {
        s1 = replace_cell_string_preserving_style(&s1, "E9", input.doc_no.trim(), sst);
    }

    // Party info A10, A11, A12
    if !input.party_name.trim().is_empty() {
        let idx = sst.intern(input.party_name.trim());
        s1 = replace_cell(&s1, "A10", &format!("<c r=\"A10\" s=\"50\" t=\"s\"><v>{idx}</v></c>"))?;
    }
    if !input.party_org.trim().is_empty() {
        let idx = sst.intern(input.party_org.trim());
        s1 = replace_cell(&s1, "A11", &format!("<c r=\"A11\" s=\"47\" t=\"s\"><v>{idx}</v></c>"))?;
    }
    if !input.party_phone.trim().is_empty() {
        let idx = sst.intern(input.party_phone.trim());
        s1 = replace_cell(&s1, "A12", &format!("<c r=\"A12\" s=\"47\" t=\"s\"><v>{idx}</v></c>"))?;
    }

    // Fixed dates E10 & E11
    s1 = replace_cell(&s1, "E10", &format!("<c r=\"E10\" s=\"4\"><v>{issue_serial}</v></c>"))?;
    s1 = replace_cell(&s1, "E11", &format!("<c r=\"E11\" s=\"4\"><v>{due_serial}</v></c>"))?;

    // Optional reference E12 (INV, LO, SO_ITEMIZED, SO_PACKAGE)
    if input.doc_type != "QT" {
        if let Some(ref ref_no) = input.reference_no {
            if !ref_no.trim().is_empty() {
                let idx = sst.intern(ref_no.trim());
                s1 = replace_cell(&s1, "E12", &format!("<c r=\"E12\" s=\"4\" t=\"s\"><v>{idx}</v></c>"))?;
            }
        }
    }

    // Populate item rows 15..=26
    for i in 0..12usize {
        let r = 15 + i;
        let is_odd = r % 2 == 1;
        let item_opt = input.items.get(i).filter(|it| !it.description.trim().is_empty());

        let new_row = match input.doc_type.as_str() {
            "SO_ITEMIZED" => {
                let (sa, sb, sc, se) = if is_odd {
                    ("8", "8", "10", "11")
                } else {
                    ("12", "12", "14", "15")
                };
                if let Some(it) = item_opt {
                    let chk_idx = sst.intern(if it.is_checked { "☑" } else { "☐" });
                    let desc_idx = sst.intern(it.description.trim());
                    let fee = sen_to_excel_num(it.amount_sen);
                    format!(
                        "<row r=\"{r}\" spans=\"1:5\" ht=\"24\" customHeight=\"1\" x14ac:dyDescent=\"0.3\">\
                         <c r=\"A{r}\" s=\"{sa}\" t=\"s\"><v>{chk_idx}</v></c>\
                         <c r=\"B{r}\" s=\"{sb}\"><f>IF(C{r}&lt;&gt;\"\", COUNTA($C$15:C{r}), \"\")</f><v>{}</v></c>\
                         <c r=\"C{r}\" s=\"{sc}\" t=\"s\"><v>{desc_idx}</v></c>\
                         <c r=\"D{r}\" s=\"{sc}\"/>\
                         <c r=\"E{r}\" s=\"{se}\"><v>{fee}</v></c></row>",
                        i + 1
                    )
                } else {
                    let chk_idx = sst.intern("☐");
                    format!(
                        "<row r=\"{r}\" spans=\"1:5\" ht=\"24\" customHeight=\"1\" x14ac:dyDescent=\"0.3\">\
                         <c r=\"A{r}\" s=\"{sa}\" t=\"s\"><v>{chk_idx}</v></c>\
                         <c r=\"B{r}\" s=\"{sb}\" t=\"str\"><f>IF(C{r}&lt;&gt;\"\", COUNTA($C$15:C{r}), \"\")</f><v/></c>\
                         <c r=\"C{r}\" s=\"{sc}\"/>\
                         <c r=\"D{r}\" s=\"{sc}\"/>\
                         <c r=\"E{r}\" s=\"{se}\"/></row>"
                    )
                }
            }
            "SO_PACKAGE" => {
                let (sa, sb, sc) = if is_odd {
                    ("8", "8", "10")
                } else {
                    ("12", "12", "14")
                };
                if let Some(it) = item_opt {
                    let chk_idx = sst.intern(if it.is_checked { "☑" } else { "☐" });
                    let desc_idx = sst.intern(it.description.trim());
                    format!(
                        "<row r=\"{r}\" spans=\"1:5\" ht=\"24\" customHeight=\"1\" x14ac:dyDescent=\"0.3\">\
                         <c r=\"A{r}\" s=\"{sa}\" t=\"s\"><v>{chk_idx}</v></c>\
                         <c r=\"B{r}\" s=\"{sb}\"><f>IF(C{r}&lt;&gt;\"\", COUNTA($C$15:C{r}), \"\")</f><v>{}</v></c>\
                         <c r=\"C{r}\" s=\"{sc}\" t=\"s\"><v>{desc_idx}</v></c>\
                         <c r=\"D{r}\" s=\"{sc}\"/>\
                         <c r=\"E{r}\" s=\"{sc}\"/></row>",
                        i + 1
                    )
                } else {
                    let chk_idx = sst.intern("☐");
                    format!(
                        "<row r=\"{r}\" spans=\"1:5\" ht=\"24\" customHeight=\"1\" x14ac:dyDescent=\"0.3\">\
                         <c r=\"A{r}\" s=\"{sa}\" t=\"s\"><v>{chk_idx}</v></c>\
                         <c r=\"B{r}\" s=\"{sb}\" t=\"str\"><f>IF(C{r}&lt;&gt;\"\", COUNTA($C$15:C{r}), \"\")</f><v/></c>\
                         <c r=\"C{r}\" s=\"{sc}\"/>\
                         <c r=\"D{r}\" s=\"{sc}\"/>\
                         <c r=\"E{r}\" s=\"{sc}\"/></row>"
                    )
                }
            }
            _ => {
                // QT, INV, LO
                let (sa, sb, sc, sd, se) = if is_odd {
                    ("8", "9", "10", "11", "11")
                } else {
                    ("12", "13", "14", "15", "15")
                };
                if let Some(it) = item_opt {
                    let desc_idx = sst.intern(it.description.trim());
                    let qty_s = qty_to_excel_num(it.qty);
                    let unit_s = sen_to_excel_num(it.unit_price_sen);
                    let amt_s = sen_to_excel_num(it.amount_sen);
                    let e_cell = if r == 15 {
                        format!("<c r=\"E15\" s=\"{se}\"><f t=\"shared\" ref=\"E15:E26\" si=\"0\">IF(AND(B15&lt;&gt;\"\",D15&lt;&gt;\"\"), B15*D15, \"\")</f><v>{amt_s}</v></c>")
                    } else {
                        format!("<c r=\"E{r}\" s=\"{se}\"><f t=\"shared\" si=\"0\"/><v>{amt_s}</v></c>")
                    };
                    format!(
                        "<row r=\"{r}\" spans=\"1:5\" ht=\"24\" customHeight=\"1\" x14ac:dyDescent=\"0.3\">\
                         <c r=\"A{r}\" s=\"{sa}\"><f>IF(C{r}&lt;&gt;\"\", COUNTA($C$15:C{r}), \"\")</f><v>{}</v></c>\
                         <c r=\"B{r}\" s=\"{sb}\"><v>{qty_s}</v></c>\
                         <c r=\"C{r}\" s=\"{sc}\" t=\"s\"><v>{desc_idx}</v></c>\
                         <c r=\"D{r}\" s=\"{sd}\"><v>{unit_s}</v></c>\
                         {e_cell}</row>",
                        i + 1
                    )
                } else {
                    let e_cell = if r == 15 {
                        format!("<c r=\"E15\" s=\"{se}\" t=\"str\"><f t=\"shared\" ref=\"E15:E26\" si=\"0\">IF(AND(B15&lt;&gt;\"\",D15&lt;&gt;\"\"), B15*D15, \"\")</f><v/></c>")
                    } else {
                        format!("<c r=\"E{r}\" s=\"{se}\" t=\"str\"><f t=\"shared\" si=\"0\"/><v/></c>")
                    };
                    format!(
                        "<row r=\"{r}\" spans=\"1:5\" ht=\"24\" customHeight=\"1\" x14ac:dyDescent=\"0.3\">\
                         <c r=\"A{r}\" s=\"{sa}\" t=\"str\"><f>IF(C{r}&lt;&gt;\"\", COUNTA($C$15:C{r}), \"\")</f><v/></c>\
                         <c r=\"B{r}\" s=\"{sb}\"/>\
                         <c r=\"C{r}\" s=\"{sc}\"/>\
                         <c r=\"D{r}\" s=\"{sd}\"/>\
                         {e_cell}</row>"
                    )
                }
            }
        };

        s1 = replace_row(&s1, r, &new_row)?;
    }

    // Totals E27, E28, E29
    let sub_s = sen_to_excel_num(input.subtotal_sen);
    let disc_s = sen_to_excel_num(input.discount_sen);
    let tot_s = sen_to_excel_num(input.total_sen);

    if input.doc_type == "SO_PACKAGE" {
        s1 = replace_cell(&s1, "E27", &format!("<c r=\"E27\" s=\"17\"><v>{sub_s}</v></c>"))?;
    } else {
        s1 = replace_cell(
            &s1,
            "E27",
            &format!("<c r=\"E27\" s=\"17\"><f>SUM(E15:E26)</f><v>{sub_s}</v></c>"),
        )?;
    }
    s1 = replace_cell(&s1, "E28", &format!("<c r=\"E28\" s=\"19\"><v>{disc_s}</v></c>"))?;
    s1 = replace_cell(
        &s1,
        "E29",
        &format!("<c r=\"E29\" s=\"21\"><f>E27-E28</f><v>{tot_s}</v></c>"),
    )?;

    Ok(s1)
}

fn update_sheet3(
    raw_s3: &str,
    input: &FilingExcelInput,
    sst: &mut SharedStringsTable,
) -> Result<String, String> {
    let mut s3 = raw_s3.to_string();
    let issue_serial = iso_to_excel_serial(&input.issue_date)?;
    let tot_s = sen_to_excel_num(input.total_sen);

    let (sh1_ref, c8_formula) = match input.doc_type.as_str() {
        "QT" => ("Quotation", "Quotation!E10"),
        "INV" => ("Invoice", "Invoice!E10"),
        "LO" => ("'Local Order'", "'Local Order'!E10"),
        _ => ("'Service Order'", "'Service Order'!E10"),
    };

    s3 = replace_cell(&s3, "D5", &format!("<c r=\"D5\" s=\"57\"><f>SUM(F8:F57)</f><v>{tot_s}</v></c>"))?;
    s3 = replace_cell(
        &s3,
        "B8",
        &format!(
            "<c r=\"B8\" s=\"8\" t=\"str\"><f>{sh1_ref}!E9</f><v>{}</v></c>",
            xml_escape(input.doc_no.trim())
        ),
    )?;
    s3 = replace_cell(
        &s3,
        "C8",
        &format!("<c r=\"C8\" s=\"28\"><f>{c8_formula}</f><v>{issue_serial}</v></c>"),
    )?;
    s3 = replace_cell(
        &s3,
        "D8",
        &format!(
            "<c r=\"D8\" s=\"29\" t=\"str\"><f>IF({sh1_ref}!A10&lt;&gt;\"\", {sh1_ref}!A10, \"\")</f><v>{}</v></c>",
            xml_escape(input.party_name.trim())
        ),
    )?;
    if !input.project_summary.trim().is_empty() {
        let sum_idx = sst.intern(input.project_summary.trim());
        s3 = replace_cell(&s3, "E8", &format!("<c r=\"E8\" s=\"29\" t=\"s\"><v>{sum_idx}</v></c>"))?;
    }
    s3 = replace_cell(
        &s3,
        "F8",
        &format!("<c r=\"F8\" s=\"30\"><f>{sh1_ref}!E29</f><v>{tot_s}</v></c>"),
    )?;
    let status_idx = sst.intern(input.status.trim());
    s3 = replace_cell(&s3, "G8", &format!("<c r=\"G8\" s=\"8\" t=\"s\"><v>{status_idx}</v></c>"))?;
    if !input.notes.trim().is_empty() {
        let notes_idx = sst.intern(input.notes.trim());
        s3 = replace_cell(&s3, "H8", &format!("<c r=\"H8\" s=\"29\" t=\"s\"><v>{notes_idx}</v></c>"))?;
    }

    Ok(s3)
}

/// Generates a populated `.xlsx` in the target folder (or `custom_output_dir` for tests).
/// Returns `(absolute_xlsx_path, relative_xlsx_path_from_ssm_root)`.
pub fn generate_filing_xlsx(
    ssm_root: &Path,
    input: &FilingExcelInput,
    custom_output_dir: Option<&Path>,
) -> Result<(PathBuf, String), String> {
    let (_, out_dir_name, suffix, placeholder_doc_no) = template_spec(&input.doc_type)?;
    let tpl_path = resolve_template_path(ssm_root, &input.doc_type)?;
    let safe_doc_no = sanitize_filename(input.doc_no.trim());
    let out_filename = format!("{safe_doc_no}_{suffix}.xlsx");

    let out_dir = match custom_output_dir {
        Some(dir) => dir.to_path_buf(),
        None => ssm_root.join(out_dir_name),
    };
    fs::create_dir_all(&out_dir)
        .map_err(|e| format!("Failed to create output directory {}: {e}", out_dir.display()))?;
    let out_path = out_dir.join(&out_filename);
    let rel_path = format!("{out_dir_name}/{out_filename}");

    let src_file = File::open(&tpl_path)
        .map_err(|e| format!("Failed to open template {}: {e}", tpl_path.display()))?;
    let mut zin = ZipArchive::new(src_file)
        .map_err(|e| format!("Failed to read template ZIP {}: {e}", tpl_path.display()))?;

    // Read XML parts we need to update
    let read_entry = |zip: &mut ZipArchive<File>, name: &str| -> Result<String, String> {
        let mut entry = zip
            .by_name(name)
            .map_err(|e| format!("Missing {name} in template: {e}"))?;
        let mut buf = String::new();
        entry
            .read_to_string(&mut buf)
            .map_err(|e| format!("Failed to read {name}: {e}"))?;
        Ok(buf)
    };

    let raw_sst = read_entry(&mut zin, "xl/sharedStrings.xml")?;
    let raw_s1 = read_entry(&mut zin, "xl/worksheets/sheet1.xml")?;
    let raw_s2 = read_entry(&mut zin, "xl/worksheets/sheet2.xml")?;
    let raw_s3 = read_entry(&mut zin, "xl/worksheets/sheet3.xml")?;

    let mut sst = SharedStringsTable::parse(&raw_sst)?;
    sst.replace_doc_no_placeholders(&input.doc_type, placeholder_doc_no, input.doc_no.trim());

    let new_s1 = update_sheet1(&raw_s1, input, &mut sst)?;
    let new_s3 = update_sheet3(&raw_s3, input, &mut sst)?;
    let total_refs = count_shared_string_refs(&[&new_s1, &raw_s2, &new_s3]);
    let new_sst = sst.to_xml(total_refs);
    let new_cc = build_calc_chain(&new_s1, &new_s3);

    let dst_file = File::create(&out_path)
        .map_err(|e| format!("Failed to create output file {}: {e}", out_path.display()))?;
    let mut zout = ZipWriter::new(dst_file);

    for i in 0..zin.len() {
        let mut entry = zin
            .by_index(i)
            .map_err(|e| format!("Failed to iterate template ZIP: {e}"))?;
        let name = entry.name().to_string();
        let options = SimpleFileOptions::default().compression_method(entry.compression());

        zout.start_file(&name, options)
            .map_err(|e| format!("Failed to write {name}: {e}"))?;

        match name.as_str() {
            "xl/sharedStrings.xml" => {
                zout.write_all(new_sst.as_bytes())
                    .map_err(|e| format!("Write error on {name}: {e}"))?;
            }
            "xl/worksheets/sheet1.xml" => {
                zout.write_all(new_s1.as_bytes())
                    .map_err(|e| format!("Write error on {name}: {e}"))?;
            }
            "xl/worksheets/sheet3.xml" => {
                zout.write_all(new_s3.as_bytes())
                    .map_err(|e| format!("Write error on {name}: {e}"))?;
            }
            "xl/calcChain.xml" => {
                zout.write_all(new_cc.as_bytes())
                    .map_err(|e| format!("Write error on {name}: {e}"))?;
            }
            _ => {
                let mut bytes = Vec::new();
                entry
                    .read_to_end(&mut bytes)
                    .map_err(|e| format!("Failed to copy {name}: {e}"))?;
                zout.write_all(&bytes)
                    .map_err(|e| format!("Write error on {name}: {e}"))?;
            }
        }
    }

    zout.finish()
        .map_err(|e| format!("Failed to finalize {}: {e}", out_path.display()))?;

    Ok((out_path, rel_path))
}

/// Builds the PowerShell Excel COM script that exports an `.xlsx` workbook to A4 PDF.
///
/// For Expense Claim workbooks (matching `Claim_Form*` or containing a `Claim Summary` sheet):
/// - Any `Travel & Mileage (Cont*` worksheet whose data rows `10..34` have blank text in `B..F`
///   and zero numeric values in `G, K, L, M` is temporarily hidden (`xlSheetHidden = 0`) so
///   empty continuation sheets are never exported to PDF. Non-empty continuation sheets are
///   temporarily shown (`xlSheetVisible = -1`) so overflow pages are always exported.
/// - `Company Setup` is temporarily hidden during claim PDF export.
/// - Enforces A4 (`PaperSize = 9`) and `FitToPagesWide = 1` / `FitToPagesTall = 1` while
///   respecting Portrait on `Claim Summary` and Landscape on detail tabs.
/// - Restores original worksheet visibility in `finally` and closes without saving.
pub(crate) fn build_excel_pdf_export_script(xlsx_path: &Path, pdf_path: &Path) -> String {
    let xlsx_arg = xlsx_path.to_string_lossy().replace('\'', "''");
    let pdf_arg = pdf_path.to_string_lossy().replace('\'', "''");

    format!(
        "$ErrorActionPreference='Stop'; \
         $excel=$null; $wb=$null; $origVis=@{{}}; \
         try {{ \
           $excel=New-Object -ComObject Excel.Application; \
           $excel.Visible=$false; $excel.DisplayAlerts=$false; \
           $wb=$excel.Workbooks.Open('{xlsx_arg}', $null, $true); \
           try {{ $excel.CalculateFullRebuild() }} catch {{}}; \
           $isClaim = ($wb.Name -like 'Claim_Form*'); \
           if (-not $isClaim) {{ \
             foreach ($w in $wb.Worksheets) {{ if ($w.Name -eq 'Claim Summary') {{ $isClaim = $true; break }} }} \
           }}; \
           if ($isClaim) {{ \
             try {{ $wb.Worksheets.Item('Claim Summary').Visible = -1 }} catch {{}} \
           }}; \
           foreach ($ws in $wb.Worksheets) {{ \
             if ($ws.Name -like 'Travel & Mileage (Cont*') {{ \
               $hasData = $false; \
               $vals = $ws.Range('B10:M34').Value2; \
               if ($null -ne $vals) {{ \
                 for ($r = 1; $r -le 25 -and -not $hasData; $r++) {{ \
                   for ($c = 1; $c -le 5; $c++) {{ \
                     $t = $vals[$r, $c]; \
                     if ($null -ne $t -and -not [string]::IsNullOrWhiteSpace([string]$t)) {{ $hasData = $true; break }} \
                   }}; \
                   if (-not $hasData) {{ \
                     foreach ($nc in @(6, 10, 11, 12)) {{ \
                       $v = $vals[$r, $nc]; \
                       if ($null -ne $v -and $v -ne '') {{ \
                         $d = 0.0; \
                         if ([double]::TryParse([string]$v, [ref]$d) -and [Math]::Abs($d) -gt 0.00001) {{ $hasData = $true; break }} \
                       }} \
                     }} \
                   }} \
                 }} \
               }}; \
               if (-not $hasData) {{ \
                 $origVis[$ws.Name] = $ws.Visible; \
                 $ws.Visible = 0; \
               }} elseif ($ws.Visible -ne -1) {{ \
                 $origVis[$ws.Name] = $ws.Visible; \
                 $ws.Visible = -1; \
               }} \
             }} elseif ($isClaim -and $ws.Name -eq 'Company Setup') {{ \
               $origVis[$ws.Name] = $ws.Visible; \
               $ws.Visible = 0; \
             }}; \
             if ($ws.Visible -eq -1) {{ \
               try {{ \
                 $ws.PageSetup.PaperSize = 9; \
                 if ($isClaim) {{ \
                   $ws.PageSetup.Zoom = $false; \
                   $ws.PageSetup.FitToPagesWide = 1; \
                   $ws.PageSetup.FitToPagesTall = 1; \
                   if ($ws.Name -eq 'Claim Summary') {{ $ws.PageSetup.Orientation = 1 }} \
                   elseif ($ws.Name -like 'Travel & Mileage*' -or $ws.Name -eq 'Allowances & Lodging' -or $ws.Name -eq 'Misc & Purchases') {{ $ws.PageSetup.Orientation = 2 }} \
                 }} \
               }} catch {{}} \
             }} \
           }}; \
           $wb.ExportAsFixedFormat(0, '{pdf_arg}'); \
         }} finally {{ \
           if($wb){{ \
             foreach ($k in $origVis.Keys) {{ try {{ $wb.Worksheets.Item($k).Visible = $origVis[$k] }} catch {{}} }}; \
             $wb.Close($false); [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($wb); \
           }}; \
           if($excel){{$excel.Quit(); [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($excel)}}; \
           [GC]::Collect(); [GC]::WaitForPendingFinalizers(); \
         }}"
    )
}

/// Exports an `.xlsx` file to `.pdf` using Microsoft Excel COM automation on Windows.
pub fn export_xlsx_to_pdf(xlsx_path: &Path) -> Result<PathBuf, String> {
    if !xlsx_path.is_file() {
        return Err(format!("XLSX file not found: {}", xlsx_path.display()));
    }
    let pdf_path = xlsx_path.with_extension("pdf");
    let script = build_excel_pdf_export_script(xlsx_path, &pdf_path);

    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .map_err(|e| format!("Failed to invoke PowerShell Excel COM exporter: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Excel PDF export failed: {}", stderr.trim()));
    }

    if !pdf_path.is_file() {
        return Err("PDF file was not created by Excel COM.".to_string());
    }

    Ok(pdf_path)
}

/// Valid 67-byte 1x1 transparent RGBA PNG placeholder used when no company logo is uploaded.
pub const TRANSPARENT_1X1_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, // PNG signature
    0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, // IHDR length + type
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, // 1x1
    0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, // 8-bit RGBA + CRC
    0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, // IDAT length + type
    0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, // zlib deflate (1 transparent px)
    0x0D, 0x0A, 0x2D, 0xB4, // IDAT CRC
    0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82, // IEND + CRC
];

/// Company fields synced into the `'Company Setup'` sheet of `.xlsx` templates.
#[derive(Clone, Debug, Default)]
pub struct CompanySetupFields {
    pub company_name: String,
    pub doc_prefix: Option<String>,
    pub ssm_reg_no: String,
    pub address_line1: String,
    pub address_line2: String,
    pub address_line3: String,
    pub correspondence_address: Option<String>,
    pub phone: String,
    pub email: String,
    pub signatory_name: String,
    pub signatory_title: String,
    pub signatory_contact: Option<String>,
    pub bank_name: String,
    pub bank_account_no: String,
    pub bank_account_name: String,
    pub default_qt_days: Option<i64>,
    pub default_inv_days: Option<i64>,
    pub default_lo_days: Option<i64>,
    pub default_so_days: Option<i64>,
}

/// Threshold above which an image is auto-classified as `"landscape"` (`width / height > 1.15`).
/// Images at or below `1.15` (including 1:1 squares and vertical portraits) classify as `"portrait"`.
pub const LOGO_LANDSCAPE_RATIO_THRESHOLD: f64 = 1.15;

#[derive(Clone, Debug)]
pub struct LogoAsset<'a> {
    pub variant: &'static str, // "landscape" | "portrait"
    pub bytes: &'a [u8],
    #[allow(dead_code)]
    pub width: u32,
    #[allow(dead_code)]
    pub height: u32,
    pub aspect_ratio: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SheetLogoSyncEntry {
    pub sheet_name: String,
    pub logo_box_ref: String,
    pub box_width_pt: f64,
    pub box_height_pt: f64,
    pub box_ratio: f64,
    pub chosen_variant: String, // "landscape" | "portrait" | "none"
    pub logo_ratio: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TemplateLogoSyncEntry {
    pub filename: String,
    pub box_ratio: f64,
    pub chosen_variant: String, // "landscape" | "portrait" | "mixed" | "none"
    pub logo_ratio: Option<f64>,
    pub sheets: Vec<SheetLogoSyncEntry>,
}

/// Parses `(width, height)` pixel dimensions from PNG (IHDR), JPEG (SOF), or WebP (VP8X/VP8L/VP8).
pub fn parse_image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    // PNG: 8-byte signature + length(4) + "IHDR"(4) + width(4 BE) + height(4 BE)
    if bytes.len() >= 24 && &bytes[..8] == b"\x89PNG\r\n\x1A\n" && &bytes[12..16] == b"IHDR" {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        if w > 0 && h > 0 {
            return Some((w, h));
        }
    }

    // JPEG: SOI (FF D8), walk markers to SOF0..SOF15 (excluding DHT C4, JPG C8, DAC CC)
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        let mut i = 2usize;
        while i + 1 < bytes.len() {
            while i < bytes.len() && bytes[i] != 0xFF {
                i += 1;
            }
            while i < bytes.len() && bytes[i] == 0xFF {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            let marker = bytes[i];
            i += 1;
            if marker == 0xD9 || marker == 0xDA {
                break;
            }
            if marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
                continue;
            }
            if i + 2 > bytes.len() {
                break;
            }
            let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
            if seg_len < 2 || i + seg_len > bytes.len() {
                break;
            }
            let is_sof = matches!(
                marker,
                0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
            );
            if is_sof && seg_len >= 7 {
                let h = u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]) as u32;
                let w = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
                if w > 0 && h > 0 {
                    return Some((w, h));
                }
            }
            i += seg_len;
        }
    }

    // WebP: RIFF....WEBP
    if bytes.len() >= 26 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        let chunk = &bytes[12..16];
        if chunk == b"VP8X" && bytes.len() >= 30 {
            let w = 1 + (bytes[24] as u32 | ((bytes[25] as u32) << 8) | ((bytes[26] as u32) << 16));
            let h = 1 + (bytes[27] as u32 | ((bytes[28] as u32) << 8) | ((bytes[29] as u32) << 16));
            if w > 0 && h > 0 {
                return Some((w, h));
            }
        } else if chunk == b"VP8L" && bytes.len() >= 25 && bytes[20] == 0x2F {
            let bits = u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]);
            let w = (bits & 0x3FFF) + 1;
            let h = ((bits >> 14) & 0x3FFF) + 1;
            if w > 0 && h > 0 {
                return Some((w, h));
            }
        } else if chunk == b"VP8 " && bytes.len() >= 30 && bytes[23..26] == [0x9D, 0x01, 0x2A] {
            let w = (u16::from_le_bytes([bytes[26], bytes[27]]) & 0x3FFF) as u32;
            let h = (u16::from_le_bytes([bytes[28], bytes[29]]) & 0x3FFF) as u32;
            if w > 0 && h > 0 {
                return Some((w, h));
            }
        }
    }

    None
}

/// Classifies an image by pixel dimensions (`width/height > 1.15` => `"landscape"`, else `"portrait"`).
pub fn detect_logo_orientation(width: u32, height: u32) -> &'static str {
    let ratio = if height == 0 {
        1.0
    } else {
        (width as f64) / (height as f64)
    };
    if ratio > LOGO_LANDSCAPE_RATIO_THRESHOLD {
        "landscape"
    } else {
        "portrait"
    }
}

/// Smart logo variant selection using log-ratio closeness:
/// - Both uploaded: picks whichever has smaller `|ln(logo_ratio / box_ratio)|`.
/// - Only one uploaded: ALWAYS uses that uploaded logo.
/// - Neither uploaded: returns `None`.
pub fn choose_logo_for_box<'a>(
    box_ratio: f64,
    landscape: Option<&'a LogoAsset<'a>>,
    portrait: Option<&'a LogoAsset<'a>>,
) -> Option<&'a LogoAsset<'a>> {
    match (landscape, portrait) {
        (Some(l), Some(p)) => {
            let safe_box = box_ratio.max(0.05);
            let d_l = (l.aspect_ratio.max(0.05) / safe_box).ln().abs();
            let d_p = (p.aspect_ratio.max(0.05) / safe_box).ln().abs();
            if d_l <= d_p {
                Some(l)
            } else {
                Some(p)
            }
        }
        (Some(l), None) => Some(l),
        (None, Some(p)) => Some(p),
        (None, None) => None,
    }
}

fn unique_atomic_temp_path(target: &Path) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let stem = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("workbook.xlsx");
    target.with_file_name(format!(".{stem}.tmp.{pid}.{nanos}"))
}

fn atomic_replace_file(temp_path: &Path, target_path: &Path) -> Result<(), String> {
    if let Err(rename_err) = fs::rename(temp_path, target_path) {
        // Fallback for Windows cross-volume or transient lock cases
        fs::copy(temp_path, target_path).map_err(|copy_err| {
            let _ = fs::remove_file(temp_path);
            format!(
                "Failed to atomically replace {} (rename: {rename_err}; copy: {copy_err})",
                target_path.display()
            )
        })?;
        let _ = fs::remove_file(temp_path);
    }
    Ok(())
}

const LOGO_DRAWING_REL_ID: &str = "rIdLogoDrawing";
const LOGO_BOX_DESCR_PREFIX: &str = "FerroDeskLogoBox:";
const EMU_PER_PX: f64 = 9525.0;
const EMU_PER_PT: f64 = 12700.0;

fn detect_logo_ext_and_mime(bytes: &[u8]) -> (&'static str, &'static str) {
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        ("jpg", "image/jpeg")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        ("webp", "image/webp")
    } else {
        ("png", "image/png")
    }
}

fn col_num_to_letters(mut col: u32) -> String {
    let mut out = String::new();
    while col > 0 {
        let rem = ((col - 1) % 26) as u8;
        out.insert(0, (b'A' + rem) as char);
        col = (col - 1) / 26;
    }
    out
}

fn parse_a1_cell(raw: &str) -> Option<(u32, u32)> {
    let s = raw.trim().trim_matches('$');
    let mut col = 0u32;
    let mut row_start = None;
    for (idx, ch) in s.char_indices() {
        if ch.is_ascii_alphabetic() {
            col = col * 26 + (ch.to_ascii_uppercase() as u32 - b'A' as u32 + 1);
        } else if ch.is_ascii_digit() {
            row_start = Some(idx);
            break;
        } else if ch != '$' {
            return None;
        }
    }
    let rs = row_start?;
    let row = s[rs..].parse::<u32>().ok()?;
    if col == 0 || row == 0 {
        None
    } else {
        Some((col, row))
    }
}

fn parse_a1_range(raw: &str) -> Option<(u32, u32, u32, u32)> {
    let trimmed = raw.trim();
    if let Some((a, b)) = trimmed.split_once(':') {
        let (c1, r1) = parse_a1_cell(a)?;
        let (c2, r2) = parse_a1_cell(b)?;
        Some((c1.min(c2), r1.min(r2), c1.max(c2), r1.max(r2)))
    } else {
        let (c, r) = parse_a1_cell(trimmed)?;
        Some((c, r, c, r))
    }
}

fn format_a1_range(c1: u32, r1: u32, c2: u32, r2: u32) -> String {
    if c1 == c2 && r1 == r2 {
        format!("{}{}", col_num_to_letters(c1), r1)
    } else {
        format!("{}{}:{}{}", col_num_to_letters(c1), r1, col_num_to_letters(c2), r2)
    }
}

fn parse_sheet_col_widths(sheet_xml: &str) -> HashMap<u32, f64> {
    let mut widths = HashMap::new();
    let mut cursor = 0usize;
    while let Some(pos) = sheet_xml[cursor..].find("<col ") {
        let start = cursor + pos;
        let Some(end_rel) = sheet_xml[start..].find('>') else {
            break;
        };
        let tag = &sheet_xml[start..start + end_rel + 1];
        if let (Some(min_s), Some(max_s), Some(w_s)) = (
            extract_xml_attr(tag, "min"),
            extract_xml_attr(tag, "max"),
            extract_xml_attr(tag, "width"),
        ) {
            if let (Ok(cmin), Ok(cmax), Ok(w)) = (
                min_s.parse::<u32>(),
                max_s.parse::<u32>(),
                w_s.parse::<f64>(),
            ) {
                for c in cmin..=cmax.min(cmin.saturating_add(64)) {
                    widths.insert(c, w);
                }
            }
        }
        cursor = start + end_rel + 1;
    }
    widths
}

fn parse_sheet_row_heights(sheet_xml: &str) -> HashMap<u32, f64> {
    let mut heights = HashMap::new();
    let mut cursor = 0usize;
    while let Some(pos) = sheet_xml[cursor..].find("<row ") {
        let start = cursor + pos;
        let Some(end_rel) = sheet_xml[start..].find('>') else {
            break;
        };
        let tag = &sheet_xml[start..start + end_rel + 1];
        if let (Some(r_s), Some(ht_s)) = (
            extract_xml_attr(tag, "r"),
            extract_xml_attr(tag, "ht"),
        ) {
            if let (Ok(r), Ok(ht)) = (r_s.parse::<u32>(), ht_s.parse::<f64>()) {
                heights.insert(r, ht);
            }
        }
        cursor = start + end_rel + 1;
    }
    heights
}

fn parse_sheet_merges(sheet_xml: &str) -> Vec<(u32, u32, u32, u32)> {
    let mut merges = Vec::new();
    let mut cursor = 0usize;
    while let Some(pos) = sheet_xml[cursor..].find("<mergeCell ") {
        let start = cursor + pos;
        let Some(end_rel) = sheet_xml[start..].find('>') else {
            break;
        };
        let tag = &sheet_xml[start..start + end_rel + 1];
        if let Some(ref_str) = extract_xml_attr(tag, "ref") {
            if let Some(rng) = parse_a1_range(&ref_str) {
                merges.push(rng);
            }
        }
        cursor = start + end_rel + 1;
    }
    merges
}

fn is_sheet_cell_empty(sheet_xml: &str, target_ref: &str) -> bool {
    let needle = format!("r=\"{target_ref}\"");
    let mut cursor = 0usize;
    while let Some(pos) = sheet_xml[cursor..].find("<c ") {
        let start = cursor + pos;
        let Some(gt_rel) = sheet_xml[start..].find('>') else {
            break;
        };
        let open_tag = &sheet_xml[start..start + gt_rel + 1];
        if open_tag.contains(&needle) {
            if open_tag.ends_with("/>") {
                return true;
            }
            let body_start = start + gt_rel + 1;
            let Some(close_rel) = sheet_xml[body_start..].find("</c>") else {
                return true;
            };
            let body = &sheet_xml[body_start..body_start + close_rel];
            return !body.contains("<v>") && !body.contains("<f") && !body.contains("<is>");
        }
        cursor = start + gt_rel + 1;
    }
    true
}

/// Finds a cell whose normalized text is strictly a company logo placeholder
/// (avoiding guide paragraphs like Misc & Purchases `C3` that mention "logo" in prose),
/// with structural fallbacks for empty merged `D3:E6`, `A1:B4`, or `A1:B3` logo boxes.
fn find_company_logo_cell_in_sheet(
    sheet_xml: &str,
    sst: Option<&SharedStringsTable>,
) -> Option<(u32, u32)> {
    let mut cursor = 0usize;
    while let Some(pos) = sheet_xml[cursor..].find("<c ") {
        let start = cursor + pos;
        let Some(gt_rel) = sheet_xml[start..].find('>') else {
            break;
        };
        let open_tag = &sheet_xml[start..start + gt_rel + 1];
        if open_tag.ends_with("/>") {
            cursor = start + gt_rel + 1;
            continue;
        }
        let body_start = start + gt_rel + 1;
        let Some(close_rel) = sheet_xml[body_start..].find("</c>") else {
            break;
        };
        let body = &sheet_xml[body_start..body_start + close_rel];
        cursor = body_start + close_rel + 4;

        let t_attr = extract_xml_attr(open_tag, "t");
        let text_opt = if t_attr.as_deref() == Some("inlineStr") {
            let mut out = String::new();
            let mut tc = 0usize;
            while let Some(tr) = body[tc..].find("<t") {
                let to = tc + tr;
                let Some(tg) = body[to..].find('>') else {
                    break;
                };
                let cs = to + tg + 1;
                if body[to..cs].ends_with("/>") {
                    tc = cs;
                    continue;
                }
                let Some(te) = body[cs..].find("</t>") else {
                    break;
                };
                out.push_str(&xml_unescape(&body[cs..cs + te]));
                tc = cs + te + 4;
            }
            Some(out)
        } else if t_attr.as_deref() == Some("s") {
            if let (Some(sst_ref), Some(vs)) = (sst, body.find("<v>")) {
                if let Some(ve) = body[vs + 3..].find("</v>") {
                    body[vs + 3..vs + 3 + ve]
                        .trim()
                        .parse::<usize>()
                        .ok()
                        .and_then(|idx| sst_ref.strings.get(idx).cloned())
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        if let Some(txt) = text_opt {
            let normalized: String = txt.split_whitespace().collect::<Vec<_>>().join(" ");
            if matches!(
                normalized.to_ascii_uppercase().as_str(),
                "COMPANY LOGO" | "LOGO PASTED HERE" | "LOGO HERE" | "INSERT LOGO" | "YOUR LOGO"
            ) {
                if let Some(cell_ref) = extract_xml_attr(open_tag, "r") {
                    if let Some(coords) = parse_a1_cell(&cell_ref) {
                        return Some(coords);
                    }
                }
            }
        }
    }

    // Structural fallback: recognize empty merged logo boxes so existing templates without
    // placeholder text (e.g., Invoice_Template.xlsx / Local_Order_Template.xlsx D3:E6) still
    // receive automatic logo placement cleanly.
    let merges = parse_sheet_merges(sheet_xml);
    if merges.contains(&(4, 3, 5, 6)) && is_sheet_cell_empty(sheet_xml, "D3") {
        return Some((4, 3));
    }
    if (merges.contains(&(1, 1, 2, 4)) || merges.contains(&(1, 1, 2, 3)))
        && is_sheet_cell_empty(sheet_xml, "A1")
        && !is_sheet_cell_empty(sheet_xml, "C1")
    {
        return Some((1, 1));
    }

    None
}

fn extract_logo_box_from_drawing_xml(drawing_xml: &str) -> Option<(u32, u32, u32, u32)> {
    if let Some(pos) = drawing_xml.find(LOGO_BOX_DESCR_PREFIX) {
        let rest = &drawing_xml[pos + LOGO_BOX_DESCR_PREFIX.len()..];
        if let Some(end) = rest.find('"') {
            if let Some(rng) = parse_a1_range(&rest[..end]) {
                return Some(rng);
            }
        }
    }
    // Fallback: read 0-based <xdr:from>/<xdr:to> columns & rows (exclusive upper bound when offset == 0)
    let extract_tag_u32 = |frag: &str, tag: &str| -> Option<u32> {
        let open = format!("<{tag}>");
        let close = format!("</{tag}>");
        let s = frag.find(&open)? + open.len();
        let e = s + frag[s..].find(&close)?;
        frag[s..e].trim().parse::<u32>().ok()
    };
    let f_s = drawing_xml.find("<xdr:from>")?;
    let f_e = drawing_xml[f_s..].find("</xdr:from>")? + f_s;
    let t_s = drawing_xml.find("<xdr:to>")?;
    let t_e = drawing_xml[t_s..].find("</xdr:to>")? + t_s;
    let f_frag = &drawing_xml[f_s..f_e];
    let t_frag = &drawing_xml[t_s..t_e];
    let fc = extract_tag_u32(f_frag, "xdr:col")? + 1;
    let fr = extract_tag_u32(f_frag, "xdr:row")? + 1;
    let tc = extract_tag_u32(t_frag, "xdr:col")?.max(fc);
    let tr = extract_tag_u32(t_frag, "xdr:row")?.max(fr);
    Some((fc, fr, tc, tr))
}

fn col_width_to_emu(w_chars: f64) -> i64 {
    let px = (7.0 * w_chars + 5.0).max(12.0);
    (px * EMU_PER_PX).round() as i64
}

fn row_height_to_emu(h_pt: f64) -> i64 {
    (h_pt.max(6.0) * EMU_PER_PT).round() as i64
}

/// Walks a list of `(1based_index, size_emu)` segments to convert an offset in EMUs from the box
/// origin into `(0based_index, remainder_emu)` with guaranteed non-negative offsets.
fn emu_offset_to_anchor_pos(segments: &[(u32, i64)], target_emu: i64) -> (u32, i64) {
    let mut rem = target_emu.max(0);
    for (i, &(idx_1based, seg_emu)) in segments.iter().enumerate() {
        let is_last = i + 1 == segments.len();
        if rem < seg_emu || is_last {
            return (idx_1based.saturating_sub(1), rem.min(seg_emu));
        }
        rem -= seg_emu;
    }
    (0, 0)
}

/// Builds an ECMA-376 valid `drawingN.xml` with proportional, centered, zero-stretch contain-fit
/// inside the target logo box `(c1, r1, c2, r2)` (1-based inclusive).
#[allow(dead_code)]
fn build_proportional_logo_drawing_xml(
    box_range: (u32, u32, u32, u32),
    col_widths: &HashMap<u32, f64>,
    row_heights: &HashMap<u32, f64>,
    logo_ratio: f64,
) -> (String, f64, f64, f64) {
    let (c1, r1, c2, r2) = box_range;
    let col_segs: Vec<(u32, i64)> = (c1..=c2)
        .map(|c| {
            let w = col_widths.get(&c).copied().unwrap_or(8.43);
            (c, col_width_to_emu(w))
        })
        .collect();
    let row_segs: Vec<(u32, i64)> = (r1..=r2)
        .map(|r| {
            let h = row_heights.get(&r).copied().unwrap_or(15.0);
            (r, row_height_to_emu(h))
        })
        .collect();

    let box_w_emu: i64 = col_segs.iter().map(|&(_, e)| e).sum::<i64>().max(12700);
    let box_h_emu: i64 = row_segs.iter().map(|&(_, e)| e).sum::<i64>().max(12700);
    let box_w_pt = box_w_emu as f64 / EMU_PER_PT;
    let box_h_pt = box_h_emu as f64 / EMU_PER_PT;
    let box_ratio = box_w_pt / box_h_pt;

    let pad_x = (box_w_emu as f64 * 0.05).clamp(25400.0, 95250.0) as i64;
    let pad_y = (box_h_emu as f64 * 0.05).clamp(25400.0, 63500.0) as i64;
    let avail_w = (box_w_emu - 2 * pad_x).max(12700);
    let avail_h = (box_h_emu - 2 * pad_y).max(12700);

    let safe_logo_ratio = if logo_ratio.is_finite() && logo_ratio > 0.05 {
        logo_ratio
    } else {
        box_ratio
    };

    let (fit_w, fit_h) = if (avail_w as f64 / avail_h as f64) > safe_logo_ratio {
        let fh = avail_h;
        let fw = ((fh as f64) * safe_logo_ratio).round() as i64;
        (fw.min(avail_w).max(12700), fh)
    } else {
        let fw = avail_w;
        let fh = ((fw as f64) / safe_logo_ratio).round() as i64;
        (fw, fh.min(avail_h).max(12700))
    };

    let off_x = ((box_w_emu - fit_w) / 2).max(0);
    let off_y = ((box_h_emu - fit_h) / 2).max(0);

    let (from_col, from_col_off) = emu_offset_to_anchor_pos(&col_segs, off_x);
    let (from_row, from_row_off) = emu_offset_to_anchor_pos(&row_segs, off_y);
    let (to_col, to_col_off) = emu_offset_to_anchor_pos(&col_segs, off_x + fit_w);
    let (to_row, to_row_off) = emu_offset_to_anchor_pos(&row_segs, off_y + fit_h);

    let ref_str = format_a1_range(c1, r1, c2, r2);
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
         <xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" \
         xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
         <xdr:twoCellAnchor editAs=\"oneCell\">\
         <xdr:from><xdr:col>{from_col}</xdr:col><xdr:colOff>{from_col_off}</xdr:colOff><xdr:row>{from_row}</xdr:row><xdr:rowOff>{from_row_off}</xdr:rowOff></xdr:from>\
         <xdr:to><xdr:col>{to_col}</xdr:col><xdr:colOff>{to_col_off}</xdr:colOff><xdr:row>{to_row}</xdr:row><xdr:rowOff>{to_row_off}</xdr:rowOff></xdr:to>\
         <xdr:pic>\
         <xdr:nvPicPr><xdr:cNvPr id=\"2\" name=\"Company Logo\" descr=\"{LOGO_BOX_DESCR_PREFIX}{ref_str}\"/><xdr:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></xdr:cNvPicPr></xdr:nvPicPr>\
         <xdr:blipFill><a:blip r:embed=\"rId1\"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill>\
         <xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{fit_w}\" cy=\"{fit_h}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr>\
         </xdr:pic><xdr:clientData/></xdr:twoCellAnchor></xdr:wsDr>"
    );
    (xml, box_w_pt, box_h_pt, box_ratio)
}

#[allow(dead_code)]
fn build_logo_drawing_rels_xml_for_target(media_filename: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/{media_filename}\"/>\
         </Relationships>"
    )
}

fn ensure_worksheet_xmlns_r(sheet_xml: &str) -> String {
    if let Some(ws_pos) = sheet_xml.find("<worksheet ") {
        if let Some(gt_rel) = sheet_xml[ws_pos..].find('>') {
            let open_tag = &sheet_xml[ws_pos..ws_pos + gt_rel + 1];
            if !open_tag.contains("xmlns:r=") {
                let insert_at = ws_pos + gt_rel;
                return format!(
                    "{} xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"{}",
                    &sheet_xml[..insert_at],
                    &sheet_xml[insert_at..]
                );
            }
        }
    }
    sheet_xml.to_string()
}

fn ensure_sheet_drawing_tag(sheet_xml: &str) -> String {
    let with_ns = ensure_worksheet_xmlns_r(sheet_xml);
    if with_ns.contains(LOGO_DRAWING_REL_ID) {
        return with_ns;
    }
    let drawing_tag = format!("<drawing r:id=\"{LOGO_DRAWING_REL_ID}\"/>");
    for anchor in ["<legacyDrawing", "<tableParts", "<extLst", "</worksheet>"] {
        if let Some(pos) = with_ns.rfind(anchor) {
            return format!("{}{drawing_tag}{}", &with_ns[..pos], &with_ns[pos..]);
        }
    }
    with_ns
}

fn sheet_rels_zip_path(sheet_zip_path: &str) -> String {
    if let Some((dir, file)) = sheet_zip_path.rsplit_once('/') {
        format!("{dir}/_rels/{file}.rels")
    } else {
        format!("_rels/{sheet_zip_path}.rels")
    }
}

fn list_sheet_drawing_rels(rels_xml: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while let Some(pos) = rels_xml[cursor..].find("<Relationship ") {
        let start = cursor + pos;
        let Some(end_rel) = rels_xml[start..].find('>') else {
            break;
        };
        let tag = &rels_xml[start..start + end_rel + 1];
        let rtype = extract_xml_attr(tag, "Type").unwrap_or_default();
        if rtype.ends_with("/drawing") {
            if let (Some(id), Some(target)) = (
                extract_xml_attr(tag, "Id"),
                extract_xml_attr(tag, "Target"),
            ) {
                let norm = if let Some(s) = target.strip_prefix('/') {
                    s.to_string()
                } else if let Some(s) = target.strip_prefix("../") {
                    format!("xl/{s}")
                } else if target.starts_with("xl/") {
                    target
                } else {
                    format!("xl/worksheets/{target}")
                };
                out.push((id, norm));
            }
        }
        cursor = start + end_rel + 1;
    }
    out
}

fn list_drawing_media_targets(drawing_rels_xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while let Some(pos) = drawing_rels_xml[cursor..].find("<Relationship ") {
        let start = cursor + pos;
        let Some(end_rel) = drawing_rels_xml[start..].find('>') else {
            break;
        };
        let tag = &drawing_rels_xml[start..start + end_rel + 1];
        let rtype = extract_xml_attr(tag, "Type").unwrap_or_default();
        if rtype.ends_with("/image") {
            if let Some(target) = extract_xml_attr(tag, "Target") {
                let norm = if let Some(s) = target.strip_prefix('/') {
                    s.to_string()
                } else if let Some(s) = target.strip_prefix("../") {
                    format!("xl/{s}")
                } else if target.starts_with("xl/") {
                    target
                } else {
                    format!("xl/drawings/{target}")
                };
                out.push(norm);
            }
        }
        cursor = start + end_rel + 1;
    }
    out
}

#[allow(dead_code)]
fn resolve_sheet_drawing_target(rels_xml: &str, rel_id: &str) -> Option<String> {
    let mut cursor = 0usize;
    while let Some(pos) = rels_xml[cursor..].find("<Relationship ") {
        let start = cursor + pos;
        let Some(end_rel) = rels_xml[start..].find('>') else {
            break;
        };
        let tag = &rels_xml[start..start + end_rel + 1];
        if extract_xml_attr(tag, "Id").as_deref() == Some(rel_id) {
            if let Some(target) = extract_xml_attr(tag, "Target") {
                let norm = if let Some(s) = target.strip_prefix('/') {
                    s.to_string()
                } else if let Some(s) = target.strip_prefix("../") {
                    format!("xl/{s}")
                } else if target.starts_with("xl/") {
                    target
                } else {
                    format!("xl/worksheets/{target}")
                };
                return Some(norm);
            }
        }
        cursor = start + end_rel + 1;
    }
    None
}

fn set_cell_inline_text_preserving_style(xml: &str, cell_ref: &str, value: &str) -> String {
    let Some((start, end, open_tag, _)) = find_cell_span(xml, cell_ref) else {
        return xml.to_string();
    };
    let s_attr = extract_xml_attr(&open_tag, "s")
        .map(|s| format!(" s=\"{s}\""))
        .unwrap_or_default();
    let trimmed = value.trim();
    let replacement = if trimmed.is_empty() {
        format!("<c r=\"{cell_ref}\"{s_attr}/>")
    } else {
        format!(
            "<c r=\"{cell_ref}\"{s_attr} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
            xml_escape(trimmed)
        )
    };
    let mut out = String::with_capacity(xml.len() + replacement.len());
    out.push_str(&xml[..start]);
    out.push_str(&replacement);
    out.push_str(&xml[end..]);
    out
}

fn ensure_content_type_default(ct_xml: &str, ext: &str, mime: &str) -> String {
    let needle = format!("Extension=\"{ext}\"");
    if ct_xml.contains(&needle) {
        return ct_xml.to_string();
    }
    let tag = format!("<Default Extension=\"{ext}\" ContentType=\"{mime}\"/>");
    if let Some(pos) = ct_xml.find("<Override ") {
        format!("{}{tag}{}", &ct_xml[..pos], &ct_xml[pos..])
    } else if let Some(pos) = ct_xml.rfind("</Types>") {
        format!("{}{tag}{}", &ct_xml[..pos], &ct_xml[pos..])
    } else {
        ct_xml.to_string()
    }
}

fn ensure_content_type_override(ct_xml: &str, part_name: &str, content_type: &str) -> String {
    let needle = format!("PartName=\"{part_name}\"");
    if ct_xml.contains(&needle) {
        return ct_xml.to_string();
    }
    let tag = format!("<Override PartName=\"{part_name}\" ContentType=\"{content_type}\"/>");
    if let Some(pos) = ct_xml.rfind("</Types>") {
        format!("{}{tag}{}", &ct_xml[..pos], &ct_xml[pos..])
    } else {
        ct_xml.to_string()
    }
}

fn remove_xml_element_with(xml: &str, tag_start: &str, needle: &str) -> String {
    let mut out = xml.to_string();
    loop {
        let Some(pos) = out.find(needle) else {
            break;
        };
        let Some(start) = out[..pos].rfind(tag_start) else {
            break;
        };
        let Some(end_rel) = out[pos..].find('>') else {
            break;
        };
        out.replace_range(start..pos + end_rel + 1, "");
    }
    out
}

/* ============================================================================
   Excel 365 Native "Place in Cell" RichData OOXML Builders & Workbook Image Saver
   ============================================================================ */

const RICH_META_REL_ID: &str = "rIdFdRichMeta";
const RICH_REL_REL_ID: &str = "rIdFdRichRel";
const RICH_VAL_REL_ID: &str = "rIdFdRichVal";
const RICH_STRUCT_REL_ID: &str = "rIdFdRichStruct";
const RICH_TYPES_REL_ID: &str = "rIdFdRichTypes";

struct RichImageEntrySpec {
    media_rel_index: usize, // 0-based index into richValueRels
    alt_text: String,
}

fn build_richdata_metadata_xml(rv_count: usize) -> String {
    let mut future_bks = String::new();
    let mut value_bks = String::new();
    for i in 0..rv_count {
        future_bks.push_str(&format!(
            "<bk><extLst><ext uri=\"{{3e2802c4-a4d2-4d8b-9148-e3be6c30e623}}\"><xlrd:rvb i=\"{i}\"/></ext></extLst></bk>"
        ));
        value_bks.push_str(&format!("<bk><rc t=\"1\" v=\"{i}\"/></bk>"));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
         <metadata xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
         xmlns:xlrd=\"http://schemas.microsoft.com/office/spreadsheetml/2017/richdata\">\
         <metadataTypes count=\"1\">\
         <metadataType name=\"XLRICHVALUE\" minSupportedVersion=\"120000\" copy=\"1\" pasteAll=\"1\" pasteValues=\"1\" merge=\"1\" splitFirst=\"1\" rowColShift=\"1\" clearFormats=\"1\" clearComments=\"1\" assign=\"1\" coerce=\"1\"/>\
         </metadataTypes>\
         <futureMetadata name=\"XLRICHVALUE\" count=\"{rv_count}\">{future_bks}</futureMetadata>\
         <valueMetadata count=\"{rv_count}\">{value_bks}</valueMetadata>\
         </metadata>"
    )
}

fn build_richdata_rels_xml(media_count: usize) -> String {
    let mut rels = String::new();
    for idx in 1..=media_count {
        rels.push_str(&format!("<rel r:id=\"rId{idx}\"/>"));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
         <richValueRels xmlns=\"http://schemas.microsoft.com/office/spreadsheetml/2022/richvaluerel\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">{rels}</richValueRels>"
    )
}

fn build_richdata_rels_rels_xml(media_filenames: &[String]) -> String {
    let mut rels = String::new();
    for (i, fname) in media_filenames.iter().enumerate() {
        let rid = i + 1;
        rels.push_str(&format!(
            "<Relationship Id=\"rId{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/{fname}\"/>"
        ));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rels}</Relationships>"
    )
}

fn build_richdata_structure_xml() -> String {
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
     <rvStructures xmlns=\"http://schemas.microsoft.com/office/spreadsheetml/2017/richdata\" count=\"1\">\
     <s t=\"_localImage\">\
     <k n=\"_rvRel:LocalImageIdentifier\" t=\"i\"/>\
     <k n=\"CalcOrigin\" t=\"i\"/>\
     <k n=\"Text\" t=\"s\"/>\
     </s>\
     </rvStructures>"
        .to_string()
}

fn build_richdata_values_xml(entries: &[RichImageEntrySpec]) -> String {
    let mut rvs = String::new();
    for e in entries {
        let txt = if e.alt_text.trim().is_empty() {
            "Picture"
        } else {
            e.alt_text.trim()
        };
        rvs.push_str(&format!(
            "<rv s=\"0\"><v>{}</v><v>5</v><v>{}</v></rv>",
            e.media_rel_index,
            xml_escape(txt)
        ));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
         <rvData xmlns=\"http://schemas.microsoft.com/office/spreadsheetml/2017/richdata\" count=\"{}\">{rvs}</rvData>",
        entries.len()
    )
}

fn build_richdata_types_xml() -> String {
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
     <rvTypesInfo xmlns=\"http://schemas.microsoft.com/office/spreadsheetml/2017/richdata2\" \
     xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" mc:Ignorable=\"x\" \
     xmlns:x=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
     <global><keyFlags>\
     <key name=\"_Self\"><flag name=\"ExcludeFromFile\" value=\"1\"/><flag name=\"ExcludeFromCalcComparison\" value=\"1\"/></key>\
     <key name=\"_DisplayString\"><flag name=\"ExcludeFromCalcComparison\" value=\"1\"/></key>\
     <key name=\"_Flags\"><flag name=\"ExcludeFromCalcComparison\" value=\"1\"/></key>\
     <key name=\"_Format\"><flag name=\"ExcludeFromCalcComparison\" value=\"1\"/></key>\
     <key name=\"_SubLabel\"><flag name=\"ExcludeFromCalcComparison\" value=\"1\"/></key>\
     <key name=\"_Attribution\"><flag name=\"ExcludeFromCalcComparison\" value=\"1\"/></key>\
     <key name=\"_ProviderLogo\"><flag name=\"ExcludeFromCalcComparison\" value=\"1\"/></key>\
     <key name=\"_Icon\"><flag name=\"ExcludeFromCalcComparison\" value=\"1\"/></key>\
     <key name=\"_Display\"><flag name=\"ExcludeFromCalcComparison\" value=\"1\"/></key>\
     <key name=\"_CanonicalPropertyNames\"><flag name=\"ExcludeFromCalcComparison\" value=\"1\"/></key>\
     <key name=\"_ClassificationId\"><flag name=\"ExcludeFromCalcComparison\" value=\"1\"/></key>\
     </keyFlags></global></rvTypesInfo>"
        .to_string()
}

fn strip_richdata_content_types(ct_xml: &str) -> String {
    let mut out = ct_xml.to_string();
    for part in [
        "/xl/metadata.xml",
        "/xl/richData/richValueRel.xml",
        "/xl/richData/rdrichvalue.xml",
        "/xl/richData/rdrichvaluestructure.xml",
        "/xl/richData/rdRichValueTypes.xml",
    ] {
        out = remove_xml_element_with(&out, "<Override ", part);
    }
    out
}

fn ensure_richdata_content_types(ct_xml: &str) -> String {
    let mut out = strip_richdata_content_types(ct_xml);
    out = ensure_content_type_default(
        &out,
        "rels",
        "application/vnd.openxmlformats-package.relationships+xml",
    );
    out = ensure_content_type_override(
        &out,
        "/xl/metadata.xml",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheetMetadata+xml",
    );
    out = ensure_content_type_override(
        &out,
        "/xl/richData/richValueRel.xml",
        "application/vnd.ms-excel.richvaluerel+xml",
    );
    out = ensure_content_type_override(
        &out,
        "/xl/richData/rdrichvalue.xml",
        "application/vnd.ms-excel.rdrichvalue+xml",
    );
    out = ensure_content_type_override(
        &out,
        "/xl/richData/rdrichvaluestructure.xml",
        "application/vnd.ms-excel.rdrichvaluestructure+xml",
    );
    out = ensure_content_type_override(
        &out,
        "/xl/richData/rdRichValueTypes.xml",
        "application/vnd.ms-excel.rdrichvaluetypes+xml",
    );
    out
}

fn strip_workbook_richdata_rels(wb_rels_xml: &str) -> String {
    let mut out = wb_rels_xml.to_string();
    for needle in [
        RICH_META_REL_ID,
        RICH_REL_REL_ID,
        RICH_VAL_REL_ID,
        RICH_STRUCT_REL_ID,
        RICH_TYPES_REL_ID,
        "relationships/sheetMetadata",
        "relationships/richValueRel",
        "relationships/rdRichValue\"",
        "relationships/rdRichValueStructure",
        "relationships/rdRichValueTypes",
    ] {
        out = remove_xml_element_with(&out, "<Relationship ", needle);
    }
    out
}

fn ensure_workbook_richdata_rels(wb_rels_xml: &str) -> String {
    let cleaned = strip_workbook_richdata_rels(wb_rels_xml);
    let tags = format!(
        "<Relationship Id=\"{RICH_META_REL_ID}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/sheetMetadata\" Target=\"metadata.xml\"/>\
         <Relationship Id=\"{RICH_REL_REL_ID}\" Type=\"http://schemas.microsoft.com/office/2022/10/relationships/richValueRel\" Target=\"richData/richValueRel.xml\"/>\
         <Relationship Id=\"{RICH_VAL_REL_ID}\" Type=\"http://schemas.microsoft.com/office/2017/06/relationships/rdRichValue\" Target=\"richData/rdrichvalue.xml\"/>\
         <Relationship Id=\"{RICH_STRUCT_REL_ID}\" Type=\"http://schemas.microsoft.com/office/2017/06/relationships/rdRichValueStructure\" Target=\"richData/rdrichvaluestructure.xml\"/>\
         <Relationship Id=\"{RICH_TYPES_REL_ID}\" Type=\"http://schemas.microsoft.com/office/2017/06/relationships/rdRichValueTypes\" Target=\"richData/rdRichValueTypes.xml\"/>"
    );
    if let Some(pos) = cleaned.rfind("</Relationships>") {
        format!("{}{tags}{}", &cleaned[..pos], &cleaned[pos..])
    } else {
        cleaned
    }
}

/// Inserts or replaces a worksheet cell with an Excel 365 RichData "Place in Cell" image cell:
/// `<c r="A1" s="..." t="e" vm="1"><v>#VALUE!</v></c>` while preserving any existing style `s="..."`.
fn set_cell_rich_image_preserving_style(xml: &str, cell_ref: &str, vm_1based: usize) -> String {
    if let Some((start, end, open_tag, _)) = find_cell_span(xml, cell_ref) {
        let s_attr = extract_xml_attr(&open_tag, "s")
            .map(|s| format!(" s=\"{s}\""))
            .unwrap_or_default();
        let replacement =
            format!("<c r=\"{cell_ref}\"{s_attr} t=\"e\" vm=\"{vm_1based}\"><v>#VALUE!</v></c>");
        let mut out = String::with_capacity(xml.len() + replacement.len());
        out.push_str(&xml[..start]);
        out.push_str(&replacement);
        out.push_str(&xml[end..]);
        return out;
    }

    // Cell doesn't exist yet in <sheetData>: insert into matching <row r="..."> or append a new row
    let Some((_, row_num)) = parse_a1_cell(cell_ref) else {
        return xml.to_string();
    };
    let new_cell = format!("<c r=\"{cell_ref}\" t=\"e\" vm=\"{vm_1based}\"><v>#VALUE!</v></c>");
    let row_needle = format!(" r=\"{row_num}\"");
    let mut search = 0usize;
    while let Some(pos) = xml[search..].find("<row ") {
        let rstart = search + pos;
        let Some(gt) = xml[rstart..].find('>') else {
            break;
        };
        let open_row = &xml[rstart..rstart + gt + 1];
        if open_row.contains(&row_needle) {
            if open_row.ends_with("/>") {
                let open_fixed = format!("{}>", &open_row[..open_row.len() - 2]);
                let mut out = String::with_capacity(xml.len() + new_cell.len() + 16);
                out.push_str(&xml[..rstart]);
                out.push_str(&open_fixed);
                out.push_str(&new_cell);
                out.push_str("</row>");
                out.push_str(&xml[rstart + gt + 1..]);
                return out;
            } else if let Some(close_rel) = xml[rstart + gt + 1..].find("</row>") {
                let insert_at = rstart + gt + 1 + close_rel;
                let mut out = String::with_capacity(xml.len() + new_cell.len());
                out.push_str(&xml[..insert_at]);
                out.push_str(&new_cell);
                out.push_str(&xml[insert_at..]);
                return out;
            }
        }
        search = rstart + gt + 1;
    }

    if let Some(sd_end) = xml.rfind("</sheetData>") {
        let new_row = format!("<row r=\"{row_num}\">{new_cell}</row>");
        format!("{}{new_row}{}", &xml[..sd_end], &xml[sd_end..])
    } else if let Some(empty_sd) = xml.find("<sheetData/>") {
        let new_sd = format!("<sheetData><row r=\"{row_num}\">{new_cell}</row></sheetData>");
        format!("{}{new_sd}{}", &xml[..empty_sd], &xml[empty_sd + 12..])
    } else {
        xml.to_string()
    }
}

/// Finds all cells in a worksheet that currently hold an Excel 365 RichData image (`vm="..."` + `t="e"`).
fn find_rich_image_cells_in_sheet(sheet_xml: &str) -> Vec<(u32, u32, String)> {
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while let Some(pos) = sheet_xml[cursor..].find("<c ") {
        let start = cursor + pos;
        let Some(gt_rel) = sheet_xml[start..].find('>') else {
            break;
        };
        let open_tag = &sheet_xml[start..start + gt_rel + 1];
        if extract_xml_attr(open_tag, "vm").is_some()
            && extract_xml_attr(open_tag, "t").as_deref() == Some("e")
        {
            if let Some(cref) = extract_xml_attr(open_tag, "r") {
                if let Some((col, row)) = parse_a1_cell(&cref) {
                    out.push((col, row, cref));
                }
            }
        }
        cursor = start + gt_rel + 1;
    }
    out
}

/// Clears all RichData `vm="..."` image cells in a worksheet back to styled empty cells `<c r="..." s="..."/>`.
fn clear_all_rich_image_cells_in_sheet(sheet_xml: &str) -> String {
    let rich_cells = find_rich_image_cells_in_sheet(sheet_xml);
    let mut out = sheet_xml.to_string();
    for (_, _, cref) in rich_cells {
        out = set_cell_inline_text_preserving_style(&out, &cref, "");
    }
    out
}

/// Specification for persisting an image (either Excel 365 `"in_cell"` RichData or `"over_cells"` floating drawing)
/// into an `.xlsx` workbook via `save_workbook_images_ooxml`.
#[derive(Clone, Debug)]
pub struct WorkbookImageSpec {
    pub sheet_index: usize,
    pub placement: String, // "in_cell" | "over_cells"
    pub cell_ref: String,
    pub from_row: u32, // 1-based
    pub from_col: u32, // 1-based
    pub to_row: u32,   // 1-based
    pub to_col: u32,   // 1-based
    pub alt_text: String,
    pub bytes: Vec<u8>,
}

fn build_multi_pic_drawing_xml(
    pics: &[(usize, (u32, u32, u32, u32), f64, String)], // (rel_id_1based, (c1,r1,c2,r2), aspect_ratio, alt_text)
    col_widths: &HashMap<u32, f64>,
    row_heights: &HashMap<u32, f64>,
) -> String {
    let mut anchors = String::new();
    for (idx, (rel_id, (c1, r1, c2, r2), logo_ratio, alt_text)) in pics.iter().enumerate() {
        let mut col_segs: Vec<(u32, i64)> = Vec::new();
        let mut box_w_emu: i64 = 0;
        for c in *c1..=*c2 {
            let w = col_width_to_emu(col_widths.get(&c).copied().unwrap_or(8.43));
            col_segs.push((c, w));
            box_w_emu += w;
        }
        let mut row_segs: Vec<(u32, i64)> = Vec::new();
        let mut box_h_emu: i64 = 0;
        for r in *r1..=*r2 {
            let h = row_height_to_emu(row_heights.get(&r).copied().unwrap_or(15.0));
            row_segs.push((r, h));
            box_h_emu += h;
        }
        let pad_x = ((box_w_emu as f64) * 0.02).round() as i64;
        let pad_y = ((box_h_emu as f64) * 0.02).round() as i64;
        let avail_w = (box_w_emu - 2 * pad_x).max(12700);
        let avail_h = (box_h_emu - 2 * pad_y).max(12700);
        let safe_ratio = if logo_ratio.is_finite() && *logo_ratio > 0.05 {
            *logo_ratio
        } else {
            1.0
        };
        let avail_ratio = (avail_w as f64) / (avail_h as f64);
        let (fit_w, fit_h) = if avail_ratio > safe_ratio {
            let fh = avail_h;
            let fw = ((fh as f64) * safe_ratio).round() as i64;
            (fw.min(avail_w).max(12700), fh)
        } else {
            let fw = avail_w;
            let fh = ((fw as f64) / safe_ratio).round() as i64;
            (fw, fh.min(avail_h).max(12700))
        };
        let off_x = ((box_w_emu - fit_w) / 2).max(0);
        let off_y = ((box_h_emu - fit_h) / 2).max(0);

        let (from_col, from_col_off) = emu_offset_to_anchor_pos(&col_segs, off_x);
        let (from_row, from_row_off) = emu_offset_to_anchor_pos(&row_segs, off_y);
        let (to_col, to_col_off) = emu_offset_to_anchor_pos(&col_segs, off_x + fit_w);
        let (to_row, to_row_off) = emu_offset_to_anchor_pos(&row_segs, off_y + fit_h);

        let pic_id = idx + 2;
        let name = if alt_text.trim().is_empty() {
            format!("Picture {}", idx + 1)
        } else {
            alt_text.trim().to_string()
        };
        anchors.push_str(&format!(
            "<xdr:twoCellAnchor editAs=\"oneCell\">\
             <xdr:from><xdr:col>{from_col}</xdr:col><xdr:colOff>{from_col_off}</xdr:colOff><xdr:row>{from_row}</xdr:row><xdr:rowOff>{from_row_off}</xdr:rowOff></xdr:from>\
             <xdr:to><xdr:col>{to_col}</xdr:col><xdr:colOff>{to_col_off}</xdr:colOff><xdr:row>{to_row}</xdr:row><xdr:rowOff>{to_row_off}</xdr:rowOff></xdr:to>\
             <xdr:pic>\
             <xdr:nvPicPr><xdr:cNvPr id=\"{pic_id}\" name=\"{}\" descr=\"{}\"/><xdr:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></xdr:cNvPicPr></xdr:nvPicPr>\
             <xdr:blipFill><a:blip r:embed=\"rId{rel_id}\"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill>\
             <xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{fit_w}\" cy=\"{fit_h}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr>\
             </xdr:pic><xdr:clientData/></xdr:twoCellAnchor>",
            xml_escape(&name),
            xml_escape(&name)
        ));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
         <xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" \
         xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">{anchors}</xdr:wsDr>"
    )
}

fn build_multi_pic_drawing_rels_xml(media_targets: &[(usize, String)]) -> String {
    let mut rels = String::new();
    for (rid, fname) in media_targets {
        rels.push_str(&format!(
            "<Relationship Id=\"rId{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/{fname}\"/>"
        ));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rels}</Relationships>"
    )
}

/// Persists the complete set of workbook images (`"in_cell"` via Excel 365 RichData AND `"over_cells"`
/// via DrawingML `twoCellAnchor`) atomically into `xlsx_path`.
pub fn save_workbook_images_ooxml(
    xlsx_path: &Path,
    images: &[WorkbookImageSpec],
) -> Result<usize, String> {
    if !xlsx_path.is_file() {
        return Err(format!("XLSX file not found: {}", xlsx_path.display()));
    }
    let tmp_path = unique_atomic_temp_path(xlsx_path);

    {
        let src_file = File::open(xlsx_path)
            .map_err(|e| format!("Failed to open {}: {e}", xlsx_path.display()))?;
        let mut zin = ZipArchive::new(src_file)
            .map_err(|e| format!("Failed to read ZIP {}: {e}", xlsx_path.display()))?;

        let read_opt = |zip: &mut ZipArchive<File>, name: &str| -> Option<String> {
            let mut entry = zip.by_name(name).ok()?;
            let mut s = String::new();
            entry.read_to_string(&mut s).ok()?;
            Some(s)
        };

        let wb_xml = read_opt(&mut zin, "xl/workbook.xml")
            .ok_or_else(|| "Malformed XLSX: missing xl/workbook.xml".to_string())?;
        let wb_rels_orig = read_opt(&mut zin, "xl/_rels/workbook.xml.rels")
            .ok_or_else(|| "Malformed XLSX: missing xl/_rels/workbook.xml.rels".to_string())?;
        let mut ct_xml = read_opt(&mut zin, "[Content_Types].xml")
            .ok_or_else(|| "Malformed XLSX: missing [Content_Types].xml".to_string())?;

        let sheets = resolve_workbook_sheet_paths(&wb_xml, &wb_rels_orig);
        let mut sheet_xmls: HashMap<String, String> = HashMap::new();
        let mut sheet_rels_map: HashMap<String, String> = HashMap::new();

        // Remove all previous media, drawings, richData, and metadata entries so we rebuild cleanly
        let mut remove_entries: std::collections::HashSet<String> = std::collections::HashSet::new();
        for i in 0..zin.len() {
            if let Ok(entry) = zin.by_index(i) {
                let n = entry.name();
                if n.starts_with("xl/media/")
                    || n.starts_with("xl/drawings/")
                    || n.starts_with("xl/richData/")
                    || n == "xl/metadata.xml"
                {
                    remove_entries.insert(n.to_string());
                    if n.starts_with("xl/drawings/") && !n.contains("/_rels/") {
                        ct_xml = remove_xml_element_with(&ct_xml, "<Override ", &format!("/{n}"));
                    }
                }
            }
        }
        ct_xml = strip_richdata_content_types(&ct_xml);
        let mut wb_rels_xml = strip_workbook_richdata_rels(&wb_rels_orig);

        for (_, _, spath) in &sheets {
            if let Some(sxml) = read_opt(&mut zin, spath) {
                // Strip any prior <drawing .../> tags and clear prior rich image vm cells
                let mut cleaned = remove_xml_element_with(&sxml, "<drawing ", "r:id=");
                cleaned = clear_all_rich_image_cells_in_sheet(&cleaned);
                sheet_xmls.insert(spath.clone(), cleaned);
            }
            let rpath = sheet_rels_zip_path(spath);
            if let Some(rxml) = read_opt(&mut zin, &rpath) {
                let cleaned_r = remove_xml_element_with(
                    &rxml,
                    "<Relationship ",
                    "relationships/drawing",
                );
                sheet_rels_map.insert(rpath, cleaned_r);
            }
        }

        // Deduplicate media payloads
        let mut new_zip_bytes: HashMap<String, Vec<u8>> = HashMap::new();
        let mut new_zip_text: HashMap<String, String> = HashMap::new();
        let mut media_dedup: Vec<(Vec<u8>, String)> = Vec::new();
        let mut alloc_media = |bytes: &[u8], ct: &mut String| -> String {
            if let Some((_, existing)) = media_dedup.iter().find(|(b, _)| b.as_slice() == bytes) {
                return existing.clone();
            }
            let (ext, mime) = detect_logo_ext_and_mime(bytes);
            let idx = media_dedup.len() + 1;
            let fname = format!("image{idx}.{ext}");
            *ct = ensure_content_type_default(ct, ext, mime);
            media_dedup.push((bytes.to_vec(), fname.clone()));
            fname
        };

        // Separate in_cell vs over_cells
        let mut rich_media_files: Vec<String> = Vec::new();
        let mut rich_entries: Vec<RichImageEntrySpec> = Vec::new();
        let mut over_by_sheet: HashMap<usize, Vec<(String, (u32, u32, u32, u32), f64, String)>> =
            HashMap::new();

        for img in images {
            if img.bytes.is_empty() || img.sheet_index >= sheets.len() {
                continue;
            }
            let fname = alloc_media(&img.bytes, &mut ct_xml);
            let spath = &sheets[img.sheet_index].2;

            if img.placement.eq_ignore_ascii_case("over_cells") {
                let (w, h) = parse_image_dimensions(&img.bytes).unwrap_or((300, 150));
                let ratio = (w as f64) / (h.max(1) as f64);
                let c1 = img.from_col.max(1);
                let r1 = img.from_row.max(1);
                let c2 = img.to_col.max(c1);
                let r2 = img.to_row.max(r1);
                over_by_sheet
                    .entry(img.sheet_index)
                    .or_default()
                    .push((fname, (c1, r1, c2, r2), ratio, img.alt_text.clone()));
            } else {
                // "in_cell" -> Excel 365 RichData
                let media_rel_idx = if let Some(pos) =
                    rich_media_files.iter().position(|f| f == &fname)
                {
                    pos
                } else {
                    rich_media_files.push(fname);
                    rich_media_files.len() - 1
                };
                let vm_1based = rich_entries.len() + 1;
                rich_entries.push(RichImageEntrySpec {
                    media_rel_index: media_rel_idx,
                    alt_text: img.alt_text.clone(),
                });
                let origin_ref = if !img.cell_ref.trim().is_empty() {
                    img.cell_ref.trim().to_ascii_uppercase()
                } else {
                    format!("{}{}", col_num_to_letters(img.from_col.max(1)), img.from_row.max(1))
                };
                if let Some(sxml) = sheet_xmls.get(spath).cloned() {
                    let updated = set_cell_rich_image_preserving_style(&sxml, &origin_ref, vm_1based);
                    sheet_xmls.insert(spath.clone(), updated);
                }
            }
        }

        // Emit media files
        for (bytes, fname) in &media_dedup {
            new_zip_bytes.insert(format!("xl/media/{fname}"), bytes.clone());
        }

        // Emit RichData parts if any in_cell images exist
        if !rich_entries.is_empty() {
            new_zip_text.insert(
                "xl/metadata.xml".to_string(),
                build_richdata_metadata_xml(rich_entries.len()),
            );
            new_zip_text.insert(
                "xl/richData/richValueRel.xml".to_string(),
                build_richdata_rels_xml(rich_media_files.len()),
            );
            new_zip_text.insert(
                "xl/richData/_rels/richValueRel.xml.rels".to_string(),
                build_richdata_rels_rels_xml(&rich_media_files),
            );
            new_zip_text.insert(
                "xl/richData/rdrichvaluestructure.xml".to_string(),
                build_richdata_structure_xml(),
            );
            new_zip_text.insert(
                "xl/richData/rdrichvalue.xml".to_string(),
                build_richdata_values_xml(&rich_entries),
            );
            new_zip_text.insert(
                "xl/richData/rdRichValueTypes.xml".to_string(),
                build_richdata_types_xml(),
            );
            ct_xml = ensure_richdata_content_types(&ct_xml);
            wb_rels_xml = ensure_workbook_richdata_rels(&wb_rels_xml);
        }

        // Emit DrawingML parts for any over_cells images
        for (sheet_idx, pic_list) in &over_by_sheet {
            let spath = &sheets[*sheet_idx].2;
            let rpath = sheet_rels_zip_path(spath);
            let Some(sxml) = sheet_xmls.get(spath).cloned() else {
                continue;
            };
            let col_widths = parse_sheet_col_widths(&sxml);
            let row_heights = parse_sheet_row_heights(&sxml);

            let mut drawing_media: Vec<(usize, String)> = Vec::new();
            let mut pic_specs: Vec<(usize, (u32, u32, u32, u32), f64, String)> = Vec::new();
            for (fname, bounds, ratio, alt) in pic_list {
                let rid = if let Some((existing_rid, _)) =
                    drawing_media.iter().find(|(_, f)| f == fname)
                {
                    *existing_rid
                } else {
                    let next = drawing_media.len() + 1;
                    drawing_media.push((next, fname.clone()));
                    next
                };
                pic_specs.push((rid, *bounds, *ratio, alt.clone()));
            }

            let drawing_file = format!("drawing{}.xml", sheet_idx + 1);
            let drawing_zip_path = format!("xl/drawings/{drawing_file}");
            let drawing_rels_zip_path = format!("xl/drawings/_rels/{drawing_file}.rels");

            new_zip_text.insert(
                drawing_zip_path.clone(),
                build_multi_pic_drawing_xml(&pic_specs, &col_widths, &row_heights),
            );
            new_zip_text.insert(
                drawing_rels_zip_path,
                build_multi_pic_drawing_rels_xml(&drawing_media),
            );
            ct_xml = ensure_content_type_default(
                &ct_xml,
                "rels",
                "application/vnd.openxmlformats-package.relationships+xml",
            );
            ct_xml = ensure_content_type_override(
                &ct_xml,
                &format!("/{drawing_zip_path}"),
                "application/vnd.openxmlformats-officedocument.drawing+xml",
            );

            let existing_rels = sheet_rels_map
                .get(&rpath)
                .cloned()
                .unwrap_or_else(|| {
                    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"></Relationships>".to_string()
                });
            let rel_tag = format!(
                "<Relationship Id=\"{LOGO_DRAWING_REL_ID}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing\" Target=\"../drawings/{drawing_file}\"/>"
            );
            let updated_rels = if let Some(pos) = existing_rels.rfind("</Relationships>") {
                format!("{}{rel_tag}{}", &existing_rels[..pos], &existing_rels[pos..])
            } else {
                existing_rels
            };
            sheet_rels_map.insert(rpath, updated_rels);
            sheet_xmls.insert(spath.clone(), ensure_sheet_drawing_tag(&sxml));
        }

        // Write updated ZIP archive
        let dst_file = File::create(&tmp_path)
            .map_err(|e| format!("Failed to create temp XLSX {}: {e}", tmp_path.display()))?;
        let mut zout = ZipWriter::new(dst_file);
        let deflate = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut written: std::collections::HashSet<String> = std::collections::HashSet::new();

        for i in 0..zin.len() {
            let mut entry = zin
                .by_index(i)
                .map_err(|e| format!("Failed to read ZIP entry #{i}: {e}"))?;
            let name = entry.name().to_string();
            if remove_entries.contains(&name)
                || new_zip_text.contains_key(&name)
                || new_zip_bytes.contains_key(&name)
            {
                continue;
            }
            let options = SimpleFileOptions::default().compression_method(entry.compression());
            zout.start_file(&name, options)
                .map_err(|e| format!("Failed to start ZIP entry {name}: {e}"))?;
            written.insert(name.clone());

            if name == "[Content_Types].xml" {
                zout.write_all(ct_xml.as_bytes())
                    .map_err(|e| format!("Write error on {name}: {e}"))?;
            } else if name == "xl/_rels/workbook.xml.rels" {
                zout.write_all(wb_rels_xml.as_bytes())
                    .map_err(|e| format!("Write error on {name}: {e}"))?;
            } else if let Some(updated_sheet) = sheet_xmls.get(&name) {
                zout.write_all(updated_sheet.as_bytes())
                    .map_err(|e| format!("Write error on {name}: {e}"))?;
            } else if let Some(updated_rels) = sheet_rels_map.get(&name) {
                zout.write_all(updated_rels.as_bytes())
                    .map_err(|e| format!("Write error on {name}: {e}"))?;
            } else {
                let mut buf = Vec::new();
                entry
                    .read_to_end(&mut buf)
                    .map_err(|e| format!("Failed to copy ZIP entry {name}: {e}"))?;
                zout.write_all(&buf)
                    .map_err(|e| format!("Failed to write ZIP entry {name}: {e}"))?;
            }
        }

        for (rpath, rxml) in &sheet_rels_map {
            if !written.contains(rpath) && rxml.contains("<Relationship ") {
                zout.start_file(rpath, deflate)
                    .map_err(|e| format!("Failed to add {rpath}: {e}"))?;
                zout.write_all(rxml.as_bytes())
                    .map_err(|e| format!("Failed to write {rpath}: {e}"))?;
            }
        }
        for (path, content) in &new_zip_text {
            zout.start_file(path, deflate)
                .map_err(|e| format!("Failed to add {path}: {e}"))?;
            zout.write_all(content.as_bytes())
                .map_err(|e| format!("Failed to write {path}: {e}"))?;
        }
        for (path, bytes) in &new_zip_bytes {
            zout.start_file(path, deflate)
                .map_err(|e| format!("Failed to add {path}: {e}"))?;
            zout.write_all(bytes)
                .map_err(|e| format!("Failed to write {path}: {e}"))?;
        }

        zout.finish()
            .map_err(|e| format!("Failed to finalize temp XLSX {}: {e}", tmp_path.display()))?;
    }

    atomic_replace_file(&tmp_path, xlsx_path)?;
    Ok(images.len())
}

/// Analyzes every `"COMPANY LOGO"` zone across all worksheets in `xlsx_path`, selects the best
/// matching logo variant (`landscape` vs `portrait`) per sheet via log-ratio distance, and embeds
/// it using native Excel 365 **"Place in Cell"** RichData (`xl/metadata.xml` + `xl/richData/*` +
/// `<c r="..." s="..." t="e" vm="N"><v>#VALUE!</v></c>`) with clean `"Company Logo"` alt text
/// (zero floating drawings!), or restores `"COMPANY LOGO"` cleanly when cleared.
pub fn sync_template_logos_smart(
    xlsx_path: &Path,
    landscape: Option<&LogoAsset<'_>>,
    portrait: Option<&LogoAsset<'_>>,
) -> Result<Option<TemplateLogoSyncEntry>, String> {
    if !xlsx_path.is_file() {
        return Err(format!("XLSX file not found: {}", xlsx_path.display()));
    }

    let filename = xlsx_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("template.xlsx")
        .to_string();

    let tmp_path = unique_atomic_temp_path(xlsx_path);
    let result_summary: Option<TemplateLogoSyncEntry>;

    {
        let src_file = File::open(xlsx_path)
            .map_err(|e| format!("Failed to open {}: {e}", xlsx_path.display()))?;
        let mut zin = ZipArchive::new(src_file)
            .map_err(|e| format!("Failed to read ZIP {}: {e}", xlsx_path.display()))?;

        let read_opt = |zip: &mut ZipArchive<File>, name: &str| -> Option<String> {
            let mut entry = zip.by_name(name).ok()?;
            let mut s = String::new();
            entry.read_to_string(&mut s).ok()?;
            Some(s)
        };

        let Some(wb_xml) = read_opt(&mut zin, "xl/workbook.xml") else {
            return Ok(None);
        };
        let Some(wb_rels_orig) = read_opt(&mut zin, "xl/_rels/workbook.xml.rels") else {
            return Ok(None);
        };
        let Some(ct_xml_orig) = read_opt(&mut zin, "[Content_Types].xml") else {
            return Ok(None);
        };

        let sheets = resolve_workbook_sheet_paths(&wb_xml, &wb_rels_orig);
        if sheets.is_empty() {
            return Ok(None);
        }

        let has_sst = zin.by_name("xl/sharedStrings.xml").is_ok();
        let mut sst_opt = if has_sst {
            read_opt(&mut zin, "xl/sharedStrings.xml")
                .and_then(|raw| SharedStringsTable::parse(&raw).ok())
        } else {
            None
        };

        let mut has_rich_data = false;
        let mut legacy_image1_path: Option<String> = None;
        for i in 0..zin.len() {
            if let Ok(entry) = zin.by_index(i) {
                let n = entry.name();
                if n.starts_with("xl/richData/") || n == "xl/metadata.xml" {
                    has_rich_data = true;
                }
                if n.starts_with("xl/media/image1.") {
                    legacy_image1_path = Some(n.to_string());
                }
            }
        }

        // Load all worksheets and detect logo boxes per sheet
        let mut sheet_xmls: HashMap<String, String> = HashMap::new();
        let mut sheet_rels_map: HashMap<String, String> = HashMap::new();
        let mut old_injected_drawings: Vec<String> = Vec::new();
        let mut old_injected_media: Vec<String> = Vec::new();
        let mut any_prior_logo = false;

        struct SheetLogoPlan {
            sheet_name: String,
            sheet_path: String,
            rels_path: String,
            old_drawing_rel_ids: Vec<String>,
            box_range: (u32, u32, u32, u32),
            box_w_pt: f64,
            box_h_pt: f64,
            box_ratio: f64,
        }

        let mut plans: Vec<SheetLogoPlan> = Vec::new();

        for (sname, _, spath) in &sheets {
            let Some(sxml) = read_opt(&mut zin, spath) else {
                continue;
            };
            let rpath = sheet_rels_zip_path(spath);
            let srels = read_opt(&mut zin, &rpath);
            let mut injected_box: Option<(u32, u32, u32, u32)> = None;
            let mut old_drawing_rel_ids: Vec<String> = Vec::new();
            if let Some(ref rels_str) = srels {
                // Scan ALL drawing relationships (Excel 365 renumbers rIdLogoDrawing -> rId1 on save!)
                for (rel_id, dpath) in list_sheet_drawing_rels(rels_str) {
                    let dxml_opt = read_opt(&mut zin, &dpath);
                    let is_fd_logo_drawing = rel_id == LOGO_DRAWING_REL_ID
                        || dxml_opt
                            .as_deref()
                            .map(|d| d.contains(LOGO_BOX_DESCR_PREFIX))
                            .unwrap_or(false);
                    if is_fd_logo_drawing {
                        any_prior_logo = true;
                        old_drawing_rel_ids.push(rel_id);
                        old_injected_drawings.push(dpath.clone());
                        if let Some((dir, file)) = dpath.rsplit_once('/') {
                            let drels_path = format!("{dir}/_rels/{file}.rels");
                            if let Some(drels_xml) = read_opt(&mut zin, &drels_path) {
                                old_injected_media.extend(list_drawing_media_targets(&drels_xml));
                            }
                        }
                        if injected_box.is_none() {
                            if let Some(ref dxml) = dxml_opt {
                                injected_box = extract_logo_box_from_drawing_xml(dxml);
                            }
                        }
                    }
                }
                sheet_rels_map.insert(rpath.clone(), rels_str.clone());
            }

            let col_widths = parse_sheet_col_widths(&sxml);
            let row_heights = parse_sheet_row_heights(&sxml);
            let merges = parse_sheet_merges(&sxml);

            let rich_cells = find_rich_image_cells_in_sheet(&sxml);
            if !rich_cells.is_empty() {
                any_prior_logo = true;
            }

            let detected_box = if let Some((lc, lr)) =
                find_company_logo_cell_in_sheet(&sxml, sst_opt.as_ref())
            {
                let enclosing = merges
                    .iter()
                    .copied()
                    .find(|&(c1, r1, c2, r2)| lc >= c1 && lc <= c2 && lr >= r1 && lr <= r2)
                    .unwrap_or((lc, lr, lc, lr));
                Some(enclosing)
            } else if let Some((rc, rr, _)) = rich_cells.first() {
                let enclosing = merges
                    .iter()
                    .copied()
                    .find(|&(c1, r1, c2, r2)| *rc >= c1 && *rc <= c2 && *rr >= r1 && *rr <= r2)
                    .unwrap_or((*rc, *rr, *rc, *rr));
                Some(enclosing)
            } else {
                injected_box
            };

            if let Some(box_range) = detected_box {
                let (c1, r1, c2, r2) = box_range;
                let bw_emu: i64 = (c1..=c2)
                    .map(|c| col_width_to_emu(col_widths.get(&c).copied().unwrap_or(8.43)))
                    .sum::<i64>()
                    .max(12700);
                let bh_emu: i64 = (r1..=r2)
                    .map(|r| row_height_to_emu(row_heights.get(&r).copied().unwrap_or(15.0)))
                    .sum::<i64>()
                    .max(12700);
                let bw_pt = bw_emu as f64 / EMU_PER_PT;
                let bh_pt = bh_emu as f64 / EMU_PER_PT;
                plans.push(SheetLogoPlan {
                    sheet_name: sname.clone(),
                    sheet_path: spath.clone(),
                    rels_path: rpath,
                    old_drawing_rel_ids,
                    box_range,
                    box_w_pt: (bw_pt * 10.0).round() / 10.0,
                    box_h_pt: (bh_pt * 10.0).round() / 10.0,
                    box_ratio: (bw_pt / bh_pt * 100.0).round() / 100.0,
                });
            }

            sheet_xmls.insert(spath.clone(), sxml);
        }

        // Legacy template with pre-existing xl/media/image1.* and no detected logo zone
        if plans.is_empty() {
            if let Some(ref existing_img) = legacy_image1_path {
                if !any_prior_logo {
                    let chosen = choose_logo_for_box(3.0, landscape, portrait);
                    let write_bytes = chosen.map(|a| a.bytes).unwrap_or(TRANSPARENT_1X1_PNG);
                    let dst_file = File::create(&tmp_path).map_err(|e| {
                        format!("Failed to create temp XLSX {}: {e}", tmp_path.display())
                    })?;
                    let mut zout = ZipWriter::new(dst_file);
                    for i in 0..zin.len() {
                        let mut entry = zin
                            .by_index(i)
                            .map_err(|e| format!("Failed to read ZIP entry #{i}: {e}"))?;
                        let name = entry.name().to_string();
                        let options =
                            SimpleFileOptions::default().compression_method(entry.compression());
                        zout.start_file(&name, options)
                            .map_err(|e| format!("Failed to start ZIP entry {name}: {e}"))?;
                        if &name == existing_img {
                            zout.write_all(write_bytes)
                                .map_err(|e| format!("Failed to write logo into {name}: {e}"))?;
                        } else {
                            let mut buf = Vec::new();
                            entry
                                .read_to_end(&mut buf)
                                .map_err(|e| format!("Failed to copy ZIP entry {name}: {e}"))?;
                            zout.write_all(&buf)
                                .map_err(|e| format!("Failed to write ZIP entry {name}: {e}"))?;
                        }
                    }
                    zout.finish().map_err(|e| {
                        format!("Failed to finalize temp XLSX {}: {e}", tmp_path.display())
                    })?;
                    result_summary = Some(TemplateLogoSyncEntry {
                        filename,
                        box_ratio: 3.0,
                        chosen_variant: chosen
                            .map(|c| c.variant.to_string())
                            .unwrap_or_else(|| "none".to_string()),
                        logo_ratio: chosen.map(|c| (c.aspect_ratio * 100.0).round() / 100.0),
                        sheets: Vec::new(),
                    });
                } else {
                    return Ok(None);
                }
            } else {
                return Ok(None);
            }
        } else {
            let has_any_logo = landscape.is_some() || portrait.is_some();
            let mut ct_xml = strip_richdata_content_types(&ct_xml_orig);
            let mut wb_rels_xml = strip_workbook_richdata_rels(&wb_rels_orig);

            // Remove old drawings, richData, metadata, and previous injected media
            let mut remove_zip_entries: std::collections::HashSet<String> =
                std::collections::HashSet::new();
            for old_d in &old_injected_drawings {
                remove_zip_entries.insert(old_d.clone());
                if let Some((dir, file)) = old_d.rsplit_once('/') {
                    remove_zip_entries.insert(format!("{dir}/_rels/{file}.rels"));
                }
                ct_xml = remove_xml_element_with(&ct_xml, "<Override ", &format!("/{old_d}"));
            }
            for old_m in &old_injected_media {
                remove_zip_entries.insert(old_m.clone());
            }
            for i in 0..zin.len() {
                if let Ok(entry) = zin.by_index(i) {
                    let n = entry.name();
                    if n == "xl/metadata.xml"
                        || n.starts_with("xl/richData/")
                        || ((any_prior_logo || !has_rich_data)
                            && (n.starts_with("xl/media/image1.")
                                || n.starts_with("xl/media/image2.")))
                    {
                        remove_zip_entries.insert(n.to_string());
                    }
                }
            }

            let mut new_zip_text: HashMap<String, String> = HashMap::new();
            let mut new_zip_bytes: HashMap<String, Vec<u8>> = HashMap::new();
            let mut sheet_entries: Vec<SheetLogoSyncEntry> = Vec::new();
            // Map variant -> (0-based media_rel_idx, filename)
            let mut variant_media_idx: HashMap<&'static str, usize> = HashMap::new();
            let mut rich_media_files: Vec<String> = Vec::new();
            let mut rich_entries: Vec<RichImageEntrySpec> = Vec::new();

            for plan in &plans {
                let (c1, r1, c2, r2) = plan.box_range;
                let origin_ref = format!("{}{}", col_num_to_letters(c1), r1);
                let box_ref_str = format_a1_range(c1, r1, c2, r2);

                // Always clean up any legacy/renumbered injected drawing rel on this sheet
                if let Some(rels_str) = sheet_rels_map.get(&plan.rels_path).cloned() {
                    let mut cleaned = remove_xml_element_with(
                        &rels_str,
                        "<Relationship ",
                        &format!("Id=\"{LOGO_DRAWING_REL_ID}\""),
                    );
                    for rid in &plan.old_drawing_rel_ids {
                        cleaned = remove_xml_element_with(
                            &cleaned,
                            "<Relationship ",
                            &format!("Id=\"{rid}\""),
                        );
                    }
                    sheet_rels_map.insert(plan.rels_path.clone(), cleaned);
                }

                if has_any_logo {
                    if let Some(chosen) = choose_logo_for_box(plan.box_ratio, landscape, portrait) {
                        let (ext, mime) = detect_logo_ext_and_mime(chosen.bytes);
                        let media_rel_idx =
                            if let Some(&existing_idx) = variant_media_idx.get(chosen.variant) {
                                existing_idx
                            } else {
                                let idx0 = rich_media_files.len();
                                let fname = format!("image{}.{ext}", idx0 + 1);
                                new_zip_bytes
                                    .insert(format!("xl/media/{fname}"), chosen.bytes.to_vec());
                                ct_xml = ensure_content_type_default(&ct_xml, ext, mime);
                                rich_media_files.push(fname);
                                variant_media_idx.insert(chosen.variant, idx0);
                                idx0
                            };

                        // Deduplicate RichValue entry per media_rel_idx (same clean alt text "Company Logo")
                        let vm_1based = if let Some(pos) = rich_entries
                            .iter()
                            .position(|e| e.media_rel_index == media_rel_idx)
                        {
                            pos + 1
                        } else {
                            rich_entries.push(RichImageEntrySpec {
                                media_rel_index: media_rel_idx,
                                alt_text: "Company Logo".to_string(),
                            });
                            rich_entries.len()
                        };

                        // Update worksheet XML: remove legacy/renumbered drawing tags + set native Excel 365 RichData cell
                        if let Some(sxml) = sheet_xmls.get(&plan.sheet_path).cloned() {
                            let mut no_draw = remove_xml_element_with(
                                &sxml,
                                "<drawing ",
                                &format!("r:id=\"{LOGO_DRAWING_REL_ID}\""),
                            );
                            for rid in &plan.old_drawing_rel_ids {
                                no_draw = remove_xml_element_with(
                                    &no_draw,
                                    "<drawing ",
                                    &format!("r:id=\"{rid}\""),
                                );
                            }
                            let next_sxml = set_cell_rich_image_preserving_style(
                                &no_draw,
                                &origin_ref,
                                vm_1based,
                            );
                            sheet_xmls.insert(plan.sheet_path.clone(), next_sxml);
                        }

                        sheet_entries.push(SheetLogoSyncEntry {
                            sheet_name: plan.sheet_name.clone(),
                            logo_box_ref: box_ref_str,
                            box_width_pt: plan.box_w_pt,
                            box_height_pt: plan.box_h_pt,
                            box_ratio: plan.box_ratio,
                            chosen_variant: chosen.variant.to_string(),
                            logo_ratio: Some((chosen.aspect_ratio * 100.0).round() / 100.0),
                        });
                    }
                } else {
                    // Clear logo + restore "COMPANY LOGO" placeholder text
                    if let Some(sxml) = sheet_xmls.get(&plan.sheet_path).cloned() {
                        let mut next_sxml = remove_xml_element_with(
                            &sxml,
                            "<drawing ",
                            &format!("r:id=\"{LOGO_DRAWING_REL_ID}\""),
                        );
                        for rid in &plan.old_drawing_rel_ids {
                            next_sxml = remove_xml_element_with(
                                &next_sxml,
                                "<drawing ",
                                &format!("r:id=\"{rid}\""),
                            );
                        }
                        if let Some(ref mut sst) = sst_opt {
                            next_sxml = replace_cell_string_preserving_style(
                                &next_sxml,
                                &origin_ref,
                                "COMPANY LOGO",
                                sst,
                            );
                        } else {
                            next_sxml = set_cell_inline_text_preserving_style(
                                &next_sxml,
                                &origin_ref,
                                "COMPANY LOGO",
                            );
                        }
                        sheet_xmls.insert(plan.sheet_path.clone(), next_sxml);
                    }

                    sheet_entries.push(SheetLogoSyncEntry {
                        sheet_name: plan.sheet_name.clone(),
                        logo_box_ref: box_ref_str,
                        box_width_pt: plan.box_w_pt,
                        box_height_pt: plan.box_h_pt,
                        box_ratio: plan.box_ratio,
                        chosen_variant: "none".to_string(),
                        logo_ratio: None,
                    });
                }
            }

            // Emit RichData XML parts when logos are active
            if !rich_entries.is_empty() {
                new_zip_text.insert(
                    "xl/metadata.xml".to_string(),
                    build_richdata_metadata_xml(rich_entries.len()),
                );
                new_zip_text.insert(
                    "xl/richData/richValueRel.xml".to_string(),
                    build_richdata_rels_xml(rich_media_files.len()),
                );
                new_zip_text.insert(
                    "xl/richData/_rels/richValueRel.xml.rels".to_string(),
                    build_richdata_rels_rels_xml(&rich_media_files),
                );
                new_zip_text.insert(
                    "xl/richData/rdrichvaluestructure.xml".to_string(),
                    build_richdata_structure_xml(),
                );
                new_zip_text.insert(
                    "xl/richData/rdrichvalue.xml".to_string(),
                    build_richdata_values_xml(&rich_entries),
                );
                new_zip_text.insert(
                    "xl/richData/rdRichValueTypes.xml".to_string(),
                    build_richdata_types_xml(),
                );
                ct_xml = ensure_richdata_content_types(&ct_xml);
                wb_rels_xml = ensure_workbook_richdata_rels(&wb_rels_xml);
            }

            // Recompute exact sharedStrings.xml if present
            let new_sst_xml = sst_opt.map(|sst| {
                let refs: Vec<&str> = sheet_xmls.values().map(|s| s.as_str()).collect();
                let total = count_shared_string_refs(&refs);
                sst.to_xml(total)
            });

            let dst_file = File::create(&tmp_path)
                .map_err(|e| format!("Failed to create temp XLSX {}: {e}", tmp_path.display()))?;
            let mut zout = ZipWriter::new(dst_file);
            let deflate = SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);

            for i in 0..zin.len() {
                let mut entry = zin
                    .by_index(i)
                    .map_err(|e| format!("Failed to read ZIP entry #{i}: {e}"))?;
                let name = entry.name().to_string();
                if remove_zip_entries.contains(&name)
                    || new_zip_text.contains_key(&name)
                    || new_zip_bytes.contains_key(&name)
                {
                    continue;
                }
                let options = SimpleFileOptions::default().compression_method(entry.compression());
                zout.start_file(&name, options)
                    .map_err(|e| format!("Failed to start ZIP entry {name}: {e}"))?;

                if name == "[Content_Types].xml" {
                    zout.write_all(ct_xml.as_bytes())
                        .map_err(|e| format!("Write error on {name}: {e}"))?;
                } else if name == "xl/_rels/workbook.xml.rels" {
                    zout.write_all(wb_rels_xml.as_bytes())
                        .map_err(|e| format!("Write error on {name}: {e}"))?;
                } else if name == "xl/sharedStrings.xml" {
                    if let Some(ref s) = new_sst_xml {
                        zout.write_all(s.as_bytes())
                            .map_err(|e| format!("Write error on {name}: {e}"))?;
                    } else {
                        let mut buf = Vec::new();
                        entry
                            .read_to_end(&mut buf)
                            .map_err(|e| format!("Failed to copy ZIP entry {name}: {e}"))?;
                        zout.write_all(&buf)
                            .map_err(|e| format!("Write error on {name}: {e}"))?;
                    }
                } else if let Some(updated_sheet) = sheet_xmls.get(&name) {
                    zout.write_all(updated_sheet.as_bytes())
                        .map_err(|e| format!("Write error on {name}: {e}"))?;
                } else if let Some(updated_rels) = sheet_rels_map.get(&name) {
                    zout.write_all(updated_rels.as_bytes())
                        .map_err(|e| format!("Write error on {name}: {e}"))?;
                } else {
                    let mut buf = Vec::new();
                    entry
                        .read_to_end(&mut buf)
                        .map_err(|e| format!("Failed to copy ZIP entry {name}: {e}"))?;
                    zout.write_all(&buf)
                        .map_err(|e| format!("Failed to write ZIP entry {name}: {e}"))?;
                }
            }

            for (path, content) in &new_zip_text {
                zout.start_file(path, deflate)
                    .map_err(|e| format!("Failed to add {path}: {e}"))?;
                zout.write_all(content.as_bytes())
                    .map_err(|e| format!("Failed to write {path}: {e}"))?;
            }
            for (path, bytes) in &new_zip_bytes {
                zout.start_file(path, deflate)
                    .map_err(|e| format!("Failed to add {path}: {e}"))?;
                zout.write_all(bytes)
                    .map_err(|e| format!("Failed to write {path}: {e}"))?;
            }

            zout.finish()
                .map_err(|e| format!("Failed to finalize temp XLSX {}: {e}", tmp_path.display()))?;

            let primary_ratio = sheet_entries.first().map(|s| s.box_ratio).unwrap_or(1.0);
            let primary_logo_ratio = sheet_entries.first().and_then(|s| s.logo_ratio);
            let variants: std::collections::HashSet<&str> = sheet_entries
                .iter()
                .map(|s| s.chosen_variant.as_str())
                .collect();
            let chosen_summary = if variants.len() == 1 {
                variants.into_iter().next().unwrap_or("none").to_string()
            } else if variants.contains("landscape") && variants.contains("portrait") {
                "mixed".to_string()
            } else {
                sheet_entries
                    .first()
                    .map(|s| s.chosen_variant.clone())
                    .unwrap_or_else(|| "none".to_string())
            };

            result_summary = Some(TemplateLogoSyncEntry {
                filename,
                box_ratio: primary_ratio,
                chosen_variant: chosen_summary,
                logo_ratio: primary_logo_ratio,
                sheets: sheet_entries,
            });
        }
    }

    atomic_replace_file(&tmp_path, xlsx_path)?;
    Ok(result_summary)
}

/// Atomically embeds or replaces a single company logo inside an `.xlsx` ZIP package across all
/// detected `"COMPANY LOGO"` zones with proportional aspect-preserving fit.
pub fn replace_template_logo(xlsx_path: &Path, logo_bytes: &[u8]) -> Result<bool, String> {
    if !xlsx_path.is_file() {
        return Err(format!("XLSX file not found: {}", xlsx_path.display()));
    }
    if logo_bytes.is_empty() {
        return Err("Logo bytes cannot be empty.".to_string());
    }
    let (w, h) = parse_image_dimensions(logo_bytes).unwrap_or((300, 100));
    let ratio = (w as f64) / (h.max(1) as f64);
    let variant = detect_logo_orientation(w, h);
    let asset = LogoAsset {
        variant,
        bytes: logo_bytes,
        width: w,
        height: h,
        aspect_ratio: ratio,
    };
    let res = if variant == "landscape" {
        sync_template_logos_smart(xlsx_path, Some(&asset), None)?
    } else {
        sync_template_logos_smart(xlsx_path, None, Some(&asset))?
    };
    Ok(res.is_some())
}

/// Removes all embedded company logos from a template `.xlsx` and restores `"COMPANY LOGO"`
/// placeholder text cleanly.
pub fn clear_template_logo(xlsx_path: &Path) -> Result<bool, String> {
    if !xlsx_path.is_file() {
        return Err(format!("XLSX file not found: {}", xlsx_path.display()));
    }
    let res = sync_template_logos_smart(xlsx_path, None, None)?;
    Ok(res.is_some())
}

/// Convenience helper that updates the `Company Setup` tab (for QT/INV/LO/SO AND Claim Form
/// templates!) and applies smart dual-logo proportional embedding (or clears logos when both
/// slots are `None`).
pub fn sync_company_to_template_xlsx_dual(
    xlsx_path: &Path,
    company_data: &CompanySetupFields,
    landscape: Option<&LogoAsset<'_>>,
    portrait: Option<&LogoAsset<'_>>,
) -> Result<Option<TemplateLogoSyncEntry>, String> {
    let _ = sync_company_setup_sheet(xlsx_path, company_data)?;
    sync_template_logos_smart(xlsx_path, landscape, portrait)
}

/// Convenience helper that updates the `Company Setup` tab and embeds/replaces (when `Some(bytes)`)
/// or clears (when `None`) the company logo cleanly on any FerroDesk or legacy template `.xlsx`.
pub fn sync_company_to_template_xlsx(
    xlsx_path: &Path,
    company_data: &CompanySetupFields,
    logo_png_bytes: Option<&[u8]>,
) -> Result<bool, String> {
    let setup_synced = sync_company_setup_sheet(xlsx_path, company_data)?;
    let logo_changed = match logo_png_bytes.filter(|b| !b.is_empty()) {
        Some(bytes) => replace_template_logo(xlsx_path, bytes)?,
        None => clear_template_logo(xlsx_path)?,
    };
    Ok(setup_synced || logo_changed)
}

fn extract_xml_attr(tag: &str, attr_name: &str) -> Option<String> {
    let pat = format!("{attr_name}=\"");
    let start = tag.find(&pat)? + pat.len();
    let end_rel = tag[start..].find('"')?;
    Some(xml_unescape(&tag[start..start + end_rel]))
}

fn resolve_workbook_sheet_paths(
    workbook_xml: &str,
    rels_xml: &str,
) -> Vec<(String, String, String)> {
    // Map rId -> normalized zip entry path (e.g. "xl/worksheets/sheet2.xml")
    let mut rel_map: HashMap<String, String> = HashMap::new();
    let mut cursor = 0usize;
    while let Some(pos) = rels_xml[cursor..].find("<Relationship ") {
        let start = cursor + pos;
        let end = match rels_xml[start..].find('>') {
            Some(e) => start + e + 1,
            None => break,
        };
        let tag = &rels_xml[start..end];
        if let (Some(id), Some(target)) = (
            extract_xml_attr(tag, "Id"),
            extract_xml_attr(tag, "Target"),
        ) {
            let norm = if let Some(stripped) = target.strip_prefix('/') {
                stripped.to_string()
            } else if target.starts_with("xl/") {
                target
            } else {
                format!("xl/{}", target.trim_start_matches("./"))
            };
            rel_map.insert(id, norm);
        }
        cursor = end;
    }

    let mut sheets = Vec::new();
    let mut s_cursor = 0usize;
    while let Some(pos) = workbook_xml[s_cursor..].find("<sheet ") {
        let start = s_cursor + pos;
        let end = match workbook_xml[start..].find('>') {
            Some(e) => start + e + 1,
            None => break,
        };
        let tag = &workbook_xml[start..end];
        if let (Some(name), Some(rid)) = (
            extract_xml_attr(tag, "name"),
            extract_xml_attr(tag, "r:id"),
        ) {
            let sheet_id = extract_xml_attr(tag, "sheetId").unwrap_or_default();
            if let Some(zip_path) = rel_map.get(&rid) {
                sheets.push((name, sheet_id, zip_path.clone()));
            }
        }
        s_cursor = end;
    }
    sheets
}

fn find_cell_span(xml: &str, cell_ref: &str) -> Option<(usize, usize, String, String)> {
    let needle = format!("<c r=\"{cell_ref}\"");
    let mut search_from = 0usize;
    while let Some(rel) = xml[search_from..].find(&needle) {
        let start = search_from + rel;
        let after_name = start + needle.len();
        let next_ch = xml[after_name..].chars().next();
        if next_ch != Some(' ') && next_ch != Some('>') && next_ch != Some('/') {
            search_from = after_name;
            continue;
        }
        let gt_rel = xml[start..].find('>')?;
        let open_tag = xml[start..start + gt_rel + 1].to_string();
        if xml.as_bytes()[start + gt_rel - 1] == b'/' {
            return Some((start, start + gt_rel + 1, open_tag, String::new()));
        }
        let body_start = start + gt_rel + 1;
        let close_rel = xml[body_start..].find("</c>")?;
        let body = xml[body_start..body_start + close_rel].to_string();
        return Some((start, body_start + close_rel + 4, open_tag, body));
    }
    None
}

fn read_cell_text_value(xml: &str, cell_ref: &str, sst: &SharedStringsTable) -> Option<String> {
    let (_, _, open_tag, body) = find_cell_span(xml, cell_ref)?;
    let t_attr = extract_xml_attr(&open_tag, "t");
    if t_attr.as_deref() == Some("inlineStr") {
        let mut out = String::new();
        let mut cur = 0usize;
        while let Some(t_rel) = body[cur..].find("<t") {
            let t_open = cur + t_rel;
            let gt = body[t_open..].find('>')?;
            let content_start = t_open + gt + 1;
            if body[t_open..content_start].ends_with("/>") {
                cur = content_start;
                continue;
            }
            let t_close = body[content_start..].find("</t>")?;
            out.push_str(&xml_unescape(&body[content_start..content_start + t_close]));
            cur = content_start + t_close + 4;
        }
        return Some(out);
    }

    let v_start = body.find("<v>")? + 3;
    let v_end = v_start + body[v_start..].find("</v>")?;
    let raw_v = &body[v_start..v_end];
    if t_attr.as_deref() == Some("s") {
        let idx = raw_v.trim().parse::<usize>().ok()?;
        sst.strings.get(idx).cloned()
    } else {
        Some(xml_unescape(raw_v))
    }
}

fn replace_cell_string_preserving_style(
    xml: &str,
    cell_ref: &str,
    value: &str,
    sst: &mut SharedStringsTable,
) -> String {
    let Some((start, end, open_tag, _)) = find_cell_span(xml, cell_ref) else {
        return xml.to_string();
    };
    let s_attr = extract_xml_attr(&open_tag, "s")
        .map(|s| format!(" s=\"{s}\""))
        .unwrap_or_default();
    let trimmed = value.trim();
    let replacement = if trimmed.is_empty() {
        format!("<c r=\"{cell_ref}\"{s_attr}/>")
    } else {
        let idx = sst.intern(trimmed);
        format!("<c r=\"{cell_ref}\"{s_attr} t=\"s\"><v>{idx}</v></c>")
    };
    let mut out = String::with_capacity(xml.len() + replacement.len());
    out.push_str(&xml[..start]);
    out.push_str(&replacement);
    out.push_str(&xml[end..]);
    out
}

fn replace_cell_number_preserving_style(xml: &str, cell_ref: &str, num: i64) -> String {
    let Some((start, end, open_tag, _)) = find_cell_span(xml, cell_ref) else {
        return xml.to_string();
    };
    let s_attr = extract_xml_attr(&open_tag, "s")
        .map(|s| format!(" s=\"{s}\""))
        .unwrap_or_default();
    let replacement = format!("<c r=\"{cell_ref}\"{s_attr}><v>{num}</v></c>");
    let mut out = String::with_capacity(xml.len() + replacement.len());
    out.push_str(&xml[..start]);
    out.push_str(&replacement);
    out.push_str(&xml[end..]);
    out
}

fn update_formula_cached_value_if_matches(
    xml: &str,
    cell_ref: &str,
    formula_must_contain: &str,
    cached_value: &str,
) -> String {
    let Some((start, end, open_tag, body)) = find_cell_span(xml, cell_ref) else {
        return xml.to_string();
    };
    if !body.contains("<f") || !body.contains(formula_must_contain) {
        return xml.to_string();
    }

    let escaped = xml_escape(cached_value);
    let new_body = if let Some(v_open) = body.find("<v") {
        if let Some(v_gt) = body[v_open..].find('>') {
            if body[v_open..v_open + v_gt + 1].ends_with("/>") {
                format!(
                    "{}<v>{escaped}</v>{}",
                    &body[..v_open],
                    &body[v_open + v_gt + 1..]
                )
            } else if let Some(v_close_rel) = body[v_open + v_gt + 1..].find("</v>") {
                let v_end = v_open + v_gt + 1 + v_close_rel + 4;
                format!("{}<v>{escaped}</v>{}", &body[..v_open], &body[v_end..])
            } else {
                return xml.to_string();
            }
        } else {
            return xml.to_string();
        }
    } else {
        format!("{body}<v>{escaped}</v>")
    };

    // Ensure t="str" is present on formula cells storing a string cached result
    let updated_open_tag = if open_tag.contains("t=\"") {
        open_tag
    } else if open_tag.ends_with('>') {
        format!("{} t=\"str\">", &open_tag[..open_tag.len() - 1])
    } else {
        open_tag
    };

    let mut out = String::with_capacity(xml.len() + new_body.len() + 16);
    out.push_str(&xml[..start]);
    out.push_str(&updated_open_tag);
    out.push_str(&new_body);
    out.push_str("</c>");
    out.push_str(&xml[end..]);
    out
}

/// Safely updates the `'Company Setup'` tab (and cached formula values referencing it) in an
/// `.xlsx` template, preserving formatting, formulas, merged cells, `richData`, `drawings`,
/// `metadata.xml`, and `calcChain.xml`, while maintaining exact `sharedStrings.xml` `count` and
/// `uniqueCount`. Returns `Ok(false)` gracefully if the workbook has no `'Company Setup'` sheet.
pub fn sync_company_setup_sheet(
    xlsx_path: &Path,
    profile: &CompanySetupFields,
) -> Result<bool, String> {
    if !xlsx_path.is_file() {
        return Err(format!("XLSX file not found: {}", xlsx_path.display()));
    }

    let tmp_path = unique_atomic_temp_path(xlsx_path);

    {
        let src_file = File::open(xlsx_path)
            .map_err(|e| format!("Failed to open {}: {e}", xlsx_path.display()))?;
        let mut zin = ZipArchive::new(src_file)
            .map_err(|e| format!("Failed to read ZIP {}: {e}", xlsx_path.display()))?;

        let read_opt = |zip: &mut ZipArchive<File>, name: &str| -> Option<String> {
            let mut entry = zip.by_name(name).ok()?;
            let mut s = String::new();
            entry.read_to_string(&mut s).ok()?;
            Some(s)
        };

        let Some(wb_xml) = read_opt(&mut zin, "xl/workbook.xml") else {
            return Ok(false);
        };
        let Some(rels_xml) = read_opt(&mut zin, "xl/_rels/workbook.xml.rels") else {
            return Ok(false);
        };

        let sheets = resolve_workbook_sheet_paths(&wb_xml, &rels_xml);
        let setup_sheet_path = match sheets
            .iter()
            .find(|(name, _, _)| name.trim().eq_ignore_ascii_case("Company Setup"))
        {
            Some((_, _, p)) => p.clone(),
            None => return Ok(false),
        };

        let has_sst = zin.by_name("xl/sharedStrings.xml").is_ok();
        let raw_sst = read_opt(&mut zin, "xl/sharedStrings.xml")
            .unwrap_or_else(|| "<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" count=\"0\" uniqueCount=\"0\"></sst>".to_string());
        let mut sst = SharedStringsTable::parse(&raw_sst)?;

        // Load all worksheet XMLs so shared string reference counts stay exact across the workbook
        let mut sheet_xmls: HashMap<String, String> = HashMap::new();
        for (_, _, path) in &sheets {
            if let Some(xml) = read_opt(&mut zin, path) {
                sheet_xmls.insert(path.clone(), xml);
            }
        }

        let Some(mut setup_xml) = sheet_xmls.get(&setup_sheet_path).cloned() else {
            return Ok(false);
        };

        // Detect Claim Form Company Setup layout (A1 = "COMPANY & EXPENSE CLAIM SETUP", A3 = "Company Name", B3:B8 values)
        let a1_setup = read_cell_text_value(&setup_xml, "A1", &sst).unwrap_or_default();
        let a3_setup = read_cell_text_value(&setup_xml, "A3", &sst).unwrap_or_default();
        let is_claim_setup = a1_setup.to_ascii_uppercase().contains("CLAIM SETUP")
            || a3_setup.trim().eq_ignore_ascii_case("Company Name");

        if is_claim_setup {
            let combined_addr = [
                profile.address_line1.trim(),
                profile.address_line2.trim(),
                profile.address_line3.trim(),
            ]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
            let claim_prefix = profile
                .doc_prefix
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|p| format!("CLM-{p}-"))
                .unwrap_or_else(|| "CLM-COMP-".to_string());

            let set_claim_cell = |xml: &str, cell_ref: &str, val: &str, sst: &mut SharedStringsTable| {
                if has_sst {
                    replace_cell_string_preserving_style(xml, cell_ref, val, sst)
                } else {
                    set_cell_inline_text_preserving_style(xml, cell_ref, val)
                }
            };

            setup_xml = set_claim_cell(&setup_xml, "B3", profile.company_name.trim(), &mut sst);
            setup_xml = set_claim_cell(&setup_xml, "B4", profile.ssm_reg_no.trim(), &mut sst);
            setup_xml = set_claim_cell(&setup_xml, "B5", &combined_addr, &mut sst);
            setup_xml = set_claim_cell(&setup_xml, "B6", profile.phone.trim(), &mut sst);
            setup_xml = set_claim_cell(&setup_xml, "B7", profile.email.trim(), &mut sst);
            setup_xml = set_claim_cell(&setup_xml, "B8", &claim_prefix, &mut sst);
            sheet_xmls.insert(setup_sheet_path.clone(), setup_xml);

            // Also update cached formula display strings on Claim Summary (sheet1 C1:C4)
            if let Some((_, _, summary_path)) = sheets.first() {
                if summary_path != &setup_sheet_path {
                    if let Some(mut s1) = sheet_xmls.get(summary_path).cloned() {
                        let c1_val = if profile.company_name.trim().is_empty() {
                            "Company Name (Set in Company Setup)".to_string()
                        } else {
                            profile.company_name.trim().to_string()
                        };
                        let c2_val = if profile.ssm_reg_no.trim().is_empty() {
                            String::new()
                        } else {
                            format!("Reg. No. {}", profile.ssm_reg_no.trim())
                        };
                        let p_trim = profile.phone.trim();
                        let e_trim = profile.email.trim();
                        let c4_val = match (p_trim.is_empty(), e_trim.is_empty()) {
                            (false, false) => format!("Tel: {p_trim} | Email: {e_trim}"),
                            (false, true) => format!("Tel: {p_trim}"),
                            (true, false) => format!("Email: {e_trim}"),
                            (true, true) => String::new(),
                        };
                        s1 = update_formula_cached_value_if_matches(&s1, "C1", "'Company Setup'!B3", &c1_val);
                        s1 = update_formula_cached_value_if_matches(&s1, "C2", "'Company Setup'!B4", &c2_val);
                        s1 = update_formula_cached_value_if_matches(&s1, "C3", "'Company Setup'!B5", &combined_addr);
                        s1 = update_formula_cached_value_if_matches(&s1, "C4", "'Company Setup'!B6", &c4_val);
                        sheet_xmls.insert(summary_path.clone(), s1);
                    }
                }
            }
        } else {
            // Detect whether rows 18..20 hold Bank Details (QT/INV/SO) or Delivery Address (Local Order)
            let b17 = read_cell_text_value(&setup_xml, "B17", &sst).unwrap_or_default();
            let b18 = read_cell_text_value(&setup_xml, "B18", &sst).unwrap_or_default();
            let is_delivery_section = b17.to_ascii_lowercase().contains("delivery")
                || b18.to_ascii_lowercase().contains("delivery");

            // Update banner B2 prefix ("<COMPANY> — ... SETUP")
            if !profile.company_name.trim().is_empty() {
                if let Some(b2_text) = read_cell_text_value(&setup_xml, "B2", &sst) {
                    let updated_banner = if let Some(dash_pos) = b2_text.find(" — ") {
                        format!("{}{}", profile.company_name.trim(), &b2_text[dash_pos..])
                    } else if b2_text.to_ascii_uppercase().contains("SETUP") {
                        format!("{} — {}", profile.company_name.trim(), b2_text.trim())
                    } else {
                        String::new()
                    };
                    if !updated_banner.is_empty() {
                        setup_xml = replace_cell_string_preserving_style(
                            &setup_xml,
                            "B2",
                            &updated_banner,
                            &mut sst,
                        );
                    }
                }
            }

            let signatory_contact = profile
                .signatory_contact
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&profile.phone);

            // Real template coordinates verified across all 5 normalized templates:
            // C5: Company Name, C6: SSM Reg No, C7..C9: Address 1..3, C10: Phone, C11: Email,
            // C12: Correspondence Address, C14: Signatory Name, C15: Signatory Title, C16: Signatory Contact
            setup_xml = replace_cell_string_preserving_style(&setup_xml, "C5", &profile.company_name, &mut sst);
            setup_xml = replace_cell_string_preserving_style(&setup_xml, "C6", &profile.ssm_reg_no, &mut sst);
            setup_xml = replace_cell_string_preserving_style(&setup_xml, "C7", &profile.address_line1, &mut sst);
            setup_xml = replace_cell_string_preserving_style(&setup_xml, "C8", &profile.address_line2, &mut sst);
            setup_xml = replace_cell_string_preserving_style(&setup_xml, "C9", &profile.address_line3, &mut sst);
            setup_xml = replace_cell_string_preserving_style(&setup_xml, "C10", &profile.phone, &mut sst);
            setup_xml = replace_cell_string_preserving_style(&setup_xml, "C11", &profile.email, &mut sst);
            setup_xml = replace_cell_string_preserving_style(
                &setup_xml,
                "C12",
                profile.correspondence_address.as_deref().unwrap_or(""),
                &mut sst,
            );
            setup_xml = replace_cell_string_preserving_style(&setup_xml, "C14", &profile.signatory_name, &mut sst);
            setup_xml = replace_cell_string_preserving_style(&setup_xml, "C15", &profile.signatory_title, &mut sst);
            setup_xml = replace_cell_string_preserving_style(&setup_xml, "C16", signatory_contact, &mut sst);

            if is_delivery_section {
                setup_xml = replace_cell_string_preserving_style(&setup_xml, "C18", &profile.address_line1, &mut sst);
                setup_xml = replace_cell_string_preserving_style(&setup_xml, "C19", &profile.address_line2, &mut sst);
                setup_xml = replace_cell_string_preserving_style(&setup_xml, "C20", &profile.address_line3, &mut sst);
            } else {
                setup_xml = replace_cell_string_preserving_style(&setup_xml, "C18", &profile.bank_name, &mut sst);
                setup_xml = replace_cell_string_preserving_style(&setup_xml, "C19", &profile.bank_account_no, &mut sst);
                setup_xml = replace_cell_string_preserving_style(&setup_xml, "C20", &profile.bank_account_name, &mut sst);
            }

            // Default validity / terms days at C22 based on B22 label
            let b22 = read_cell_text_value(&setup_xml, "B22", &sst)
                .unwrap_or_default()
                .to_ascii_lowercase();
            let target_days = if b22.contains("validity") {
                profile.default_qt_days
            } else if b22.contains("payment") {
                profile.default_inv_days
            } else if b22.contains("delivery") {
                profile.default_lo_days
            } else if b22.contains("service") {
                profile.default_so_days
            } else {
                None
            };
            if let Some(days) = target_days.filter(|&d| d > 0) {
                setup_xml = replace_cell_number_preserving_style(&setup_xml, "C22", days);
            }

            sheet_xmls.insert(setup_sheet_path.clone(), setup_xml);

            // Update cached formula display values on primary document sheet (sheet 1) without altering formulas
            if let Some((_, _, primary_path)) = sheets.first() {
                if primary_path != &setup_sheet_path {
                    if let Some(mut s1) = sheet_xmls.get(primary_path).cloned() {
                        let company = profile.company_name.trim();
                        let reg_line = format!("Reg. No. : {}", profile.ssm_reg_no.trim());
                        let contact_line = format!(
                            "Tel: {}   |   Email: {}",
                            profile.phone.trim(),
                            profile.email.trim()
                        );
                        let sig_line = format!(
                            "{} ({})",
                            profile.signatory_name.trim(),
                            signatory_contact.trim()
                        );

                        s1 = update_formula_cached_value_if_matches(&s1, "A1", "'Company Setup'!C5", company);
                        s1 = update_formula_cached_value_if_matches(&s1, "A2", "'Company Setup'!C6", &reg_line);
                        s1 = update_formula_cached_value_if_matches(&s1, "A3", "'Company Setup'!C7", profile.address_line1.trim());
                        s1 = update_formula_cached_value_if_matches(&s1, "A4", "'Company Setup'!C8", profile.address_line2.trim());
                        s1 = update_formula_cached_value_if_matches(&s1, "A5", "'Company Setup'!C9", profile.address_line3.trim());
                        s1 = update_formula_cached_value_if_matches(&s1, "A6", "'Company Setup'!C10", &contact_line);
                        s1 = update_formula_cached_value_if_matches(&s1, "D32", "'Company Setup'!C5", company);
                        s1 = update_formula_cached_value_if_matches(&s1, "D37", "'Company Setup'!C14", &sig_line);
                        s1 = update_formula_cached_value_if_matches(&s1, "D38", "'Company Setup'!C15", profile.signatory_title.trim());

                        if is_delivery_section {
                            s1 = update_formula_cached_value_if_matches(&s1, "A32", "'Company Setup'!C18", profile.address_line1.trim());
                            s1 = update_formula_cached_value_if_matches(&s1, "A33", "'Company Setup'!C19", profile.address_line2.trim());
                            s1 = update_formula_cached_value_if_matches(&s1, "A34", "'Company Setup'!C20", profile.address_line3.trim());
                        } else {
                            let bank_line = format!("Bank Account : {}", profile.bank_name.trim());
                            let acct_no_line = format!("Account No.   : {}", profile.bank_account_no.trim());
                            let acct_name_line = format!("Account Name : {}", profile.bank_account_name.trim());
                            s1 = update_formula_cached_value_if_matches(&s1, "A32", "'Company Setup'!C18", &bank_line);
                            s1 = update_formula_cached_value_if_matches(&s1, "A33", "'Company Setup'!C19", &acct_no_line);
                            s1 = update_formula_cached_value_if_matches(&s1, "A34", "'Company Setup'!C20", &acct_name_line);
                        }

                        sheet_xmls.insert(primary_path.clone(), s1);
                    }
                }
            }

            // Update log sheet B2 banner prefix ("<COMPANY> — ... TRACKER") if present
            if !profile.company_name.trim().is_empty() {
                for (_, _, path) in &sheets {
                    if path == &setup_sheet_path {
                        continue;
                    }
                    if let Some(xml) = sheet_xmls.get(path).cloned() {
                        if let Some(b2_text) = read_cell_text_value(&xml, "B2", &sst) {
                            if b2_text.to_ascii_uppercase().contains("TRACKER") {
                                let updated = if let Some(dash_pos) = b2_text.find(" — ") {
                                    format!("{}{}", profile.company_name.trim(), &b2_text[dash_pos..])
                                } else {
                                    format!("{} — {}", profile.company_name.trim(), b2_text.trim())
                                };
                                let updated_xml = replace_cell_string_preserving_style(
                                    &xml,
                                    "B2",
                                    &updated,
                                    &mut sst,
                                );
                                sheet_xmls.insert(path.clone(), updated_xml);
                            }
                        }
                    }
                }
            }
        }

        // Recount exact shared string references across ALL worksheets
        let all_sheet_refs: Vec<&str> = sheet_xmls.values().map(|s| s.as_str()).collect();
        let total_refs = count_shared_string_refs(&all_sheet_refs);
        let new_sst = sst.to_xml(total_refs);

        let dst_file = File::create(&tmp_path)
            .map_err(|e| format!("Failed to create temp XLSX {}: {e}", tmp_path.display()))?;
        let mut zout = ZipWriter::new(dst_file);

        for i in 0..zin.len() {
            let mut entry = zin
                .by_index(i)
                .map_err(|e| format!("Failed to read ZIP entry #{i}: {e}"))?;
            let name = entry.name().to_string();
            let options = SimpleFileOptions::default().compression_method(entry.compression());

            zout.start_file(&name, options)
                .map_err(|e| format!("Failed to start ZIP entry {name}: {e}"))?;

            if name == "xl/sharedStrings.xml" {
                zout.write_all(new_sst.as_bytes())
                    .map_err(|e| format!("Write error on {name}: {e}"))?;
            } else if let Some(updated_sheet) = sheet_xmls.get(&name) {
                zout.write_all(updated_sheet.as_bytes())
                    .map_err(|e| format!("Write error on {name}: {e}"))?;
            } else {
                let mut bytes = Vec::new();
                entry
                    .read_to_end(&mut bytes)
                    .map_err(|e| format!("Failed to copy {name}: {e}"))?;
                zout.write_all(&bytes)
                    .map_err(|e| format!("Write error on {name}: {e}"))?;
            }
        }

        zout.finish()
            .map_err(|e| format!("Failed to finalize temp XLSX {}: {e}", tmp_path.display()))?;
    }

    atomic_replace_file(&tmp_path, xlsx_path)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::resolve_ssm_root;

    fn extract_formula_cells(xml: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut cursor = 0usize;
        while let Some(c_rel) = xml[cursor..].find("<c r=\"") {
            let c_start = cursor + c_rel;
            let ref_start = c_start + 6;
            let ref_end_rel = xml[ref_start..].find('"').unwrap();
            let cell_ref = &xml[ref_start..ref_start + ref_end_rel];
            let gt_rel = xml[c_start..].find('>').unwrap();
            if xml.as_bytes()[c_start + gt_rel - 1] == b'/' {
                cursor = c_start + gt_rel + 1;
                continue;
            }
            let close_rel = xml[c_start + gt_rel + 1..].find("</c>").unwrap();
            let body = &xml[c_start + gt_rel + 1..c_start + gt_rel + 1 + close_rel];
            if body.contains("<f>") || body.contains("<f ") {
                out.push(cell_ref.to_string());
            }
            cursor = c_start + gt_rel + 1 + close_rel + 4;
        }
        out
    }

    #[test]
    fn test_generate_all_five_templates_to_temp_dir() {
        let ssm_root = resolve_ssm_root();
        let tmp_dir = std::env::temp_dir().join("ferrodesk_phase2_excel_test");
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();

        let cases = [
            ("QT", "QT-ACME-9901", 18561_i64, 0_i64),
            ("INV", "INV-ACME-9902", 18561_i64, 561_i64),
            ("LO", "LO-ACME-9903", 18561_i64, 0_i64),
            ("SO_ITEMIZED", "SO-ACME-9904", 18561_i64, 0_i64),
            ("SO_PACKAGE", "SO-ACME-9905", 25000_i64, 2000_i64),
        ];

        for (doc_type, doc_no, subtotal, discount) in cases {
            let input = FilingExcelInput {
                doc_type: doc_type.to_string(),
                doc_no: doc_no.to_string(),
                party_name: "Sample Client & Co".to_string(),
                party_org: "HQ Branch".to_string(),
                party_phone: "+60 12-000 0000".to_string(),
                issue_date: "2026-12-20".to_string(),
                due_date: "2027-01-19".to_string(),
                reference_no: Some("QT-ACME-0021".to_string()),
                project_summary: "Workstation Maintenance & Component Upgrade".to_string(),
                status: "Draft".to_string(),
                notes: "Automated round-trip template verification".to_string(),
                items: vec![
                    FilingItemInput {
                        line_order: 1,
                        is_checked: true,
                        qty: 1.0,
                        description: "Enterprise Battery Pack".to_string(),
                        unit_price_sen: 10791,
                        amount_sen: 10791,
                    },
                    FilingItemInput {
                        line_order: 2,
                        is_checked: false,
                        qty: 1.0,
                        description: "Replacement Acoustic Module".to_string(),
                        unit_price_sen: 4770,
                        amount_sen: 4770,
                    },
                    FilingItemInput {
                        line_order: 3,
                        is_checked: false,
                        qty: 1.0,
                        description: "Labor / Diagnostic & Install".to_string(),
                        unit_price_sen: 3000,
                        amount_sen: 3000,
                    },
                ],
                subtotal_sen: subtotal,
                discount_sen: discount,
                total_sen: subtotal - discount,
            };

            let (out_path, _) = generate_filing_xlsx(&ssm_root, &input, Some(&tmp_dir))
                .unwrap_or_else(|e| panic!("Failed to generate {doc_type}: {e}"));

            let f = File::open(&out_path).unwrap();
            let mut z = ZipArchive::new(f).unwrap();

            // Core OOXML parts must be preserved (logo-free templates intentionally have empty xl/media/)
            for req in [
                "[Content_Types].xml",
                "xl/workbook.xml",
                "xl/styles.xml",
                "xl/worksheets/sheet1.xml",
                "xl/worksheets/sheet2.xml",
                "xl/worksheets/sheet3.xml",
                "xl/sharedStrings.xml",
                "xl/calcChain.xml",
            ] {
                assert!(z.by_name(req).is_ok(), "Missing {req} in {doc_type}");
            }

            let read = |zip: &mut ZipArchive<File>, name: &str| {
                let mut s = String::new();
                zip.by_name(name).unwrap().read_to_string(&mut s).unwrap();
                s
            };
            let s1 = read(&mut z, "xl/worksheets/sheet1.xml");
            let s2 = read(&mut z, "xl/worksheets/sheet2.xml");
            let s3 = read(&mut z, "xl/worksheets/sheet3.xml");
            let sst_xml = read(&mut z, "xl/sharedStrings.xml");
            let cc_xml = read(&mut z, "xl/calcChain.xml");

            // Verify sharedStrings exact ref count
            let sst = SharedStringsTable::parse(&sst_xml).unwrap();
            let refs = count_shared_string_refs(&[&s1, &s2, &s3]);
            assert!(
                sst_xml.contains(&format!("count=\"{refs}\"")),
                "SST count mismatch for {doc_type}: expected {refs}"
            );
            assert!(
                sst_xml.contains(&format!("uniqueCount=\"{}\"", sst.strings.len())),
                "SST uniqueCount mismatch for {doc_type}"
            );
            assert!(sst.strings.contains(&doc_no.to_string()), "Doc no missing in SST for {doc_type}");
            assert!(sst.strings.contains(&"Sample Client & Co".to_string()), "Escaped party name missing in SST for {doc_type}");

            // Verify calcChain exact parity
            let f1 = extract_formula_cells(&s1);
            let f3 = extract_formula_cells(&s3);
            let expected_total = f1.len() + f3.len();
            let actual_cc = cc_xml.matches("<c r=\"").count();
            assert_eq!(
                actual_cc, expected_total,
                "calcChain count mismatch for {doc_type}: {actual_cc} != {expected_total}"
            );
            if matches!(doc_type, "QT" | "INV" | "LO") {
                assert!(s1.contains("ref=\"E15:E26\" si=\"0\""), "Shared formula ref lost in {doc_type}");
            }
        }

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_resolve_template_path_prefers_normalized_with_legacy_fallback() {
        let tmp_root = std::env::temp_dir().join(format!(
            "ferrodesk_tpl_resolve_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp_root);
        let tpl_dir = tmp_root.join("Templete");
        fs::create_dir_all(&tpl_dir).unwrap();

        // Only legacy present -> falls back cleanly
        let legacy_path = tpl_dir.join("ADMNZ_Quotation_Template.xlsx");
        fs::write(&legacy_path, b"legacy").unwrap();
        assert_eq!(resolve_template_path(&tmp_root, "QT").unwrap(), legacy_path);

        // Normalized present -> preferred over legacy
        let norm_path = tpl_dir.join("Quotation_Template.xlsx");
        fs::write(&norm_path, b"normalized").unwrap();
        assert_eq!(resolve_template_path(&tmp_root, "QT").unwrap(), norm_path);

        let _ = fs::remove_dir_all(&tmp_root);
    }

    #[test]
    fn test_sync_company_to_template_xlsx_logo_embed_and_clear() {
        let ssm_root = resolve_ssm_root();
        let src_tpl = resolve_template_path(&ssm_root, "QT").unwrap();
        let tmp_dir = std::env::temp_dir().join(format!(
            "ferrodesk_logo_roundtrip_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();
        let copy_path = tmp_dir.join("Quotation_Template.xlsx");
        fs::copy(&src_tpl, &copy_path).unwrap();

        let fields = CompanySetupFields {
            company_name: "FERRODESK DEMO SDN BHD".to_string(),
            doc_prefix: Some("DEMO".to_string()),
            ssm_reg_no: "202601000123 (001234567-A)".to_string(),
            address_line1: "LEVEL 5, TECH PLAZA".to_string(),
            address_line2: "JALAN INOVASI 1".to_string(),
            address_line3: "50000 KUALA LUMPUR".to_string(),
            correspondence_address: Some("PO BOX 100 KL".to_string()),
            phone: "+60 12-345 6789".to_string(),
            email: "hello@demo.example".to_string(),
            signatory_name: "Alex Tan".to_string(),
            signatory_title: "Director".to_string(),
            signatory_contact: Some("+60 12-345 6789".to_string()),
            bank_name: "DEMO BANK BERHAD".to_string(),
            bank_account_no: "112233445566".to_string(),
            bank_account_name: "FERRODESK DEMO SDN BHD".to_string(),
            default_qt_days: Some(30),
            default_inv_days: Some(30),
            default_lo_days: Some(14),
            default_so_days: Some(7),
        };

        // 1. Sync with logo_png_bytes = None -> keeps xl/media/ empty and syncs Company Setup + banners
        assert!(sync_company_to_template_xlsx(&copy_path, &fields, None).unwrap());
        {
            let mut z = ZipArchive::new(File::open(&copy_path).unwrap()).unwrap();
            assert!(z.by_name("xl/media/image1.png").is_err(), "Logo-free sync must leave xl/media empty");
            let mut sst = String::new();
            z.by_name("xl/sharedStrings.xml").unwrap().read_to_string(&mut sst).unwrap();
            assert!(sst.contains("FERRODESK DEMO SDN BHD — COMPANY &amp; QUOTATION SETUP"));
            assert!(sst.contains("FERRODESK DEMO SDN BHD — QUOTATION TRACKER"));
            let mut s1 = String::new();
            z.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut s1).unwrap();
            assert!(s1.contains("t=\"str\"><f>'Company Setup'!C5</f><v>FERRODESK DEMO SDN BHD</v>"));
        }

        // 2. Embed PNG logo -> injects Excel 365 native "Place in Cell" RichData + xl/media/image1.png (0 drawings!)
        assert!(sync_company_to_template_xlsx(&copy_path, &fields, Some(TRANSPARENT_1X1_PNG)).unwrap());
        {
            let mut z = ZipArchive::new(File::open(&copy_path).unwrap()).unwrap();
            let mut img = Vec::new();
            z.by_name("xl/media/image1.png").unwrap().read_to_end(&mut img).unwrap();
            assert_eq!(img.as_slice(), TRANSPARENT_1X1_PNG);
            assert!(z.by_name("xl/metadata.xml").is_ok());
            assert!(z.by_name("xl/richData/richValueRel.xml").is_ok());
            assert!(z.by_name("xl/richData/_rels/richValueRel.xml.rels").is_ok());
            assert!(z.by_name("xl/richData/rdrichvalue.xml").is_ok());
            assert!(z.by_name("xl/richData/rdrichvaluestructure.xml").is_ok());
            assert!(z.by_name("xl/richData/rdRichValueTypes.xml").is_ok());
            assert!(z.by_name("xl/drawings/drawing1.xml").is_err(), "Auto-placed logo must be in-cell RichData, not floating drawing");
            let mut s1 = String::new();
            z.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut s1).unwrap();
            assert!(s1.contains("vm=\"1\""), "D3 cell must reference vm=\"1\" RichData image");
            assert!(s1.contains("<v>#VALUE!</v>"));
            assert!(!s1.contains("rIdLogoDrawing"));
        }

        // 3. Clear logo -> removes injected media + RichData back to clean empty xl/media/ and restores COMPANY LOGO
        assert!(sync_company_to_template_xlsx(&copy_path, &fields, None).unwrap());
        {
            let mut z = ZipArchive::new(File::open(&copy_path).unwrap()).unwrap();
            assert!(z.by_name("xl/media/image1.png").is_err());
            assert!(z.by_name("xl/metadata.xml").is_err());
            assert!(z.by_name("xl/richData/rdrichvalue.xml").is_err());
            let mut s1 = String::new();
            z.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut s1).unwrap();
            assert!(!s1.contains("vm=\"1\""));
        }

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_sync_company_setup_and_logo_graceful_noop_on_minimal_xlsx() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "ferrodesk_excel_noop_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();

        let blank_path = tmp_dir.join("minimal_no_setup.xlsx");
        {
            let f = File::create(&blank_path).unwrap();
            let mut z = ZipWriter::new(f);
            let opts = SimpleFileOptions::default();
            z.start_file("xl/workbook.xml", opts).unwrap();
            z.write_all(
                b"<?xml version=\"1.0\" encoding=\"UTF-8\"?><workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>",
            )
            .unwrap();
            z.start_file("xl/_rels/workbook.xml.rels", opts).unwrap();
            z.write_all(
                b"<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/></Relationships>",
            )
            .unwrap();
            z.start_file("xl/worksheets/sheet1.xml", opts).unwrap();
            z.write_all(
                b"<?xml version=\"1.0\" encoding=\"UTF-8\"?><worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData/></worksheet>",
            )
            .unwrap();
            z.finish().unwrap();
        }

        assert_eq!(
            sync_company_setup_sheet(&blank_path, &CompanySetupFields::default()).unwrap(),
            false
        );
        assert_eq!(
            replace_template_logo(&blank_path, TRANSPARENT_1X1_PNG).unwrap(),
            false
        );

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_build_excel_pdf_export_script_hides_empty_cont_and_setup_and_sets_a4() {
        let script = build_excel_pdf_export_script(
            Path::new(r"C:\Temp\Claim_Form_Template.xlsx"),
            Path::new(r"C:\Temp\Claim_Form_Template.pdf"),
        );
        assert!(script.contains("Travel & Mileage (Cont*"));
        assert!(script.contains("Range('B10:M34').Value2"));
        assert!(script.contains("$ws.Visible = 0"));
        assert!(script.contains("Company Setup"));
        assert!(script.contains("$ws.PageSetup.PaperSize = 9"));
        assert!(script.contains("$ws.PageSetup.Orientation = 1"));
        assert!(script.contains("$ws.PageSetup.Orientation = 2"));
        assert!(script.contains("foreach ($k in $origVis.Keys)"));
        assert!(script.contains("$wb.Close($false)"));
    }

    fn make_synthetic_png(w: u32, h: u32) -> Vec<u8> {
        let mut png = TRANSPARENT_1X1_PNG.to_vec();
        png[16..20].copy_from_slice(&w.to_be_bytes());
        png[20..24].copy_from_slice(&h.to_be_bytes());
        png
    }

    fn make_synthetic_jpeg(w: u16, h: u16) -> Vec<u8> {
        vec![
            0xFF, 0xD8, // SOI
            0xFF, 0xC0, // SOF0
            0x00, 0x0B, // length 11
            0x08, // precision
            (h >> 8) as u8, (h & 0xFF) as u8,
            (w >> 8) as u8, (w & 0xFF) as u8,
            0x03, // components
            0x01, 0x11, 0x00,
            0xFF, 0xD9, // EOI
        ]
    }

    #[test]
    fn test_image_dimensions_and_smart_logo_decision_logic() {
        let land_png = make_synthetic_png(1949, 554);
        let sq_png = make_synthetic_png(1024, 1024);
        let tall_jpg = make_synthetic_jpeg(600, 900);

        assert_eq!(parse_image_dimensions(&land_png), Some((1949, 554)));
        assert_eq!(parse_image_dimensions(&sq_png), Some((1024, 1024)));
        assert_eq!(parse_image_dimensions(&tall_jpg), Some((600, 900)));

        assert_eq!(detect_logo_orientation(1949, 554), "landscape");
        assert_eq!(detect_logo_orientation(1024, 1024), "portrait");
        assert_eq!(detect_logo_orientation(600, 900), "portrait");

        let land = LogoAsset {
            variant: "landscape",
            bytes: &land_png,
            width: 1949,
            height: 554,
            aspect_ratio: 1949.0 / 554.0,
        };
        let port = LogoAsset {
            variant: "portrait",
            bytes: &sq_png,
            width: 1024,
            height: 1024,
            aspect_ratio: 1.0,
        };

        // Both uploaded:
        // QT/INV/LO/SO box ~3.00 -> Landscape; Claim Summary ~2.45 -> Landscape; Claim Detail ~1.54 -> Square/Portrait
        assert_eq!(choose_logo_for_box(3.00, Some(&land), Some(&port)).unwrap().variant, "landscape");
        assert_eq!(choose_logo_for_box(2.45, Some(&land), Some(&port)).unwrap().variant, "landscape");
        assert_eq!(choose_logo_for_box(1.54, Some(&land), Some(&port)).unwrap().variant, "portrait");
        assert_eq!(choose_logo_for_box(1.00, Some(&land), Some(&port)).unwrap().variant, "portrait");

        // Only 1 uploaded -> ALWAYS uses that 1 logo regardless of box shape
        assert_eq!(choose_logo_for_box(1.00, Some(&land), None).unwrap().variant, "landscape");
        assert_eq!(choose_logo_for_box(3.50, None, Some(&port)).unwrap().variant, "portrait");
        assert!(choose_logo_for_box(2.00, None, None).is_none());
    }

    #[test]
    fn test_dual_logo_smart_fit_on_claim_and_quotation_templates() {
        let ssm_root = resolve_ssm_root();
        let tmp_dir = std::env::temp_dir().join(format!(
            "ferrodesk_dual_logo_smart_fit_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();

        let claim_tpl = crate::claims::regenerate_claim_template(&tmp_dir).unwrap();
        let qt_src = resolve_template_path(&ssm_root, "QT").unwrap();
        let qt_tpl = tmp_dir.join("Templete").join("Quotation_Template.xlsx");
        fs::copy(&qt_src, &qt_tpl).unwrap();

        let land_png = make_synthetic_png(1949, 554);
        let sq_png = make_synthetic_png(1024, 1024);
        let land = LogoAsset {
            variant: "landscape",
            bytes: &land_png,
            width: 1949,
            height: 554,
            aspect_ratio: 1949.0 / 554.0,
        };
        let port = LogoAsset {
            variant: "portrait",
            bytes: &sq_png,
            width: 1024,
            height: 1024,
            aspect_ratio: 1.0,
        };

        let fields = CompanySetupFields {
            company_name: "ACME SMART LOGO SDN BHD".to_string(),
            doc_prefix: Some("ACME".to_string()),
            ssm_reg_no: "202601099999".to_string(),
            address_line1: "LOT 10, TECH PARK".to_string(),
            address_line2: "CYBERJAYA".to_string(),
            address_line3: "63000 SELANGOR".to_string(),
            phone: "+60 3-8888 0000".to_string(),
            email: "finance@acme.example".to_string(),
            ..Default::default()
        };

        // 1. Quotation_Template with BOTH logos -> picks landscape on D3:E6
        let qt_res = sync_company_to_template_xlsx_dual(&qt_tpl, &fields, Some(&land), Some(&port))
            .unwrap()
            .expect("QT should detect D3:E6 logo box");
        assert_eq!(qt_res.chosen_variant, "landscape");
        assert_eq!(qt_res.sheets.len(), 1);
        assert_eq!(qt_res.sheets[0].logo_box_ref, "D3:E6");

        // 2. Claim_Form_Template with BOTH logos -> mixed (Summary=landscape, 4 detail tabs=portrait) + Company Setup B3:B8 synced!
        let clm_res = sync_company_to_template_xlsx_dual(&claim_tpl, &fields, Some(&land), Some(&port))
            .unwrap()
            .expect("Claim template should detect 5 logo boxes");
        assert_eq!(clm_res.chosen_variant, "mixed");
        assert_eq!(clm_res.sheets.len(), 5);
        assert_eq!(clm_res.sheets[0].chosen_variant, "landscape");
        assert_eq!(clm_res.sheets[0].logo_box_ref, "A1:B4");
        for s in &clm_res.sheets[1..] {
            assert_eq!(s.chosen_variant, "portrait", "Detail sheet {} should pick square/portrait", s.sheet_name);
            assert_eq!(s.logo_box_ref, "A1:B3");
        }

        // Verify Claim_Form_Template native Excel 365 RichData OOXML validity:
        // metadata.xml + richData/* + media 1 & 2, ZERO floating drawings, vm="1" on Summary, vm="2" on Detail sheets, Company Setup B3:B8
        {
            let mut z = ZipArchive::new(File::open(&claim_tpl).unwrap()).unwrap();
            assert!(z.by_name("xl/media/image1.png").is_ok());
            assert!(z.by_name("xl/media/image2.png").is_ok());
            assert!(z.by_name("xl/metadata.xml").is_ok());
            assert!(z.by_name("xl/richData/richValueRel.xml").is_ok());
            assert!(z.by_name("xl/richData/_rels/richValueRel.xml.rels").is_ok());
            assert!(z.by_name("xl/richData/rdrichvalue.xml").is_ok());
            assert!(z.by_name("xl/richData/rdrichvaluestructure.xml").is_ok());
            assert!(z.by_name("xl/richData/rdRichValueTypes.xml").is_ok());

            let mut rdrv = String::new();
            z.by_name("xl/richData/rdrichvalue.xml").unwrap().read_to_string(&mut rdrv).unwrap();
            assert!(rdrv.contains("Company Logo"), "Alt text should be clean 'Company Logo'");
            assert!(!rdrv.contains("FerroDeskLogoBox"), "Must never leak internal marker in alt text");

            for i in 1..=5 {
                assert!(z.by_name(&format!("xl/drawings/drawing{i}.xml")).is_err(), "No floating drawing on sheet {i}");
                let mut sxml = String::new();
                z.by_name(&format!("xl/worksheets/sheet{i}.xml")).unwrap().read_to_string(&mut sxml).unwrap();
                let expected_vm = if i == 1 { "vm=\"1\"" } else { "vm=\"2\"" };
                assert!(sxml.contains(expected_vm), "Sheet {i} should reference {expected_vm}");
                assert!(sxml.contains("<v>#VALUE!</v>"));
                assert!(!sxml.contains("COMPANY LOGO"), "Placeholder text should be cleared while logo is active");
            }
            let mut ct = String::new();
            z.by_name("[Content_Types].xml").unwrap().read_to_string(&mut ct).unwrap();
            assert!(ct.contains("/xl/metadata.xml"));
            assert!(ct.contains("/xl/richData/richValueRel.xml"));
            assert!(ct.contains("/xl/richData/rdrichvalue.xml"));
            assert!(ct.contains("/xl/richData/rdrichvaluestructure.xml"));
            assert!(ct.contains("/xl/richData/rdRichValueTypes.xml"));

            let mut wb_rels = String::new();
            z.by_name("xl/_rels/workbook.xml.rels").unwrap().read_to_string(&mut wb_rels).unwrap();
            assert!(wb_rels.contains("relationships/sheetMetadata"));
            assert!(wb_rels.contains("relationships/richValueRel"));
            assert!(wb_rels.contains("relationships/rdRichValue\""));
            assert!(wb_rels.contains("relationships/rdRichValueStructure"));
            assert!(wb_rels.contains("relationships/rdRichValueTypes"));

            let mut setup_xml = String::new();
            z.by_name("xl/worksheets/sheet6.xml").unwrap().read_to_string(&mut setup_xml).unwrap();
            assert!(setup_xml.contains("ACME SMART LOGO SDN BHD"));
            assert!(setup_xml.contains("LOT 10, TECH PARK, CYBERJAYA, 63000 SELANGOR"));
            assert!(setup_xml.contains("CLM-ACME-"));
        }

        // 3. Clear logos -> RichData & media removed AND "COMPANY LOGO" placeholder restored!
        let cleared = sync_template_logos_smart(&claim_tpl, None, None).unwrap().unwrap();
        assert_eq!(cleared.chosen_variant, "none");
        {
            let mut z = ZipArchive::new(File::open(&claim_tpl).unwrap()).unwrap();
            assert!(z.by_name("xl/media/image1.png").is_err());
            assert!(z.by_name("xl/metadata.xml").is_err());
            assert!(z.by_name("xl/richData/rdrichvalue.xml").is_err());
            let mut s1 = String::new();
            z.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut s1).unwrap();
            assert!(!s1.contains("vm=\"1\""));
            assert!(s1.contains("COMPANY LOGO"), "Placeholder text must be restored when logos are cleared");
        }

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_upgrade_excel_resaved_renumbered_drawing_rels_to_richdata() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "ferrodesk_excel_renumbered_rel_upgrade_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();

        let claim_tpl = crate::claims::regenerate_claim_template(&tmp_dir).unwrap();

        // Simulate an Excel 365-resaved Wave 2 Claim_Form_Template where Excel renumbered
        // rIdLogoDrawing -> rId1 on all 5 sheets while keeping descr="FerroDeskLogoBox:A1:B4"/"A1:B3"
        // and cleared "COMPANY LOGO" placeholder text.
        let land_jpg = make_synthetic_jpeg(1949, 554);
        let sq_png = make_synthetic_png(1024, 1024);
        {
            let mut orig_entries: Vec<(String, Vec<u8>)> = Vec::new();
            {
                let mut zin = ZipArchive::new(File::open(&claim_tpl).unwrap()).unwrap();
                for i in 0..zin.len() {
                    let mut e = zin.by_index(i).unwrap();
                    let mut buf = Vec::new();
                    e.read_to_end(&mut buf).unwrap();
                    orig_entries.push((e.name().to_string(), buf));
                }
            }
            let f = File::create(&claim_tpl).unwrap();
            let mut zout = ZipWriter::new(f);
            let opts = SimpleFileOptions::default();

            for (name, data) in orig_entries {
                zout.start_file(&name, opts).unwrap();
                if name == "[Content_Types].xml" {
                    let mut ct = String::from_utf8(data).unwrap();
                    ct = ensure_content_type_default(&ct, "jpg", "image/jpeg");
                    ct = ensure_content_type_default(&ct, "png", "image/png");
                    for i in 1..=5 {
                        ct = ensure_content_type_override(
                            &ct,
                            &format!("/xl/drawings/drawing{i}.xml"),
                            "application/vnd.openxmlformats-officedocument.drawing+xml",
                        );
                    }
                    zout.write_all(ct.as_bytes()).unwrap();
                } else if (1..=5).any(|i| name == format!("xl/worksheets/sheet{i}.xml")) {
                    let s = String::from_utf8(data).unwrap();
                    let s = ensure_worksheet_xmlns_r(&s);
                    let s = set_cell_inline_text_preserving_style(&s, "A1", "");
                    let s = s.replace("</worksheet>", "<drawing r:id=\"rId1\"/></worksheet>");
                    zout.write_all(s.as_bytes()).unwrap();
                } else {
                    zout.write_all(&data).unwrap();
                }
            }

            zout.start_file("xl/media/image1.jpg", opts).unwrap();
            zout.write_all(&land_jpg).unwrap();
            zout.start_file("xl/media/image2.png", opts).unwrap();
            zout.write_all(&sq_png).unwrap();

            for i in 1..=5 {
                let box_ref = if i == 1 { "A1:B4" } else { "A1:B3" };
                let media_target = if i == 1 { "image1.jpg" } else { "image2.png" };
                zout.start_file(format!("xl/worksheets/_rels/sheet{i}.xml.rels"), opts).unwrap();
                zout.write_all(
                    format!(
                        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
                         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                         <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing\" Target=\"../drawings/drawing{i}.xml\"/>\
                         </Relationships>"
                    )
                    .as_bytes(),
                )
                .unwrap();

                zout.start_file(format!("xl/drawings/drawing{i}.xml"), opts).unwrap();
                zout.write_all(
                    format!(
                        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
                         <xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" \
                         xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
                         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
                         <xdr:twoCellAnchor><xdr:from><xdr:col>0</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>0</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>\
                         <xdr:to><xdr:col>2</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>4</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>\
                         <xdr:pic><xdr:nvPicPr><xdr:cNvPr id=\"2\" name=\"Company Logo\" descr=\"{LOGO_BOX_DESCR_PREFIX}{box_ref}\"/><xdr:cNvPicPr/></xdr:nvPicPr>\
                         <xdr:blipFill><a:blip r:embed=\"rId1\"/></xdr:blipFill><xdr:spPr/></xdr:pic><xdr:clientData/></xdr:twoCellAnchor></xdr:wsDr>"
                    )
                    .as_bytes(),
                )
                .unwrap();

                zout.start_file(format!("xl/drawings/_rels/drawing{i}.xml.rels"), opts).unwrap();
                zout.write_all(build_logo_drawing_rels_xml_for_target(media_target).as_bytes())
                    .unwrap();
            }
            zout.finish().unwrap();
        }

        // Upgrade Excel-resaved Wave 2 workbook -> Wave 3 native RichData "Place in Cell"
        let land_png = make_synthetic_png(1949, 554);
        let land = LogoAsset {
            variant: "landscape",
            bytes: &land_png,
            width: 1949,
            height: 554,
            aspect_ratio: 1949.0 / 554.0,
        };
        let port = LogoAsset {
            variant: "portrait",
            bytes: &sq_png,
            width: 1024,
            height: 1024,
            aspect_ratio: 1.0,
        };

        let upgraded = sync_template_logos_smart(&claim_tpl, Some(&land), Some(&port))
            .unwrap()
            .expect("Must detect all 5 Excel-renumbered drawing logo boxes!");
        assert_eq!(upgraded.sheets.len(), 5);
        assert_eq!(upgraded.chosen_variant, "mixed");
        assert_eq!(upgraded.sheets[0].logo_box_ref, "A1:B4");
        assert_eq!(upgraded.sheets[0].chosen_variant, "landscape");
        for s in &upgraded.sheets[1..] {
            assert_eq!(s.logo_box_ref, "A1:B3");
            assert_eq!(s.chosen_variant, "portrait");
        }

        {
            let mut z = ZipArchive::new(File::open(&claim_tpl).unwrap()).unwrap();
            assert!(z.by_name("xl/metadata.xml").is_ok());
            assert!(z.by_name("xl/richData/rdrichvalue.xml").is_ok());
            assert!(z.by_name("xl/media/image1.jpg").is_err(), "Old Wave 2 image1.jpg must be removed");
            assert!(z.by_name("xl/media/image1.png").is_ok());
            assert!(z.by_name("xl/media/image2.png").is_ok());
            for i in 1..=5 {
                assert!(z.by_name(&format!("xl/drawings/drawing{i}.xml")).is_err());
                let mut sxml = String::new();
                z.by_name(&format!("xl/worksheets/sheet{i}.xml")).unwrap().read_to_string(&mut sxml).unwrap();
                assert!(!sxml.contains("<drawing "), "Renumbered <drawing r:id=\"rId1\"/> must be stripped on sheet {i}");
                let expected_vm = if i == 1 { "vm=\"1\"" } else { "vm=\"2\"" };
                assert!(sxml.contains(expected_vm), "Sheet {i} must be upgraded to {expected_vm}");

                let mut srels = String::new();
                z.by_name(&format!("xl/worksheets/_rels/sheet{i}.xml.rels")).unwrap().read_to_string(&mut srels).unwrap();
                assert!(!srels.contains("Id=\"rId1\""), "Renumbered drawing rel Id=\"rId1\" must be stripped on sheet {i}");
            }
        }

        // Clear after upgrade -> restores COMPANY LOGO on all 5 sheets cleanly
        let cleared = sync_template_logos_smart(&claim_tpl, None, None).unwrap().unwrap();
        assert_eq!(cleared.sheets.len(), 5);
        assert_eq!(cleared.chosen_variant, "none");
        {
            let mut z = ZipArchive::new(File::open(&claim_tpl).unwrap()).unwrap();
            assert!(z.by_name("xl/metadata.xml").is_err());
            for i in 1..=5 {
                let mut sxml = String::new();
                z.by_name(&format!("xl/worksheets/sheet{i}.xml")).unwrap().read_to_string(&mut sxml).unwrap();
                assert!(sxml.contains("COMPANY LOGO"), "Sheet {i} must restore COMPANY LOGO");
            }
        }

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_all_six_master_templates_auto_place_logo_in_cell() {
        let ssm_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let src_dir = ssm_root.join("Templete");
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp_dir = std::env::temp_dir().join(format!("ferrodesk_all6_logo_{ts}"));
        fs::create_dir_all(&tmp_dir).unwrap();

        let mut wide_png = TRANSPARENT_1X1_PNG.to_vec();
        wide_png[16..20].copy_from_slice(&1949u32.to_be_bytes());
        wide_png[20..24].copy_from_slice(&554u32.to_be_bytes());
        let mut sq_png = TRANSPARENT_1X1_PNG.to_vec();
        sq_png[16..20].copy_from_slice(&1024u32.to_be_bytes());
        sq_png[20..24].copy_from_slice(&1024u32.to_be_bytes());

        let land = LogoAsset {
            variant: "landscape",
            bytes: &wide_png,
            width: 1949,
            height: 554,
            aspect_ratio: 1949.0 / 554.0,
        };
        let port = LogoAsset {
            variant: "portrait",
            bytes: &sq_png,
            width: 1024,
            height: 1024,
            aspect_ratio: 1.0,
        };

        let templates = [
            ("Claim_Form_Template.xlsx", 5, "A1:B4"),
            ("Invoice_Template.xlsx", 1, "D3:E6"),
            ("Local_Order_Template.xlsx", 1, "D3:E6"),
            ("Quotation_Template.xlsx", 1, "D3:E6"),
            ("Service_Order_Itemized_Template.xlsx", 1, "D3:E6"),
            ("Service_Order_Package_Template.xlsx", 1, "D3:E6"),
        ];

        for (fname, expected_sheets, expected_box) in templates {
            let copy_path = tmp_dir.join(fname);
            fs::copy(src_dir.join(fname), &copy_path).unwrap();

            let entry = sync_template_logos_smart(&copy_path, Some(&land), Some(&port))
                .unwrap()
                .unwrap_or_else(|| panic!("{fname} failed logo box detection!"));
            assert_eq!(entry.sheets.len(), expected_sheets, "{fname} sheet count");
            assert_eq!(entry.sheets[0].logo_box_ref, expected_box, "{fname} first box ref");

            let mut z = ZipArchive::new(File::open(&copy_path).unwrap()).unwrap();
            assert!(z.by_name("xl/metadata.xml").is_ok(), "{fname} missing metadata.xml");
            assert!(z.by_name("xl/richData/rdrichvalue.xml").is_ok(), "{fname} missing rdrichvalue.xml");
            assert!(z.by_name("xl/media/image1.png").is_ok(), "{fname} missing image1.png");
            assert!(z.by_name("xl/drawings/drawing1.xml").is_err(), "{fname} must not emit floating drawing");

            let mut s1 = String::new();
            z.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut s1).unwrap();
            assert!(s1.contains("vm=\"1\""), "{fname} sheet1 missing vm=\"1\"");
            assert!(s1.contains("<v>#VALUE!</v>"), "{fname} sheet1 missing RichData sentinel");

            if fname == "Claim_Form_Template.xlsx" {
                for i in 2..=5 {
                    let mut si = String::new();
                    z.by_name(&format!("xl/worksheets/sheet{i}.xml"))
                        .unwrap()
                        .read_to_string(&mut si)
                        .unwrap();
                    assert!(si.contains("vm=\"2\""), "{fname} sheet{i} missing vm=\"2\"");
                }
            }
        }

        // Verify structural fallback when D3 is completely empty (<c r="D3" s="42"/>)
        let inv_empty = tmp_dir.join("Invoice_Empty_D3.xlsx");
        fs::copy(src_dir.join("Invoice_Template.xlsx"), &inv_empty).unwrap();
        let cleared = sync_template_logos_smart(&inv_empty, None, None)
            .unwrap()
            .expect("Clearing empty D3:E6 Invoice should still detect D3:E6 via fallback");
        assert_eq!(cleared.sheets.len(), 1);
        assert_eq!(cleared.sheets[0].logo_box_ref, "D3:E6");
        {
            let mut z = ZipArchive::new(File::open(&inv_empty).unwrap()).unwrap();
            let mut s1 = String::new();
            z.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut s1).unwrap();
            let mut sst_xml = String::new();
            if let Ok(mut e) = z.by_name("xl/sharedStrings.xml") {
                e.read_to_string(&mut sst_xml).unwrap();
            }
            assert!(
                s1.contains("COMPANY LOGO") || sst_xml.contains("COMPANY LOGO"),
                "Cleared D3:E6 must restore COMPANY LOGO (inline or sharedStrings)"
            );
        }

        // Also test when user requested standardization of all 5 business templates in Templete/
        if std::env::var("FERRODESK_STANDARDIZE_LOGO_PLACEHOLDERS").as_deref() == Ok("1") {
            for (fname, _, _) in &templates[1..] {
                let tpl_path = src_dir.join(fname);
                let res = sync_template_logos_smart(&tpl_path, None, None)
                    .unwrap()
                    .unwrap_or_else(|| panic!("Standardize failed on {fname}"));
                assert_eq!(res.chosen_variant, "none");
            }
        }

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
