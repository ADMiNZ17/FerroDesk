use chrono::NaiveDate;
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

/// Exports an `.xlsx` file to `.pdf` using Microsoft Excel COM automation on Windows.
pub fn export_xlsx_to_pdf(xlsx_path: &Path) -> Result<PathBuf, String> {
    if !xlsx_path.is_file() {
        return Err(format!("XLSX file not found: {}", xlsx_path.display()));
    }
    let pdf_path = xlsx_path.with_extension("pdf");
    let xlsx_arg = xlsx_path.to_string_lossy().replace('\'', "''");
    let pdf_arg = pdf_path.to_string_lossy().replace('\'', "''");

    let script = format!(
        "$ErrorActionPreference='Stop'; \
         $excel=$null; $wb=$null; \
         try {{ \
           $excel=New-Object -ComObject Excel.Application; \
           $excel.Visible=$false; $excel.DisplayAlerts=$false; \
           $wb=$excel.Workbooks.Open('{xlsx_arg}', $null, $true); \
           $wb.ExportAsFixedFormat(0, '{pdf_arg}'); \
         }} finally {{ \
           if($wb){{$wb.Close($false); [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($wb)}}; \
           if($excel){{$excel.Quit(); [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($excel)}}; \
           [GC]::Collect(); [GC]::WaitForPendingFinalizers(); \
         }}"
    );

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
const LOGO_DRAWING_PATH: &str = "xl/drawings/drawing1.xml";
const LOGO_DRAWING_RELS_PATH: &str = "xl/drawings/_rels/drawing1.xml.rels";

fn detect_logo_ext_and_mime(bytes: &[u8]) -> (&'static str, &'static str) {
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        ("jpg", "image/jpeg")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        ("webp", "image/webp")
    } else {
        ("png", "image/png")
    }
}

fn build_logo_drawing_xml() -> &'static str {
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
     <xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" \
     xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
     xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
     <xdr:twoCellAnchor editAs=\"oneCell\">\
     <xdr:from><xdr:col>3</xdr:col><xdr:colOff>114300</xdr:colOff><xdr:row>2</xdr:row><xdr:rowOff>38100</xdr:rowOff></xdr:from>\
     <xdr:to><xdr:col>5</xdr:col><xdr:colOff>-114300</xdr:colOff><xdr:row>6</xdr:row><xdr:rowOff>-38100</xdr:rowOff></xdr:to>\
     <xdr:pic>\
     <xdr:nvPicPr><xdr:cNvPr id=\"2\" name=\"Company Logo\"/><xdr:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></xdr:cNvPicPr></xdr:nvPicPr>\
     <xdr:blipFill><a:blip r:embed=\"rId1\"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill>\
     <xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr>\
     </xdr:pic><xdr:clientData/></xdr:twoCellAnchor></xdr:wsDr>"
}

fn build_logo_drawing_rels_xml(ext: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/image1.{ext}\"/>\
         </Relationships>"
    )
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

