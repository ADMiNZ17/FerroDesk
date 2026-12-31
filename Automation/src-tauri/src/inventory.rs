//! FerroDesk Warehouse & Stock Inventory Backend.
//!
//! Tracks raw materials, components, finished goods, consumables & spare parts with:
//! - Quantity, Min Reorder Alert, Cost vs Selling Price (integer `sen` math), Bin/Rack & Supplier
//! - Manual Picture Upload (`Database/inventory_images/`) rendered offline as data URLs
//! - Conditional Tracking Flags:
//!     * `is_batch_tracked` (`Batch = true`) -> `batch_number`
//!     * `is_perishable` (`perishable = true`) -> `manufacture_date` & `expired_date` (FEFO 30-day alerts)
//!     * `is_serialized` (`serialized_item = true`) -> `inventory_serials` per-unit `S/N` registry
//! - Immutable `inventory_movements` stock audit ledger (Stock In, Sale Out, Service Use,
//!   LO Restock, Claim Restock, Adjustment, Expired Write-Off) + Filing integration hooks.

use base64::Engine as _;
use chrono::{Datelike, Local, NaiveDate};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

use crate::excel::sanitize_filename;

/* ============================================================================
   Public DTOs
   ============================================================================ */

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct InventorySerialRecord {
    pub id: i64,
    pub item_id: i64,
    pub serial_no: String,
    pub batch_number: Option<String>,
    pub status: String,
    pub linked_document_id: Option<i64>,
    pub in_stock_date: String,
    pub out_date: Option<String>,
    pub notes: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct InventoryMovementRecord {
    pub id: i64,
    pub item_id: i64,
    pub movement_type: String,
    pub qty_delta: f64,
    pub balance_after: f64,
    pub unit_cost_sen: i64,
    pub serial_nos_json: Option<String>,
    pub reference_label: Option<String>,
    pub document_id: Option<i64>,
    pub claim_id: Option<i64>,
    pub notes: Option<String>,
    pub created_at: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct InventoryItemRecord {
    pub id: i64,
    pub sku: String,
    pub name: String,
    pub category: String,
    pub unit: String,
    pub quantity: f64,
    pub min_stock_qty: f64,
    pub cost_price_sen: i64,
    pub sell_price_sen: i64,
    pub image_path: Option<String>,
    pub in_stock_date: String,
    pub bin_location: Option<String>,
    pub supplier_contact_id: Option<i64>,
    pub supplier_name: Option<String>,
    pub is_batch_tracked: bool,
    pub batch_number: Option<String>,
    pub is_perishable: bool,
    pub manufacture_date: Option<String>,
    pub expired_date: Option<String>,
    pub is_serialized: bool,
    pub notes: Option<String>,
    pub is_active: bool,
    // Derived status fields for instant UI rendering
    pub low_stock: bool,
    pub expiry_status: String, // "NONE" | "OK" | "EXPIRING_SOON" | "EXPIRED"
    pub days_until_expiry: Option<i64>,
    pub active_serial_count: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct InventoryItemDetail {
    pub item: InventoryItemRecord,
    pub serials: Vec<InventorySerialRecord>,
    pub movements: Vec<InventoryMovementRecord>,
}

#[derive(Serialize, Clone, Debug)]
pub struct WarehouseSummary {
    pub total_items: usize,
    pub total_units: f64,
    pub total_cost_value_sen: i64,
    pub total_retail_value_sen: i64,
    pub low_stock_count: usize,
    pub expiring_soon_count: usize,
    pub expired_count: usize,
}

#[derive(Deserialize, Clone, Debug)]
pub struct SaveInventoryItemInput {
    pub id: Option<i64>,
    pub sku: Option<String>,
    pub name: String,
    pub category: String,
    pub unit: String,
    pub quantity: f64,
    pub min_stock_qty: f64,
    pub cost_price_sen: i64,
    pub sell_price_sen: i64,
    pub in_stock_date: String,
    pub bin_location: Option<String>,
    pub supplier_contact_id: Option<i64>,
    pub is_batch_tracked: bool,
    pub batch_number: Option<String>,
    pub is_perishable: bool,
    pub manufacture_date: Option<String>,
    pub expired_date: Option<String>,
    pub is_serialized: bool,
    pub initial_serials: Option<Vec<String>>,
    pub image_base64: Option<String>,
    pub image_filename: Option<String>,
    pub remove_image: bool,
    pub notes: Option<String>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct StockMovementInput {
    pub item_id: i64,
    pub movement_type: String,
    pub qty_delta: f64, // positive for in/restock, negative for out/write-off (auto-signed if helpful)
    pub unit_cost_sen: Option<i64>,
    pub serial_nos: Option<Vec<String>>,
    pub reference_label: Option<String>,
    pub record_cogs_cashflow: bool,
    pub notes: Option<String>,
}

/* ============================================================================
   Helpers
   ============================================================================ */

pub fn next_sku(conn: &Connection) -> Result<String, String> {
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
            "SELECT prefix, last_number, zero_pad FROM app_sequences WHERE seq_key = 'SKU'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap_or_else(|_| (format!("SKU-{doc_prefix}-"), 0, 4));

    let effective_prefix = if prefix == "SKU-COMP-" && doc_prefix != "COMP" {
        format!("SKU-{doc_prefix}-")
    } else {
        prefix
    };

    let mut next_num = last_num + 1;
    loop {
        let candidate = format!("{effective_prefix}{:0width$}", next_num, width = zero_pad.max(1) as usize);
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM inventory_items WHERE sku = ?1",
                params![candidate],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists == 0 {
            conn.execute(
                "INSERT INTO app_sequences (seq_key, prefix, last_number, zero_pad)
                 VALUES ('SKU', ?1, ?2, ?3)
                 ON CONFLICT(seq_key) DO UPDATE SET prefix = excluded.prefix, last_number = excluded.last_number",
                params![effective_prefix, next_num, zero_pad],
            )
            .map_err(|e| format!("Failed to update SKU sequence: {e}"))?;
            return Ok(candidate);
        }
        next_num += 1;
    }
}

pub fn compute_expiry_status(is_perishable: bool, expired_date: Option<&str>) -> (String, Option<i64>) {
    if !is_perishable {
        return ("NONE".to_string(), None);
    }
    let Some(exp_str) = expired_date.map(str::trim).filter(|s| !s.is_empty()) else {
        return ("NONE".to_string(), None);
    };
    let Ok(exp) = NaiveDate::parse_from_str(exp_str, "%Y-%m-%d") else {
        return ("NONE".to_string(), None);
    };
    let today = Local::now().date_naive();
    let days = (exp - today).num_days();
    if days < 0 {
        ("EXPIRED".to_string(), Some(days))
    } else if days <= 30 {
        ("EXPIRING_SOON".to_string(), Some(days))
    } else {
        ("OK".to_string(), Some(days))
    }
}

fn save_image_bytes(
    ssm_root: &Path,
    sku: &str,
    filename: &str,
    base64_data: &str,
) -> Result<String, String> {
    let clean_b64 = base64_data
        .split_once(',')
        .map(|(_, rest)| rest)
        .unwrap_or(base64_data)
        .trim();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(clean_b64)
        .map_err(|e| format!("Invalid image base64: {e}"))?;

    let ext = Path::new(filename)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp"))
        .unwrap_or_else(|| "png".to_string());

    let dir = ssm_root.join("Database").join("inventory_images");
    fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create inventory_images folder: {e}"))?;

    let fname = format!("{}.{}", sanitize_filename(sku), ext);
    let dest = dir.join(&fname);
    fs::write(&dest, &bytes)
        .map_err(|e| format!("Failed to save inventory image {}: {e}", dest.display()))?;

    Ok(format!("Database/inventory_images/{fname}"))
}

pub fn get_inventory_image_data_url(ssm_root: &Path, rel_path: &str) -> Result<Option<String>, String> {
    let trimmed = rel_path.trim();
    if trimmed.is_empty() || trimmed.contains("..") {
        return Ok(None);
    }
    let full = ssm_root.join(trimmed);
    if !full.is_file() {
        return Ok(None);
    }
    let bytes = fs::read(&full)
        .map_err(|e| format!("Failed to read inventory image {}: {e}", full.display()))?;
    let mime = match full.extension().and_then(|s| s.to_str()).map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        _ => "image/png",
    };
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(Some(format!("data:{mime};base64,{b64}")))
}

/* ============================================================================
   Queries & Mutations
   ============================================================================ */

fn map_item_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<InventoryItemRecord> {
    let is_batch = r.get::<_, i64>(13)? != 0;
    let is_perishable = r.get::<_, i64>(15)? != 0;
    let expired_date: Option<String> = r.get(17)?;
    let quantity: f64 = r.get(5)?;
    let min_stock_qty: f64 = r.get(6)?;
    let is_serialized = r.get::<_, i64>(18)? != 0;
    let (expiry_status, days_until_expiry) =
        compute_expiry_status(is_perishable, expired_date.as_deref());

    Ok(InventoryItemRecord {
        id: r.get(0)?,
        sku: r.get(1)?,
        name: r.get(2)?,
        category: r.get(3)?,
        unit: r.get(4)?,
        quantity,
        min_stock_qty,
        cost_price_sen: r.get(7)?,
        sell_price_sen: r.get(8)?,
        image_path: r.get(9)?,
        in_stock_date: r.get(10)?,
        bin_location: r.get(11)?,
        supplier_contact_id: r.get(12)?,
        is_batch_tracked: is_batch,
        batch_number: r.get(14)?,
        is_perishable,
        manufacture_date: r.get(16)?,
        expired_date,
        is_serialized,
        notes: r.get(19)?,
        is_active: r.get::<_, i64>(20)? != 0,
        supplier_name: r.get(21)?,
        active_serial_count: r.get(22)?,
        low_stock: quantity <= min_stock_qty && min_stock_qty > 0.0,
        expiry_status,
        days_until_expiry,
    })
}

const ITEM_SELECT_SQL: &str = "SELECT
    i.id, i.sku, i.name, i.category, i.unit, i.quantity, i.min_stock_qty,
    i.cost_price_sen, i.sell_price_sen, i.image_path, i.in_stock_date,
    i.bin_location, i.supplier_contact_id, i.is_batch_tracked, i.batch_number,
    i.is_perishable, i.manufacture_date, i.expired_date, i.is_serialized,
    i.notes, i.is_active,
    c.name AS supplier_name,
    (SELECT COUNT(*) FROM inventory_serials s WHERE s.item_id = i.id AND s.status = 'IN_STOCK') AS active_serial_count
    FROM inventory_items i
    LEFT JOIN contacts c ON c.id = i.supplier_contact_id";

pub fn list_inventory_items(conn: &Connection) -> Result<Vec<InventoryItemRecord>, String> {
    let sql = format!("{ITEM_SELECT_SQL} WHERE i.is_active = 1 ORDER BY i.name ASC, i.id DESC");
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("Failed to prepare inventory list: {e}"))?;
    let rows = stmt
        .query_map([], map_item_row)
        .map_err(|e| format!("Failed to query inventory items: {e}"))?;
    Ok(rows.filter_map(Result::ok).collect())
}

pub fn get_warehouse_summary(conn: &Connection) -> Result<WarehouseSummary, String> {
    let items = list_inventory_items(conn)?;
    let mut summary = WarehouseSummary {
        total_items: items.len(),
        total_units: 0.0,
        total_cost_value_sen: 0,
        total_retail_value_sen: 0,
        low_stock_count: 0,
        expiring_soon_count: 0,
        expired_count: 0,
    };
    for it in items {
        summary.total_units += it.quantity.max(0.0);
        summary.total_cost_value_sen += (it.quantity.max(0.0) * it.cost_price_sen as f64).round() as i64;
        summary.total_retail_value_sen += (it.quantity.max(0.0) * it.sell_price_sen as f64).round() as i64;
        if it.low_stock {
            summary.low_stock_count += 1;
        }
        if it.expiry_status == "EXPIRING_SOON" {
            summary.expiring_soon_count += 1;
        } else if it.expiry_status == "EXPIRED" {
            summary.expired_count += 1;
        }
    }
    Ok(summary)
}

pub fn get_inventory_item_detail(
    conn: &Connection,
    item_id: i64,
) -> Result<InventoryItemDetail, String> {
    let sql = format!("{ITEM_SELECT_SQL} WHERE i.id = ?1");
    let item = conn
        .query_row(&sql, params![item_id], map_item_row)
        .map_err(|e| format!("Inventory item #{item_id} not found: {e}"))?;

    let mut s_stmt = conn
        .prepare(
            "SELECT id, item_id, serial_no, batch_number, status, linked_document_id,
                    in_stock_date, out_date, notes
             FROM inventory_serials
             WHERE item_id = ?1
             ORDER BY CASE status WHEN 'IN_STOCK' THEN 0 ELSE 1 END, id DESC",
        )
        .map_err(|e| format!("Failed to prepare serials query: {e}"))?;
    let serials = s_stmt
        .query_map(params![item_id], |r| {
            Ok(InventorySerialRecord {
                id: r.get(0)?,
                item_id: r.get(1)?,
                serial_no: r.get(2)?,
                batch_number: r.get(3)?,
                status: r.get(4)?,
                linked_document_id: r.get(5)?,
                in_stock_date: r.get(6)?,
                out_date: r.get(7)?,
                notes: r.get(8)?,
            })
        })
        .map_err(|e| format!("Failed to query serials: {e}"))?
        .filter_map(Result::ok)
        .collect();

    let mut m_stmt = conn
        .prepare(
            "SELECT id, item_id, movement_type, qty_delta, balance_after, unit_cost_sen,
                    serial_nos_json, reference_label, document_id, claim_id, notes, created_at
             FROM inventory_movements
             WHERE item_id = ?1
             ORDER BY id DESC LIMIT 100",
        )
        .map_err(|e| format!("Failed to prepare movements query: {e}"))?;
    let movements = m_stmt
        .query_map(params![item_id], |r| {
            Ok(InventoryMovementRecord {
                id: r.get(0)?,
                item_id: r.get(1)?,
                movement_type: r.get(2)?,
                qty_delta: r.get(3)?,
                balance_after: r.get(4)?,
                unit_cost_sen: r.get(5)?,
                serial_nos_json: r.get(6)?,
                reference_label: r.get(7)?,
                document_id: r.get(8)?,
                claim_id: r.get(9)?,
                notes: r.get(10)?,
                created_at: r.get(11)?,
            })
        })
        .map_err(|e| format!("Failed to query movements: {e}"))?
        .filter_map(Result::ok)
        .collect();

    Ok(InventoryItemDetail {
        item,
        serials,
        movements,
    })
}

pub fn save_inventory_item(
    ssm_root: &Path,
    conn: &Connection,
    input: &SaveInventoryItemInput,
) -> Result<InventoryItemDetail, String> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err("Item name is required.".to_string());
    }

    if input.is_batch_tracked
        && input.batch_number.as_deref().map(str::trim).unwrap_or("").is_empty()
    {
        return Err("Batch Number is required when Batch tracking is enabled.".to_string());
    }

    if input.is_perishable {
        if input.manufacture_date.as_deref().map(str::trim).unwrap_or("").is_empty()
            || input.expired_date.as_deref().map(str::trim).unwrap_or("").is_empty()
        {
            return Err("Manufacture Date and Expiry Date are required for perishable items.".to_string());
        }
    }

    let sku = match input.sku.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => s.to_uppercase(),
        None => {
            if let Some(id) = input.id {
                conn.query_row("SELECT sku FROM inventory_items WHERE id = ?1", params![id], |r| r.get(0))
                    .unwrap_or_else(|_| next_sku(conn).unwrap_or_else(|_| "SKU-COMP-0001".to_string()))
            } else {
                next_sku(conn)?
            }
        }
    };

    let clean_serials: Vec<String> = input
        .initial_serials
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    let batch_val = if input.is_batch_tracked {
        input.batch_number.clone()
    } else {
        None
    };
    let mfg_val = if input.is_perishable {
        input.manufacture_date.clone()
    } else {
        None
    };
    let exp_val = if input.is_perishable {
        input.expired_date.clone()
    } else {
        None
    };

    let new_image_path = if let Some(ref b64) = input.image_base64 {
        if !b64.trim().is_empty() {
            Some(save_image_bytes(
                ssm_root,
                &sku,
                input.image_filename.as_deref().unwrap_or("item.png"),
                b64,
            )?)
        } else {
            None
        }
    } else {
        None
    };

    let item_id = if let Some(id) = input.id {
        let existing_img: Option<String> = conn
            .query_row("SELECT image_path FROM inventory_items WHERE id = ?1", params![id], |r| r.get(0))
            .ok()
            .flatten();
        let final_img = if input.remove_image {
            None
        } else {
            new_image_path.or(existing_img)
        };

        conn.execute(
            "UPDATE inventory_items SET
                sku = ?1, name = ?2, category = ?3, unit = ?4, min_stock_qty = ?5,
                cost_price_sen = ?6, sell_price_sen = ?7, image_path = ?8, in_stock_date = ?9,
                bin_location = ?10, supplier_contact_id = ?11, is_batch_tracked = ?12,
                batch_number = ?13, is_perishable = ?14, manufacture_date = ?15,
                expired_date = ?16, is_serialized = ?17, notes = ?18, updated_at = CURRENT_TIMESTAMP
             WHERE id = ?19",
            params![
                sku,
                name,
                input.category.trim(),
                input.unit.trim(),
                input.min_stock_qty.max(0.0),
                input.cost_price_sen.max(0),
                input.sell_price_sen.max(0),
                final_img,
                input.in_stock_date,
                input.bin_location,
                input.supplier_contact_id,
                if input.is_batch_tracked { 1 } else { 0 },
                batch_val,
                if input.is_perishable { 1 } else { 0 },
                mfg_val,
                exp_val,
                if input.is_serialized { 1 } else { 0 },
                input.notes,
                id,
            ],
        )
        .map_err(|e| format!("Failed to update inventory item #{id}: {e}"))?;

        if input.is_serialized && !clean_serials.is_empty() {
            for sn in &clean_serials {
                conn.execute(
                    "INSERT OR IGNORE INTO inventory_serials (item_id, serial_no, batch_number, status, in_stock_date)
                     VALUES (?1, ?2, ?3, 'IN_STOCK', ?4)",
                    params![id, sn, batch_val, input.in_stock_date],
                )
                .map_err(|e| format!("Failed to insert serial {sn}: {e}"))?;
            }
            let active_cnt: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM inventory_serials WHERE item_id = ?1 AND status = 'IN_STOCK'",
                    params![id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            conn.execute(
                "UPDATE inventory_items SET quantity = ?1 WHERE id = ?2",
                params![active_cnt as f64, id],
            )
            .map_err(|e| format!("Failed to sync serialized qty: {e}"))?;
        }

        id
    } else {
        let initial_qty = if input.is_serialized && !clean_serials.is_empty() {
            clean_serials.len() as f64
        } else {
            input.quantity.max(0.0)
        };

        conn.execute(
            "INSERT INTO inventory_items (
                sku, name, category, unit, quantity, min_stock_qty, cost_price_sen,
                sell_price_sen, image_path, in_stock_date, bin_location, supplier_contact_id,
                is_batch_tracked, batch_number, is_perishable, manufacture_date,
                expired_date, is_serialized, notes
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                ?8, ?9, ?10, ?11, ?12,
                ?13, ?14, ?15, ?16,
                ?17, ?18, ?19
             )",
            params![
                sku,
                name,
                input.category.trim(),
                input.unit.trim(),
                initial_qty,
                input.min_stock_qty.max(0.0),
                input.cost_price_sen.max(0),
                input.sell_price_sen.max(0),
                new_image_path,
                input.in_stock_date,
                input.bin_location,
                input.supplier_contact_id,
                if input.is_batch_tracked { 1 } else { 0 },
                batch_val,
                if input.is_perishable { 1 } else { 0 },
                mfg_val,
                exp_val,
                if input.is_serialized { 1 } else { 0 },
                input.notes,
            ],
        )
        .map_err(|e| format!("Failed to create inventory item '{sku}': {e}"))?;

        let new_id = conn.last_insert_rowid();
        if input.is_serialized && !clean_serials.is_empty() {
            for sn in &clean_serials {
                conn.execute(
                    "INSERT OR IGNORE INTO inventory_serials (item_id, serial_no, batch_number, status, in_stock_date)
                     VALUES (?1, ?2, ?3, 'IN_STOCK', ?4)",
                    params![new_id, sn, batch_val, input.in_stock_date],
                )
                .map_err(|e| format!("Failed to insert serial {sn}: {e}"))?;
            }
        }
        if initial_qty > 0.0 {
            let sn_json = if clean_serials.is_empty() {
                None
            } else {
                serde_json::to_string(&clean_serials).ok()
            };
            conn.execute(
                "INSERT INTO inventory_movements (
                    item_id, movement_type, qty_delta, balance_after, unit_cost_sen,
                    serial_nos_json, reference_label, notes
                 ) VALUES (?1, 'STOCK_IN', ?2, ?2, ?3, ?4, 'INITIAL_STOCK', 'Opening warehouse stock entry')",
                params![new_id, initial_qty, input.cost_price_sen.max(0), sn_json],
            )
            .map_err(|e| format!("Failed to log initial stock movement: {e}"))?;
        }
        new_id
    };

    get_inventory_item_detail(conn, item_id)
}