/// Atomically embeds or replaces the company logo inside an `.xlsx` ZIP package, preserving all
/// other entries verbatim.
///
/// - If `xl/media/image1.*` already exists (legacy template or previously embedded logo), replaces
///   it safely.
/// - If the template is logo-free (`xl/media/` empty) and contains `xl/worksheets/sheet1.xml`,
///   `xl/worksheets/_rels/sheet1.xml.rels`, and `[Content_Types].xml`, injects a valid ECMA-376
///   drawing anchored at `D3:E6` alongside `xl/media/image1.<ext>`.
/// - Returns `Ok(false)` gracefully on minimal workbooks that lack template sheet relationships.
pub fn replace_template_logo(xlsx_path: &Path, logo_bytes: &[u8]) -> Result<bool, String> {
    if !xlsx_path.is_file() {
        return Err(format!("XLSX file not found: {}", xlsx_path.display()));
    }
    if logo_bytes.is_empty() {
        return Err("Logo bytes cannot be empty.".to_string());
    }

    let (ext, mime) = detect_logo_ext_and_mime(logo_bytes);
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

        let mut existing_image1_path: Option<String> = None;
        let mut has_injected_drawing = false;
        for i in 0..zin.len() {
            if let Ok(entry) = zin.by_index(i) {
                let n = entry.name();
                if n.starts_with("xl/media/image1.") {
                    existing_image1_path = Some(n.to_string());
                }
            }
        }

        let s1_rels_opt = read_opt(&mut zin, "xl/worksheets/_rels/sheet1.xml.rels");
        let s1_xml_opt = read_opt(&mut zin, "xl/worksheets/sheet1.xml");
        let ct_xml_opt = read_opt(&mut zin, "[Content_Types].xml");

        if let Some(ref rels) = s1_rels_opt {
            if rels.contains(LOGO_DRAWING_REL_ID) {
                has_injected_drawing = true;
            }
        }

        // Case 1: Legacy template with existing xl/media/image1.png (not our injected drawing)
        if let Some(ref existing_img) = existing_image1_path {
            if !has_injected_drawing {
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

                    if &name == existing_img {
                        zout.write_all(logo_bytes)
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
                zout.finish()
                    .map_err(|e| format!("Failed to finalize temp XLSX {}: {e}", tmp_path.display()))?;
            } else {
                // Case 2: Updating our previously injected logo drawing (extension may have changed)
                let Some(ct_xml) = ct_xml_opt else {
                    return Ok(false);
                };
                let new_ct = ensure_content_type_default(&ct_xml, ext, mime);
                let new_drawing_rels = build_logo_drawing_rels_xml(ext);
                let target_media = format!("xl/media/image1.{ext}");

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
                    if name.starts_with("xl/media/image1.") {
                        continue;
                    }
                    let options = SimpleFileOptions::default().compression_method(entry.compression());
                    zout.start_file(&name, options)
                        .map_err(|e| format!("Failed to start ZIP entry {name}: {e}"))?;

                    if name == "[Content_Types].xml" {
                        zout.write_all(new_ct.as_bytes())
                            .map_err(|e| format!("Write error on {name}: {e}"))?;
                    } else if name == LOGO_DRAWING_RELS_PATH {
                        zout.write_all(new_drawing_rels.as_bytes())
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

                zout.start_file(&target_media, deflate)
                    .map_err(|e| format!("Failed to add {target_media}: {e}"))?;
                zout.write_all(logo_bytes)
                    .map_err(|e| format!("Failed to write {target_media}: {e}"))?;
                zout.finish()
                    .map_err(|e| format!("Failed to finalize temp XLSX {}: {e}", tmp_path.display()))?;
            }
        } else {
            // Case 3: Clean logo-free template -> inject drawing + media cleanly
            let (Some(s1_xml), Some(s1_rels), Some(ct_xml)) = (s1_xml_opt, s1_rels_opt, ct_xml_opt) else {
                return Ok(false);
            };

            let mut new_s1 = s1_xml;
            if !new_s1.contains(LOGO_DRAWING_REL_ID) {
                let drawing_tag = format!("<drawing r:id=\"{LOGO_DRAWING_REL_ID}\"/>");
                if let Some(ext_pos) = new_s1.rfind("<extLst") {
                    new_s1 = format!("{}{drawing_tag}{}", &new_s1[..ext_pos], &new_s1[ext_pos..]);
                } else if let Some(end_pos) = new_s1.rfind("</worksheet>") {
                    new_s1 = format!("{}{drawing_tag}{}", &new_s1[..end_pos], &new_s1[end_pos..]);
                } else {
                    return Ok(false);
                }
            }

            let mut new_s1_rels = s1_rels;
            if !new_s1_rels.contains(LOGO_DRAWING_REL_ID) {
                let rel_tag = format!(
                    "<Relationship Id=\"{LOGO_DRAWING_REL_ID}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing\" Target=\"../drawings/drawing1.xml\"/>"
                );
                if let Some(end_pos) = new_s1_rels.rfind("</Relationships>") {
                    new_s1_rels = format!("{}{rel_tag}{}", &new_s1_rels[..end_pos], &new_s1_rels[end_pos..]);
                } else {
                    return Ok(false);
                }
            }

            let new_ct = ensure_content_type_override(
                &ensure_content_type_default(&ct_xml, ext, mime),
                "/xl/drawings/drawing1.xml",
                "application/vnd.openxmlformats-officedocument.drawing+xml",
            );
            let target_media = format!("xl/media/image1.{ext}");
            let drawing_xml = build_logo_drawing_xml();
            let drawing_rels_xml = build_logo_drawing_rels_xml(ext);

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
                if name == LOGO_DRAWING_PATH || name == LOGO_DRAWING_RELS_PATH || name.starts_with("xl/media/image1.") {
                    continue;
                }
                let options = SimpleFileOptions::default().compression_method(entry.compression());
                zout.start_file(&name, options)
                    .map_err(|e| format!("Failed to start ZIP entry {name}: {e}"))?;

                match name.as_str() {
                    "[Content_Types].xml" => {
                        zout.write_all(new_ct.as_bytes())
                            .map_err(|e| format!("Write error on {name}: {e}"))?;
                    }
                    "xl/worksheets/sheet1.xml" => {
                        zout.write_all(new_s1.as_bytes())
                            .map_err(|e| format!("Write error on {name}: {e}"))?;
                    }
                    "xl/worksheets/_rels/sheet1.xml.rels" => {
                        zout.write_all(new_s1_rels.as_bytes())
                            .map_err(|e| format!("Write error on {name}: {e}"))?;
                    }
                    _ => {
                        let mut buf = Vec::new();
                        entry
                            .read_to_end(&mut buf)
                            .map_err(|e| format!("Failed to copy ZIP entry {name}: {e}"))?;
                        zout.write_all(&buf)
                            .map_err(|e| format!("Failed to write ZIP entry {name}: {e}"))?;
                    }
                }
            }

            zout.start_file(&target_media, deflate)
                .map_err(|e| format!("Failed to add {target_media}: {e}"))?;
            zout.write_all(logo_bytes)
                .map_err(|e| format!("Failed to write {target_media}: {e}"))?;

            zout.start_file(LOGO_DRAWING_PATH, deflate)
                .map_err(|e| format!("Failed to add {LOGO_DRAWING_PATH}: {e}"))?;
            zout.write_all(drawing_xml.as_bytes())
                .map_err(|e| format!("Failed to write {LOGO_DRAWING_PATH}: {e}"))?;

            zout.start_file(LOGO_DRAWING_RELS_PATH, deflate)
                .map_err(|e| format!("Failed to add {LOGO_DRAWING_RELS_PATH}: {e}"))?;
            zout.write_all(drawing_rels_xml.as_bytes())
                .map_err(|e| format!("Failed to write {LOGO_DRAWING_RELS_PATH}: {e}"))?;

            zout.finish()
                .map_err(|e| format!("Failed to finalize temp XLSX {}: {e}", tmp_path.display()))?;
        }
    }

    atomic_replace_file(&tmp_path, xlsx_path)?;
    Ok(true)
}