pub fn record_stock_movement(
    conn: &Connection,
    input: &StockMovementInput,
) -> Result<InventoryItemDetail, String> {
    let detail = get_inventory_item_detail(conn, input.item_id)?;
    let item = detail.item;
    let is_in = matches!(
        input.movement_type.as_str(),
        "STOCK_IN" | "LO_RESTOCK" | "CLAIM_RESTOCK"
    );
    let signed_delta = match input.movement_type.as_str() {
        "ADJUSTMENT" => input.qty_delta,
        _ if is_in => input.qty_delta.abs(),
        _ => -input.qty_delta.abs(),
    };

    let today = Local::now().format("%Y-%m-%d").to_string();
    let serials = input.serial_nos.as_deref().unwrap_or(&[]);

    if item.is_serialized && !serials.is_empty() {
        for raw_sn in serials {
            let sn = raw_sn.trim();
            if sn.is_empty() {
                continue;
            }
            if signed_delta > 0.0 {
                conn.execute(
                    "INSERT OR REPLACE INTO inventory_serials (item_id, serial_no, batch_number, status, in_stock_date)
                     VALUES (?1, ?2, ?3, 'IN_STOCK', ?4)",
                    params![item.id, sn, item.batch_number, today],
                )
                .map_err(|e| format!("Failed to add serial {sn}: {e}"))?;
            } else {
                let target_status = match input.movement_type.as_str() {
                    "SALE_OUT" => "SOLD",
                    "SERVICE_USE" => "USED_IN_SERVICE",
                    "EXPIRED_WRITEOFF" => "DEFECTIVE",
                    _ => "SOLD",
                };
                conn.execute(
                    "UPDATE inventory_serials SET status = ?1, out_date = ?2
                     WHERE item_id = ?3 AND serial_no = ?4",
                    params![target_status, today, item.id, sn],
                )
                .map_err(|e| format!("Failed to update serial {sn}: {e}"))?;
            }
        }
    }

    let new_balance = if item.is_serialized && !serials.is_empty() {
        let active_cnt: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM inventory_serials WHERE item_id = ?1 AND status = 'IN_STOCK'",
                params![item.id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        active_cnt as f64
    } else {
        (item.quantity + signed_delta).max(0.0)
    };

    let effective_delta = new_balance - item.quantity;
    let unit_cost = input.unit_cost_sen.unwrap_or(item.cost_price_sen).max(0);
    let sn_json = if serials.is_empty() {
        None
    } else {
        serde_json::to_string(serials).ok()
    };

    conn.execute(
        "UPDATE inventory_items SET quantity = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
        params![new_balance, item.id],
    )
    .map_err(|e| format!("Failed to update inventory quantity: {e}"))?;

    conn.execute(
        "INSERT INTO inventory_movements (
            item_id, movement_type, qty_delta, balance_after, unit_cost_sen,
            serial_nos_json, reference_label, notes
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            item.id,
            input.movement_type,
            effective_delta,
            new_balance,
            unit_cost,
            sn_json,
            input.reference_label,
            input.notes,
        ],
    )
    .map_err(|e| format!("Failed to record inventory movement: {e}"))?;

    if input.record_cogs_cashflow && is_in && effective_delta > 0.0 && unit_cost > 0 {
        let total_sen = (effective_delta * unit_cost as f64).round() as i64;
        let tax_year = Local::now().year() as i64;
        conn.execute(
            "INSERT INTO cashflow_entries (
                entry_date, tax_year, flow_type, tax_category_code, description,
                amount_sen, payment_method, bank_reference, is_reconciled, notes
             ) VALUES (?1, ?2, 'OUTFLOW', 'EXP_COGS', ?3, ?4, 'BANK_TRANSFER', ?5, 1, ?6)",
            params![
                today,
                tax_year,
                format!("Stock Purchase: {} ({} {})", item.name, effective_delta, item.unit),
                total_sen,
                input.reference_label,
                format!("Auto-recorded from Warehouse Stock In ({})", item.sku),
            ],
        )
        .map_err(|e| format!("Failed to record COGS cashflow: {e}"))?;
    }

    get_inventory_item_detail(conn, item.id)
}