/// Removes an embedded company logo from a template `.xlsx`:
/// - On clean templates with our injected `rIdLogoDrawing` (no `xl/richData/`), removes the
///   drawing XML, rels, and `xl/media/image1.*` completely so `xl/media/` returns to empty.
/// - On legacy templates containing `xl/media/image1.png` / `richData`, replaces
///   `xl/media/image1.png` with `TRANSPARENT_1X1_PNG` so drawings remain valid.
/// - On already logo-free templates, returns `Ok(false)` as a safe no-op.
pub fn clear_template_logo(xlsx_path: &Path) -> Result<bool, String> {
    if !xlsx_path.is_file() {
        return Err(format!("XLSX file not found: {}", xlsx_path.display()));
    }

    let tmp_path = unique_atomic_temp_path(xlsx_path);
    let mut should_fallback_transparent = false;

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

        let mut has_image1 = false;
        let mut has_rich_data = false;
        for i in 0..zin.len() {
            if let Ok(entry) = zin.by_index(i) {
                let n = entry.name();
                if n.starts_with("xl/media/image1.") {
                    has_image1 = true;
                }
                if n.starts_with("xl/richData/") || n == "xl/metadata.xml" {
                    has_rich_data = true;
                }
            }
        }

        let s1_rels = read_opt(&mut zin, "xl/worksheets/_rels/sheet1.xml.rels");
        let has_injected = s1_rels
            .as_deref()
            .map(|r| r.contains(LOGO_DRAWING_REL_ID))
            .unwrap_or(false);

        if !has_image1 && !has_injected {
            return Ok(false);
        }

        if has_rich_data || !has_injected {
            should_fallback_transparent = true;
        } else {
            let s1_xml = read_opt(&mut zin, "xl/worksheets/sheet1.xml").unwrap_or_default();
            let ct_xml = read_opt(&mut zin, "[Content_Types].xml").unwrap_or_default();
            let s1_rels_str = s1_rels.unwrap_or_default();

            let new_s1 = remove_xml_element_with(&s1_xml, "<drawing ", LOGO_DRAWING_REL_ID);
            let new_rels = remove_xml_element_with(&s1_rels_str, "<Relationship ", LOGO_DRAWING_REL_ID);
            let new_ct = remove_xml_element_with(&ct_xml, "<Override ", "/xl/drawings/drawing1.xml");

            let dst_file = File::create(&tmp_path)
                .map_err(|e| format!("Failed to create temp XLSX {}: {e}", tmp_path.display()))?;
            let mut zout = ZipWriter::new(dst_file);

            for i in 0..zin.len() {
                let mut entry = zin
                    .by_index(i)
                    .map_err(|e| format!("Failed to read ZIP entry #{i}: {e}"))?;
                let name = entry.name().to_string();
                if name.starts_with("xl/media/image1.")
                    || name == LOGO_DRAWING_PATH
                    || name == LOGO_DRAWING_RELS_PATH
                {
                    continue;
                }
                let options = SimpleFileOptions::default().compression_method(entry.compression());
                zout.start_file(&name, options)
                    .map_err(|e| format!("Failed to start ZIP entry {name}: {e}"))?;

                match name.as_str() {
                    "xl/worksheets/sheet1.xml" => {
                        zout.write_all(new_s1.as_bytes())
                            .map_err(|e| format!("Write error on {name}: {e}"))?;
                    }
                    "xl/worksheets/_rels/sheet1.xml.rels" => {
                        zout.write_all(new_rels.as_bytes())
                            .map_err(|e| format!("Write error on {name}: {e}"))?;
                    }
                    "[Content_Types].xml" => {
                        zout.write_all(new_ct.as_bytes())
                            .map_err(|e| format!("Write error on {name}: {e}"))?;
                    }
                    _ => {
                        let mut buf = Vec::new();
                        entry
                            .read_to_end(&mut buf)
                            .map_err(|e| format!("Failed to copy ZIP entry {name}: {e}"))?;
                        zout.write_all(&buf)
                            .map_err(|e| format!("Failed to write ZIP entry {name}: {e}"))?;
                    }
                }
            }
            zout.finish()
                .map_err(|e| format!("Failed to finalize temp XLSX {}: {e}", tmp_path.display()))?;
        }
    }

    if should_fallback_transparent {
        return replace_template_logo(xlsx_path, TRANSPARENT_1X1_PNG);
    }

    atomic_replace_file(&tmp_path, xlsx_path)?;
    Ok(true)
}