pub fn upload_inventory_image(
    ssm_root: &Path,
    conn: &Connection,
    item_id: i64,
    filename: &str,
    base64_data: &str,
) -> Result<InventoryItemRecord, String> {
    let sku: String = conn
        .query_row(
            "SELECT sku FROM inventory_items WHERE id = ?1",
            params![item_id],
            |r| r.get(0),
        )
        .map_err(|e| format!("Inventory item #{item_id} not found: {e}"))?;

    let rel_path = save_image_bytes(ssm_root, &sku, filename, base64_data)?;
    conn.execute(
        "UPDATE inventory_items SET image_path = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
        params![rel_path, item_id],
    )
    .map_err(|e| format!("Failed to save image_path: {e}"))?;

    Ok(get_inventory_item_detail(conn, item_id)?.item)
}

pub fn delete_inventory_item(conn: &Connection, item_id: i64) -> Result<(), String> {
    conn.execute(
        "UPDATE inventory_items SET is_active = 0, updated_at = CURRENT_TIMESTAMP WHERE id = ?1",
        params![item_id],
    )
    .map_err(|e| format!("Failed to archive inventory item #{item_id}: {e}"))?;
    Ok(())
}

/// Hook called by `commands::create_filing` when a line item links to a Warehouse item.
#[allow(dead_code)]
pub fn apply_filing_stock_hook(
    conn: &Connection,
    doc_type: &str,
    doc_id: i64,
    doc_no: &str,
    item_id: i64,
    qty: f64,
    serial_no: Option<&str>,
) -> Result<(), String> {
    if qty <= 0.0 {
        return Ok(());
    }
    let movement_type = match doc_type {
        "INV" => "SALE_OUT",
        "SO_ITEMIZED" | "SO_PACKAGE" => "SERVICE_USE",
        "LO" => "LO_RESTOCK",
        _ => return Ok(()), // QT does not deduct stock until converted to INV/SO
    };

    let detail = get_inventory_item_detail(conn, item_id)?;
    let today = Local::now().format("%Y-%m-%d").to_string();
    let delta = if movement_type == "LO_RESTOCK" { qty } else { -qty };

    if let Some(sn) = serial_no.map(str::trim).filter(|s| !s.is_empty()) {
        if movement_type == "LO_RESTOCK" {
            conn.execute(
                "INSERT OR IGNORE INTO inventory_serials (item_id, serial_no, batch_number, status, linked_document_id, in_stock_date)
                 VALUES (?1, ?2, ?3, 'IN_STOCK', ?4, ?5)",
                params![item_id, sn, detail.item.batch_number, doc_id, today],
            )
            .ok();
        } else {
            let st = if movement_type == "SALE_OUT" { "SOLD" } else { "USED_IN_SERVICE" };
            conn.execute(
                "UPDATE inventory_serials SET status = ?1, linked_document_id = ?2, out_date = ?3
                 WHERE item_id = ?4 AND serial_no = ?5",
                params![st, doc_id, today, item_id, sn],
            )
            .ok();
        }
    }

    let new_balance = (detail.item.quantity + delta).max(0.0);
    conn.execute(
        "UPDATE inventory_items SET quantity = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
        params![new_balance, item_id],
    )
    .map_err(|e| format!("Failed to update stock from filing {doc_no}: {e}"))?;

    let sn_json = serial_no.map(|s| serde_json::json!([s]).to_string());
    conn.execute(
        "INSERT INTO inventory_movements (
            item_id, movement_type, qty_delta, balance_after, unit_cost_sen,
            serial_nos_json, reference_label, document_id, notes
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            item_id,
            movement_type,
            delta,
            new_balance,
            detail.item.cost_price_sen,
            sn_json,
            doc_no,
            doc_id,
            format!("Auto-updated from filing {doc_no}"),
        ],
    )
    .map_err(|e| format!("Failed to log filing stock movement: {e}"))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_database;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_root(tag: &str) -> std::path::PathBuf {
        let ts = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("ferrodesk_inv_{tag}_{ts}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_batch_perishable_and_serialized_validation() {
        let root = make_temp_root("flags");
        let conn = init_database(&root).unwrap();

        // Missing batch_number when is_batch_tracked = true
        let err = save_inventory_item(
            &root,
            &conn,
            &SaveInventoryItemInput {
                id: None,
                sku: None,
                name: "Thermal Paste".into(),
                category: "Consumable".into(),
                unit: "pcs".into(),
                quantity: 5.0,
                min_stock_qty: 2.0,
                cost_price_sen: 1500,
                sell_price_sen: 2500,
                in_stock_date: "2026-12-01".into(),
                bin_location: Some("A-01".into()),
                supplier_contact_id: None,
                is_batch_tracked: true,
                batch_number: None,
                is_perishable: false,
                manufacture_date: None,
                expired_date: None,
                is_serialized: false,
                initial_serials: None,
                image_base64: None,
                image_filename: None,
                remove_image: false,
                notes: None,
            },
        );
        assert!(err.is_err());

        // Perishable expiring soon + batch
        let soon_date = (Local::now().date_naive() + chrono::Duration::days(14))
            .format("%Y-%m-%d")
            .to_string();
        let detail = save_inventory_item(
            &root,
            &conn,
            &SaveInventoryItemInput {
                id: None,
                sku: None,
                name: "Thermal Paste 4g".into(),
                category: "Consumable".into(),
                unit: "tube".into(),
                quantity: 10.0,
                min_stock_qty: 12.0,
                cost_price_sen: 1200,
                sell_price_sen: 2200,
                in_stock_date: "2026-12-01".into(),
                bin_location: Some("B-03".into()),
                supplier_contact_id: None,
                is_batch_tracked: true,
                batch_number: Some("B26-12".into()),
                is_perishable: true,
                manufacture_date: Some("2025-12-01".into()),
                expired_date: Some(soon_date),
                is_serialized: false,
                initial_serials: None,
                image_base64: None,
                image_filename: None,
                remove_image: false,
                notes: None,
            },
        )
        .unwrap();
        assert_eq!(detail.item.expiry_status, "EXPIRING_SOON");
        assert!(detail.item.low_stock);
        assert_eq!(detail.item.batch_number.as_deref(), Some("B26-12"));

        // Serialized item syncs qty to S/N list & movement updates S/N status
        let ser = save_inventory_item(
            &root,
            &conn,
            &SaveInventoryItemInput {
                id: None,
                sku: None,
                name: "Servo Actuator 24V".into(),
                category: "Component".into(),
                unit: "pcs".into(),
                quantity: 0.0,
                min_stock_qty: 1.0,
                cost_price_sen: 45000,
                sell_price_sen: 68000,
                in_stock_date: "2026-12-20".into(),
                bin_location: Some("C-10".into()),
                supplier_contact_id: None,
                is_batch_tracked: true,
                batch_number: Some("SRV-99".into()),
                is_perishable: false,
                manufacture_date: None,
                expired_date: None,
                is_serialized: true,
                initial_serials: Some(vec!["SN-001".into(), "SN-002".into()]),
                image_base64: None,
                image_filename: None,
                remove_image: false,
                notes: None,
            },
        )
        .unwrap();
        assert_eq!(ser.item.quantity, 2.0);
        assert_eq!(ser.item.active_serial_count, 2);

        let after_sale = record_stock_movement(
            &conn,
            &StockMovementInput {
                item_id: ser.item.id,
                movement_type: "SALE_OUT".into(),
                qty_delta: 1.0,
                unit_cost_sen: None,
                serial_nos: Some(vec!["SN-001".into()]),
                reference_label: Some("INV-COMP-0001".into()),
                record_cogs_cashflow: false,
                notes: None,
            },
        )
        .unwrap();
        assert_eq!(after_sale.item.quantity, 1.0);
        assert_eq!(after_sale.item.active_serial_count, 1);

        let _ = fs::remove_dir_all(&root);
    }
}