/// Convenience helper that updates the `Company Setup` tab (`sheet2.xml` + cached primary sheet
/// values + banners) and embeds/replaces (when `Some(bytes)`) or clears (when `None`) the company
/// logo cleanly on any FerroDesk or legacy template `.xlsx`.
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

        // 2. Embed PNG logo -> injects xl/media/image1.png + drawing1.xml + sheet1 drawing ref
        assert!(sync_company_to_template_xlsx(&copy_path, &fields, Some(TRANSPARENT_1X1_PNG)).unwrap());
        {
            let mut z = ZipArchive::new(File::open(&copy_path).unwrap()).unwrap();
            let mut img = Vec::new();
            z.by_name("xl/media/image1.png").unwrap().read_to_end(&mut img).unwrap();
            assert_eq!(img.as_slice(), TRANSPARENT_1X1_PNG);
            assert!(z.by_name("xl/drawings/drawing1.xml").is_ok());
            assert!(z.by_name("xl/drawings/_rels/drawing1.xml.rels").is_ok());
            let mut s1 = String::new();
            z.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut s1).unwrap();
            assert!(s1.contains("<drawing r:id=\"rIdLogoDrawing\"/>"));
        }

        // 3. Clear logo -> removes injected media + drawing back to clean empty xl/media/
        assert!(sync_company_to_template_xlsx(&copy_path, &fields, None).unwrap());
        {
            let mut z = ZipArchive::new(File::open(&copy_path).unwrap()).unwrap();
            assert!(z.by_name("xl/media/image1.png").is_err());
            assert!(z.by_name("xl/drawings/drawing1.xml").is_err());
            let mut s1 = String::new();
            z.by_name("xl/worksheets/sheet1.xml").unwrap().read_to_string(&mut s1).unwrap();
            assert!(!s1.contains("rIdLogoDrawing"));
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
}
