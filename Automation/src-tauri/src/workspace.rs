use chrono::Local;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use zip::ZipArchive;

const POINTER_DIR_NAME: &str = "FerroDesk";
const LEGACY_POINTER_DIR_NAME: &str = "ADMNZ_SSM";
const POINTER_FILE_NAME: &str = "workspace.json";

pub const DEFAULT_DB_FILENAME: &str = "workspace.db";
pub const LEGACY_DB_FILENAME: &str = "admnz_ssm.db";

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkspacePointer {
    pub workspace_root: String,
    #[serde(default)]
    pub templates_dir: String,
    #[serde(default)]
    pub ai_framework: String,
    #[serde(default)]
    pub ai_framework_explicit: bool,
    #[serde(default)]
    pub installed_mode: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct BootstrapStatus {
    pub workspace_root: String,
    pub templates_dir: String,
    pub database_path: String,
    pub database_exists: bool,
    pub setup_completed: bool,
    pub has_company_logo: bool,
    pub existing_data_detected: bool,
    pub app_version: String,
    pub active_ai_framework: String,
}

pub fn programdata_pointer_path() -> Option<PathBuf> {
    std::env::var_os("PROGRAMDATA").map(|base| {
        PathBuf::from(base)
            .join(POINTER_DIR_NAME)
            .join(POINTER_FILE_NAME)
    })
}

pub fn localappdata_pointer_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|base| {
        PathBuf::from(base)
            .join(POINTER_DIR_NAME)
            .join(POINTER_FILE_NAME)
    })
}

fn legacy_programdata_pointer_path() -> Option<PathBuf> {
    std::env::var_os("PROGRAMDATA").map(|base| {
        PathBuf::from(base)
            .join(LEGACY_POINTER_DIR_NAME)
            .join(POINTER_FILE_NAME)
    })
}

fn legacy_localappdata_pointer_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|base| {
        PathBuf::from(base)
            .join(LEGACY_POINTER_DIR_NAME)
            .join(POINTER_FILE_NAME)
    })
}

/// Resolves the active SQLite database file inside `<root>/Database/`:
/// - Uses `Database/workspace.db` when it already exists (new normalized default)
/// - Auto-detects existing `Database/admnz_ssm.db` so existing user data is never lost
/// - Defaults to `Database/workspace.db` for brand-new workspaces
pub fn resolve_database_path(root: &Path) -> PathBuf {
    let db_dir = root.join("Database");
    let normalized = db_dir.join(DEFAULT_DB_FILENAME);
    if normalized.is_file() {
        return normalized;
    }
    let legacy = db_dir.join(LEGACY_DB_FILENAME);
    if legacy.is_file() {
        return legacy;
    }
    normalized
}

fn read_pointer_file(path: &Path) -> Option<WorkspacePointer> {
    let raw = fs::read_to_string(path).ok()?;
    let trimmed = raw.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return None;
    }
    let ptr: WorkspacePointer = serde_json::from_str(trimmed).ok()?;
    if ptr.workspace_root.trim().is_empty() {
        return None;
    }
    Some(ptr)
}

fn write_pointer_file(path: &Path, pointer: &WorkspacePointer) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create pointer directory {}: {e}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(pointer)
        .map_err(|e| format!("Failed to serialize workspace pointer: {e}"))?;
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, json).map_err(|e| {
        format!(
            "Failed to write temp workspace pointer {}: {e}",
            tmp_path.display()
        )
    })?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp_path, path)
        .map_err(|e| format!("Failed to finalize workspace pointer {}: {e}", path.display()))
}

/// Persists a `WorkspacePointer` to `%LOCALAPPDATA%\FerroDesk\workspace.json` and
/// best-effort syncs `%PROGRAMDATA%\FerroDesk\workspace.json` when present & writable
/// (falling back to `%PROGRAMDATA%` if `%LOCALAPPDATA%` is unavailable).
pub fn save_workspace_pointer(pointer: &WorkspacePointer) -> Result<PathBuf, String> {
    if pointer.workspace_root.trim().is_empty() {
        return Err("Workspace pointer workspace_root cannot be empty.".to_string());
    }

    let mut primary_written: Option<PathBuf> = None;

    if let Some(la_path) = localappdata_pointer_path() {
        write_pointer_file(&la_path, pointer)?;
        primary_written = Some(la_path);
    }

    if let Some(pd_path) = programdata_pointer_path() {
        if pd_path.exists() || primary_written.is_none() {
            if write_pointer_file(&pd_path, pointer).is_ok() && primary_written.is_none() {
                primary_written = Some(pd_path);
            }
        }
    }

    primary_written.ok_or_else(|| {
        "Unable to locate LOCALAPPDATA or PROGRAMDATA to store FerroDesk workspace pointer."
            .to_string()
    })
}

/// Loads the highest-priority workspace pointer:
/// 1. `%PROGRAMDATA%\FerroDesk\workspace.json`
/// 2. `%LOCALAPPDATA%\FerroDesk\workspace.json`
/// (with read-only migration fallback to legacy `ADMNZ_SSM\workspace.json` if neither exists)
pub fn load_workspace_pointer() -> Option<WorkspacePointer> {
    for candidate in [
        programdata_pointer_path(),
        localappdata_pointer_path(),
        legacy_programdata_pointer_path(),
        legacy_localappdata_pointer_path(),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(ptr) = read_pointer_file(&candidate) {
            return Some(ptr);
        }
    }
    None
}

fn scan_portable_dev_ancestors(starts: &[PathBuf]) -> Option<PathBuf> {
    for start in starts {
        let mut cur: Option<&Path> = Some(start.as_path());
        for _ in 0..8 {
            if let Some(p) = cur {
                if p.join("Templete").is_dir() && p.join("Database").is_dir() {
                    return Some(p.to_path_buf());
                }
                cur = p.parent();
            } else {
                break;
            }
        }
    }
    None
}

fn resolve_ssm_root_with_inputs(
    programdata_ptr: Option<&Path>,
    localappdata_ptr: Option<&Path>,
    scan_starts: &[PathBuf],
    exe_dir: Option<&Path>,
) -> PathBuf {
    // 1. %PROGRAMDATA%\FerroDesk\workspace.json
    if let Some(pd_path) = programdata_ptr {
        if let Some(ptr) = read_pointer_file(pd_path) {
            return PathBuf::from(ptr.workspace_root.trim());
        }
    }

    // 2. %LOCALAPPDATA%\FerroDesk\workspace.json
    if let Some(la_path) = localappdata_ptr {
        if let Some(ptr) = read_pointer_file(la_path) {
            return PathBuf::from(ptr.workspace_root.trim());
        }
    }

    // 3. Portable / dev ancestor scan (folder containing both `Templete/` and `Database/`)
    if let Some(found) = scan_portable_dev_ancestors(scan_starts) {
        return found;
    }

    // 4. Safe default: <AppExeDir>\Workspace (never a hardcoded developer path)
    if let Some(dir) = exe_dir {
        return dir.join("Workspace");
    }

    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("Workspace")
}

/// Priority root resolution:
/// 1. `%PROGRAMDATA%\FerroDesk\workspace.json`
/// 2. `%LOCALAPPDATA%\FerroDesk\workspace.json`
/// 3. Portable/dev ancestor scan (`Templete/` + `Database/` from exe dir or cwd)
/// 4. Safe default `<AppExeDir>\Workspace`
pub fn resolve_ssm_root() -> PathBuf {
    let pd = programdata_pointer_path().filter(|p| p.is_file()).or_else(|| {
        legacy_programdata_pointer_path().filter(|p| p.is_file())
    });
    let la = localappdata_pointer_path().filter(|p| p.is_file()).or_else(|| {
        legacy_localappdata_pointer_path().filter(|p| p.is_file())
    });

    let mut starts = Vec::new();
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));

    if let Some(ref d) = exe_dir {
        starts.push(d.clone());
    }
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }

    resolve_ssm_root_with_inputs(pd.as_deref(), la.as_deref(), &starts, exe_dir.as_deref())
}

/// Compile-time embedded blank master Excel templates (~71 KB total).
/// Guarantees standalone portable executables (`Ferrodesk-temporary.exe`) and any
/// fresh workspace always have all 6/6 master templates available offline without
/// requiring an adjacent NSIS `templates/` directory.
pub const EMBEDDED_MASTER_TEMPLATES: &[(&str, &[u8])] = &[
    (
        "Quotation_Template.xlsx",
        include_bytes!("../../../Templete/Quotation_Template.xlsx"),
    ),
    (
        "Invoice_Template.xlsx",
        include_bytes!("../../../Templete/Invoice_Template.xlsx"),
    ),
    (
        "Local_Order_Template.xlsx",
        include_bytes!("../../../Templete/Local_Order_Template.xlsx"),
    ),
    (
        "Service_Order_Itemized_Template.xlsx",
        include_bytes!("../../../Templete/Service_Order_Itemized_Template.xlsx"),
    ),
    (
        "Service_Order_Package_Template.xlsx",
        include_bytes!("../../../Templete/Service_Order_Package_Template.xlsx"),
    ),
];

fn create_workspace_subfolders(root: &Path) -> Result<(), String> {
    let subdirs = [
        "Database",
        "Database/backups",
        "Database/chat_logs",
        "Database/receipts",
        "Database/branding",
        "Database/claims_archive",
        "Database/inventory_images",
        "Claims",
        "Templete",
        "Quatation",
        "Invoice",
        "Local Order",
        "Service Order",
    ];
    for rel in subdirs {
        let dir = root.join(rel);
        fs::create_dir_all(&dir)
            .map_err(|e| format!("Failed to create workspace folder {}: {e}", dir.display()))?;
    }
    Ok(())
}

/// Ensures standard workspace subfolders exist and seeds missing blank templates
/// from bundled app resources (and compile-time embedded bytes) without overwriting
/// any existing user templates.
pub fn ensure_workspace_dirs(root: &Path) -> Result<(), String> {
    create_workspace_subfolders(root)?;
    let _ = seed_missing_bundled_templates(root);
    Ok(())
}

/// Ensures workspace folders exist and seeds all 6/6 master templates (the 5 embedded
/// QT/INV/LO/SO templates + `Claim_Form_Template.xlsx`) non-destructively.
/// Returns the filenames of any templates that were newly created.
pub fn ensure_all_master_templates(root: &Path) -> Result<Vec<String>, String> {
    create_workspace_subfolders(root)?;
    let mut newly_seeded = seed_missing_bundled_templates(root);

    let claim_path = root.join("Templete").join(crate::claims::CLAIM_TEMPLATE_FILENAME);
    let claim_existed = claim_path.is_file();
    crate::claims::ensure_claim_template_exists(root)?;
    if !claim_existed && claim_path.is_file() {
        newly_seeded.push(crate::claims::CLAIM_TEMPLATE_FILENAME.to_string());
    }

    Ok(newly_seeded)
}

fn seed_missing_bundled_templates(root: &Path) -> Vec<String> {
    let dest_dir = root.join("Templete");
    let _ = fs::create_dir_all(&dest_dir);
    let mut newly_seeded = Vec::new();

    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
    {
        let candidate_sources = [
            exe_dir.join("templates"),
            exe_dir.join("resources").join("templates"),
        ];

        for src_dir in candidate_sources {
            if !src_dir.is_dir() {
                continue;
            }
            if let Ok(entries) = fs::read_dir(&src_dir) {
                for entry in entries.filter_map(Result::ok) {
                    let src_path = entry.path();
                    let is_xlsx = src_path
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case("xlsx"))
                        .unwrap_or(false);
                    if !is_xlsx || !src_path.is_file() {
                        continue;
                    }
                    if let Some(file_name) = src_path.file_name() {
                        let target = dest_dir.join(file_name);
                        if !target.exists() && fs::copy(&src_path, &target).is_ok() {
                            newly_seeded.push(file_name.to_string_lossy().to_string());
                        }
                    }
                }
            }
        }
    }

    // Fallback to compile-time embedded blank master templates for standalone portable EXEs
    for (file_name, bytes) in EMBEDDED_MASTER_TEMPLATES {
        let target = dest_dir.join(file_name);
        if !target.is_file() && fs::write(&target, bytes).is_ok() {
            newly_seeded.push((*file_name).to_string());
        }
    }

    newly_seeded
}

/// Persists the active AI framework into the FerroDesk workspace pointer JSON.
pub fn save_active_ai_framework(framework: &str) -> Result<WorkspacePointer, String> {
    let normalized = framework.trim().to_uppercase();
    if normalized.is_empty() {
        return Err("AI framework identifier cannot be empty.".to_string());
    }

    let root = resolve_ssm_root();
    let mut ptr = load_workspace_pointer().unwrap_or_else(|| WorkspacePointer {
        workspace_root: root.to_string_lossy().to_string(),
        templates_dir: root.join("Templete").to_string_lossy().to_string(),
        ai_framework: String::new(),
        ai_framework_explicit: false,
        installed_mode: false,
    });
    if ptr.workspace_root.trim().is_empty() {
        ptr.workspace_root = root.to_string_lossy().to_string();
    }
    if ptr.templates_dir.trim().is_empty() {
        ptr.templates_dir = PathBuf::from(&ptr.workspace_root)
            .join("Templete")
            .to_string_lossy()
            .to_string();
    }
    ptr.ai_framework = normalized;
    ptr.ai_framework_explicit = true;

    save_workspace_pointer(&ptr)?;
    Ok(ptr)
}

fn inspect_sqlite_bootstrap(root: &Path, db_path: &Path) -> (bool, bool, bool, Option<String>) {
    if !db_path.is_file() {
        return (false, false, false, None);
    }

    let conn = match Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY) {
        Ok(c) => c,
        Err(_) => return (false, false, false, None),
    };

    let contacts_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM contacts", [], |r| r.get(0))
        .unwrap_or(0);
    let docs_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))
        .unwrap_or(0);
    let existing_data = contacts_count > 0 || docs_count > 0;

    let mut has_setup_col = false;
    let mut has_logo_col = false;
    let mut has_pref_fw_col = false;
    if let Ok(mut stmt) = conn.prepare("PRAGMA table_info(company_profile)") {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(1)) {
            for name in rows.filter_map(Result::ok) {
                if name.eq_ignore_ascii_case("setup_completed") {
                    has_setup_col = true;
                } else if name.eq_ignore_ascii_case("logo_path") {
                    has_logo_col = true;
                } else if name.eq_ignore_ascii_case("preferred_ai_framework") {
                    has_pref_fw_col = true;
                }
            }
        }
    }

    let setup_completed = if has_setup_col {
        let flag: i64 = conn
            .query_row(
                "SELECT setup_completed FROM company_profile WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        flag != 0 || existing_data
    } else {
        existing_data
    };

    let has_company_logo = if has_logo_col {
        conn.query_row(
            "SELECT logo_path FROM company_profile WHERE id = 1",
            [],
            |r| r.get::<_, Option<String>>(0),
        )
        .ok()
        .flatten()
        .map(|raw| {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return false;
            }
            let p = Path::new(trimmed);
            p.is_file() || root.join(p).is_file()
        })
        .unwrap_or(false)
    } else {
        false
    };

    let preferred_fw = if has_pref_fw_col {
        conn.query_row(
            "SELECT preferred_ai_framework FROM company_profile WHERE id = 1",
            [],
            |r| r.get::<_, Option<String>>(0),
        )
        .ok()
        .flatten()
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty() && s != "AUTO")
    } else {
        None
    };

    let db_framework = preferred_fw.or_else(|| {
        conn.query_row(
            "SELECT active_engine FROM ai_settings WHERE id = 1",
            [],
            |r| r.get::<_, String>(0),
        )
        .ok()
        .and_then(|engine| match engine.trim().to_uppercase().as_str() {
            "CLOUD_API" | "CLOUD_ONLY" => Some("CLOUD_ONLY".to_string()),
            "CUDA_NVIDIA" | "CUDA" => Some("CUDA_NVIDIA".to_string()),
            "OPENVINO_INTEL" | "OPENVINO" => Some("OPENVINO_INTEL".to_string()),
            "LEMONADE_AMD" | "LEMONADE" => Some("LEMONADE_AMD".to_string()),
            // Slot routing defaults like IGPU_780M / NPU_XDNA1 are hardware-agnostic
            // and must not override hardware auto-detection in dual-framework builds.
            _ => None,
        })
    });

    (setup_completed, has_company_logo, existing_data, db_framework)
}

/// Maps compiled Cargo AI feature flags (`ai-cuda`, `ai-lemonade`, `ai-openvino`)
/// to canonical framework IDs, honors explicit user selections when compiled,
/// and upgrades legacy non-explicit `LEMONADE_AMD` defaults to `CUDA_NVIDIA`
/// on NVIDIA machines where AMD Lemonade CLI is not installed.
pub fn resolve_effective_ai_framework_with_runtimes(
    persisted: Option<&str>,
    enabled_features: &[String],
    hw_recommended: Option<&str>,
    detected_runtimes: &[String],
    explicit_user_choice: bool,
) -> String {
    let mut compiled: Vec<&'static str> = Vec::new();
    for feat in enabled_features {
        match feat.trim().to_lowercase().as_str() {
            "ai-cuda" => {
                if !compiled.contains(&"CUDA_NVIDIA") {
                    compiled.push("CUDA_NVIDIA");
                }
            }
            "ai-lemonade" => {
                if !compiled.contains(&"LEMONADE_AMD") {
                    compiled.push("LEMONADE_AMD");
                }
            }
            "ai-openvino" => {
                if !compiled.contains(&"OPENVINO_INTEL") {
                    compiled.push("OPENVINO_INTEL");
                }
            }
            _ => {}
        }
    }

    let hw_norm = hw_recommended
        .map(|hw| crate::ai_backends::normalize_framework_id(hw))
        .filter(|s| !s.is_empty());

    if let Some(raw) = persisted {
        let trimmed = raw.trim();
        if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("AUTO") {
            let norm = crate::ai_backends::normalize_framework_id(trimmed);
            if norm == "CLOUD_ONLY" || compiled.contains(&norm.as_str()) {
                let has_lemonade_cli = detected_runtimes
                    .iter()
                    .any(|r| r.eq_ignore_ascii_case("lemonade"));
                let is_stale_v010_lemonade_on_nvidia = !explicit_user_choice
                    && norm == "LEMONADE_AMD"
                    && hw_norm.as_deref() == Some("CUDA_NVIDIA")
                    && compiled.contains(&"CUDA_NVIDIA")
                    && !has_lemonade_cli;
                if is_stale_v010_lemonade_on_nvidia {
                    return "CUDA_NVIDIA".to_string();
                }
                return norm;
            }
        }
    }

    if let Some(norm) = hw_norm {
        if norm == "CLOUD_ONLY" || compiled.contains(&norm.as_str()) {
            return norm;
        }
    }

    // Prefer deterministic compiled local framework order when no hardware hint applies
    for preferred in ["CUDA_NVIDIA", "LEMONADE_AMD", "OPENVINO_INTEL"] {
        if compiled.contains(&preferred) {
            return preferred.to_string();
        }
    }

    "CLOUD_ONLY".to_string()
}

/// Convenience wrapper for compiled-feature framework resolution assuming explicit persisted values.
#[allow(dead_code)]
pub fn resolve_effective_ai_framework(
    persisted: Option<&str>,
    enabled_features: &[String],
    hw_recommended: Option<&str>,
) -> String {
    resolve_effective_ai_framework_with_runtimes(
        persisted,
        enabled_features,
        hw_recommended,
        &[],
        true,
    )
}

fn cached_hardware_framework_context() -> &'static (String, Vec<String>) {
    static CACHED_HW_CTX: OnceLock<(String, Vec<String>)> = OnceLock::new();
    CACHED_HW_CTX.get_or_init(|| {
        let report = crate::hardware::detect_system_hardware();
        (report.recommended_framework, report.detected_runtimes)
    })
}

pub fn build_bootstrap_status(root: &Path, pointer: Option<&WorkspacePointer>) -> BootstrapStatus {
    let templates_dir = pointer
        .and_then(|p| {
            let t = p.templates_dir.trim();
            if t.is_empty() {
                None
            } else {
                Some(PathBuf::from(t))
            }
        })
        .unwrap_or_else(|| root.join("Templete"));

    let db_path = resolve_database_path(root);
    let database_exists = db_path.is_file();

    let (setup_completed, has_company_logo, existing_data_detected, db_framework) =
        inspect_sqlite_bootstrap(root, &db_path);

    let pointer_fw = pointer
        .map(|p| p.ai_framework.trim().to_string())
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("AUTO"));
    let pointer_explicit = pointer.map(|p| p.ai_framework_explicit).unwrap_or(false);
    let db_explicit = db_framework.is_some();

    let (persisted_framework, explicit_user_choice) = match pointer_fw {
        Some(pfw) => (Some(pfw), pointer_explicit || db_explicit),
        None => (db_framework, db_explicit),
    };

    let enabled_features = crate::ai_backends::enabled_features();
    let (hw_rec, detected_runtimes): (Option<&str>, &[String]) = if enabled_features.len() > 1 {
        let (rec, runtimes) = cached_hardware_framework_context();
        (Some(rec.as_str()), runtimes.as_slice())
    } else {
        (None, &[])
    };

    let active_ai_framework = resolve_effective_ai_framework_with_runtimes(
        persisted_framework.as_deref(),
        &enabled_features,
        hw_rec,
        detected_runtimes,
        explicit_user_choice,
    );

    BootstrapStatus {
        workspace_root: root.to_string_lossy().to_string(),
        templates_dir: templates_dir.to_string_lossy().to_string(),
        database_path: db_path.to_string_lossy().to_string(),
        database_exists,
        setup_completed,
        has_company_logo,
        existing_data_detected,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        active_ai_framework,
    }
}

pub fn get_bootstrap_status() -> Result<BootstrapStatus, String> {
    let root = resolve_ssm_root();
    let pointer = load_workspace_pointer();
    Ok(build_bootstrap_status(&root, pointer.as_ref()))
}

/// Switches and persists the active AI framework (validated against compiled features),
/// syncs `company_profile.preferred_ai_framework` if the workspace DB exists, and returns
/// the refreshed `BootstrapStatus`.
pub fn set_active_ai_framework(framework: String) -> Result<BootstrapStatus, String> {
    let canonical = crate::ai_backends::normalize_framework_id(&framework);
    let compiled = crate::ai_backends::compiled_frameworks();
    if !compiled.contains(&canonical.as_str()) {
        return Err(format!(
            "AI framework '{canonical}' is not enabled in this FerroDesk build (compiled: {}).",
            compiled.join(", ")
        ));
    }

    save_active_ai_framework(&canonical)?;

    let root = resolve_ssm_root();
    let db_path = resolve_database_path(&root);
    if db_path.is_file() {
        if let Ok(conn) = Connection::open(&db_path) {
            let _ = conn.execute(
                "UPDATE company_profile SET preferred_ai_framework = ?1 WHERE id = 1",
                rusqlite::params![canonical],
            );
        }
    }

    get_bootstrap_status()
}

/// Switches the active workspace directory, writes `%LOCALAPPDATA%\FerroDesk\workspace.json`,
/// syncs `%PROGRAMDATA%\FerroDesk\workspace.json` if writable, and ensures workspace folders exist.
pub fn set_workspace_root(path: String) -> Result<BootstrapStatus, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Workspace path cannot be empty.".to_string());
    }

    let root = PathBuf::from(trimmed);
    ensure_workspace_dirs(&root)?;

    let existing_ptr = load_workspace_pointer();
    let enabled_features = crate::ai_backends::enabled_features();
    let (hw_rec, detected_runtimes): (Option<&str>, &[String]) = if enabled_features.len() > 1 {
        let (rec, runtimes) = cached_hardware_framework_context();
        (Some(rec.as_str()), runtimes.as_slice())
    } else {
        (None, &[])
    };
    let explicit = existing_ptr
        .as_ref()
        .map(|p| p.ai_framework_explicit)
        .unwrap_or(false);
    let default_fw = resolve_effective_ai_framework_with_runtimes(
        existing_ptr.as_ref().map(|p| p.ai_framework.as_str()),
        &enabled_features,
        hw_rec,
        detected_runtimes,
        explicit,
    );
    let ptr = WorkspacePointer {
        workspace_root: root.to_string_lossy().to_string(),
        templates_dir: root.join("Templete").to_string_lossy().to_string(),
        ai_framework: default_fw,
        ai_framework_explicit: explicit,
        installed_mode: existing_ptr.as_ref().map(|p| p.installed_mode).unwrap_or(false),
    };

    save_workspace_pointer(&ptr)?;
    Ok(build_bootstrap_status(&root, Some(&ptr)))
}

fn verify_sqlite_integrity(db_path: &Path) -> Result<(), String> {
    if !db_path.is_file() {
        return Err(format!("SQLite file not found: {}", db_path.display()));
    }

    // Check SQLite magic header ("SQLite format 3\0") before opening
    let header = fs::read(db_path)
        .map_err(|e| format!("Failed to read {}: {e}", db_path.display()))?;
    if header.len() < 16 || &header[..16] != b"SQLite format 3\0" {
        return Err(format!(
            "File {} is not a valid SQLite 3 database.",
            db_path.display()
        ));
    }

    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("Failed to open SQLite database {}: {e}", db_path.display()))?;

    let integrity: String = conn
        .query_row("PRAGMA integrity_check;", [], |r| r.get(0))
        .map_err(|e| format!("SQLite integrity_check failed: {e}"))?;
    if !integrity.eq_ignore_ascii_case("ok") {
        return Err(format!("SQLite integrity check reported errors: {integrity}"));
    }

    let has_core_table: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('company_profile', 'documents', 'contacts')",
            [],
            |r| r.get(0),
        )
        .map_err(|e| format!("Failed to inspect schema in {}: {e}", db_path.display()))?;
    if has_core_table == 0 {
        return Err(
            "Selected SQLite file does not contain FerroDesk tables (company_profile/documents/contacts)."
                .to_string(),
        );
    }

    Ok(())
}

fn backup_existing_db(target_root: &Path) -> Result<(), String> {
    let live_db = resolve_database_path(target_root);
    if !live_db.is_file() {
        return Ok(());
    }
    let backup_dir = target_root.join("Database").join("backups");
    fs::create_dir_all(&backup_dir)
        .map_err(|e| format!("Failed to create backups folder: {e}"))?;
    let ts = Local::now().format("%Y%m%d_%H%M%S");
    let backup_path = backup_dir.join(format!("pre_restore_{ts}.db"));
    fs::copy(&live_db, &backup_path)
        .map_err(|e| format!("Failed to back up existing database before restore: {e}"))?;
    Ok(())
}

fn remove_wal_sidecars(db_dir: &Path) {
    for fname in [
        "workspace.db-wal",
        "workspace.db-shm",
        "admnz_ssm.db-wal",
        "admnz_ssm.db-shm",
    ] {
        let _ = fs::remove_file(db_dir.join(fname));
    }
}

fn is_wal_sidecar_name(name: &str) -> bool {
    name.eq_ignore_ascii_case("workspace.db-wal")
        || name.eq_ignore_ascii_case("workspace.db-shm")
        || name.eq_ignore_ascii_case("admnz_ssm.db-wal")
        || name.eq_ignore_ascii_case("admnz_ssm.db-shm")
        || name.starts_with("_restore_staging_")
}

fn copy_dir_recursive(src: &Path, dst: &Path, skip_wal_sidecars: bool) -> Result<(), String> {
    if !src.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(dst)
        .map_err(|e| format!("Failed to create directory {}: {e}", dst.display()))?;
    let entries = fs::read_dir(src)
        .map_err(|e| format!("Failed to read directory {}: {e}", src.display()))?;

    for entry in entries.filter_map(Result::ok) {
        let src_path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();

        if skip_wal_sidecars && is_wal_sidecar_name(&name_str) {
            continue;
        }

        let dst_path = dst.join(&name);
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path, skip_wal_sidecars)?;
        } else if src_path.is_file() {
            fs::copy(&src_path, &dst_path).map_err(|e| {
                format!(
                    "Failed to copy {} -> {}: {e}",
                    src_path.display(),
                    dst_path.display()
                )
            })?;
        }
    }
    Ok(())
}

fn extract_zip_safely(zip_path: &Path, dest_dir: &Path) -> Result<(), String> {
    let file = File::open(zip_path)
        .map_err(|e| format!("Failed to open backup ZIP {}: {e}", zip_path.display()))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| format!("Invalid ZIP archive {}: {e}", zip_path.display()))?;

    fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Failed to create staging directory: {e}"))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Failed reading ZIP entry #{i}: {e}"))?;
        let rel_path = match entry.enclosed_name() {
            Some(p) => p.to_path_buf(),
            None => {
                return Err(format!(
                    "Rejected unsafe path traversal entry '{}' inside ZIP backup.",
                    entry.name()
                ));
            }
        };

        let out_path = dest_dir.join(&rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)
                .map_err(|e| format!("Failed to create dir {}: {e}", out_path.display()))?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create parent dir {}: {e}", parent.display()))?;
            }
            let mut out_file = File::create(&out_path).map_err(|e| {
                format!("Failed to create extracted file {}: {e}", out_path.display())
            })?;
            io::copy(&mut entry, &mut out_file)
                .map_err(|e| format!("Failed to extract {}: {e}", out_path.display()))?;
        }
    }
    Ok(())
}

fn find_db_in_dir(dir: &Path) -> Option<PathBuf> {
    for rel in [
        Path::new("Database").join(DEFAULT_DB_FILENAME),
        Path::new("Database").join(LEGACY_DB_FILENAME),
        PathBuf::from(DEFAULT_DB_FILENAME),
        PathBuf::from(LEGACY_DB_FILENAME),
    ] {
        let candidate = dir.join(&rel);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn locate_extracted_workspace_root(staging_dir: &Path) -> Option<(PathBuf, PathBuf)> {
    if let Some(db) = find_db_in_dir(staging_dir) {
        return Some((staging_dir.to_path_buf(), db));
    }

    // One-level nested folder: <staging>/<folder>/Database/(workspace|admnz_ssm).db
    if let Ok(entries) = fs::read_dir(staging_dir) {
        for entry in entries.filter_map(Result::ok) {
            let p = entry.path();
            if p.is_dir() {
                if let Some(db) = find_db_in_dir(&p) {
                    return Some((p, db));
                }
            }
        }
    }

    None
}

const WORKSPACE_BACKUP_FOLDERS: &[&str] = &[
    "Database",
    "Templete",
    "Quatation",
    "Quotations",
    "Invoice",
    "Local Order",
    "Service Order",
];

fn restore_workspace_into_target(source: &Path, target_root: &Path) -> Result<String, String> {
    if !source.exists() {
        return Err(format!("Restore source does not exist: {}", source.display()));
    }

    ensure_workspace_dirs(target_root)?;
    let target_db_dir = target_root.join("Database");
    let target_db_path = resolve_database_path(target_root);

    let restored_kind = if source.is_file() {
        let ext = source
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        if ext == "zip" {
            let ts = Local::now().format("%Y%m%d_%H%M%S");
            let staging_dir = target_db_dir
                .join("backups")
                .join(format!("_restore_staging_{ts}"));

            let result = (|| -> Result<(), String> {
                extract_zip_safely(source, &staging_dir)?;
                let (extracted_root, extracted_db) = locate_extracted_workspace_root(&staging_dir)
                    .ok_or_else(|| {
                        "ZIP backup does not contain Database/workspace.db or Database/admnz_ssm.db."
                            .to_string()
                    })?;

                verify_sqlite_integrity(&extracted_db)?;
                backup_existing_db(target_root)?;
                remove_wal_sidecars(&target_db_dir);

                if extracted_root.join("Database").is_dir() {
                    // Clear existing DB files before copying backup's Database/ so active DB matches restored file
                    let _ = fs::remove_file(target_db_dir.join(DEFAULT_DB_FILENAME));
                    let _ = fs::remove_file(target_db_dir.join(LEGACY_DB_FILENAME));
                    for folder in WORKSPACE_BACKUP_FOLDERS {
                        let src_sub = extracted_root.join(folder);
                        if src_sub.is_dir() {
                            copy_dir_recursive(&src_sub, &target_root.join(folder), true)?;
                        }
                    }
                } else {
                    fs::copy(&extracted_db, &target_db_path)
                        .map_err(|e| format!("Failed to copy restored database: {e}"))?;
                }
                Ok(())
            })();

            let _ = fs::remove_dir_all(&staging_dir);
            result?;
            "ZIP backup"
        } else {
            // Direct SQLite .db file restore
            verify_sqlite_integrity(source)?;
            if fs::canonicalize(source).ok() != fs::canonicalize(&target_db_path).ok() {
                backup_existing_db(target_root)?;
                remove_wal_sidecars(&target_db_dir);
                fs::copy(source, &target_db_path)
                    .map_err(|e| format!("Failed to copy SQLite file into workspace: {e}"))?;
            }
            "SQLite database file"
        }
    } else if source.is_dir() {
        // Existing workspace folder restore (supports both workspace.db and legacy admnz_ssm.db)
        let source_db = find_db_in_dir(source).ok_or_else(|| {
            format!(
                "Selected folder {} does not contain Database\\workspace.db or Database\\admnz_ssm.db.",
                source.display()
            )
        })?;

        verify_sqlite_integrity(&source_db)?;

        let same_root = fs::canonicalize(source).ok() == fs::canonicalize(target_root).ok();
        if !same_root {
            backup_existing_db(target_root)?;
            remove_wal_sidecars(&target_db_dir);

            if source.join("Database").is_dir() {
                let _ = fs::remove_file(target_db_dir.join(DEFAULT_DB_FILENAME));
                let _ = fs::remove_file(target_db_dir.join(LEGACY_DB_FILENAME));
                for folder in WORKSPACE_BACKUP_FOLDERS {
                    let src_sub = source.join(folder);
                    if src_sub.is_dir() {
                        copy_dir_recursive(&src_sub, &target_root.join(folder), true)?;
                    }
                }
            } else {
                fs::copy(&source_db, &target_db_path)
                    .map_err(|e| format!("Failed to copy database from folder: {e}"))?;
            }
        }
        "workspace directory"
    } else {
        return Err("Unsupported restore source path.".to_string());
    };

    // Re-verify restored active database and run idempotent migrations
    let final_db_path = resolve_database_path(target_root);
    verify_sqlite_integrity(&final_db_path)?;
    let _ = crate::db::init_database(target_root)?;

    Ok(format!(
        "Restored {restored_kind} from {} into {}",
        source.display(),
        final_db_path.display()
    ))
}

/// Restores an existing `.db` file, workspace directory, or `.zip` backup created by
/// `Uninstall.exe` into the specified destination workspace root.
pub fn restore_existing_workspace_to(source_path: &str, dest_root: &Path) -> Result<String, String> {
    let trimmed = source_path.trim();
    if trimmed.is_empty() {
        return Err("Restore source path cannot be empty.".to_string());
    }
    restore_workspace_into_target(Path::new(trimmed), dest_root)
}

/// Restores an existing `workspace.db` / `admnz_ssm.db`, workspace folder, or `.zip` backup
/// into the active workspace and returns the refreshed `BootstrapStatus`.
pub fn restore_existing_workspace(source_path: String) -> Result<BootstrapStatus, String> {
    let root = resolve_ssm_root();
    let _ = restore_existing_workspace_to(&source_path, &root)?;
    get_bootstrap_status()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn make_temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ferrodesk_ws_test_{}_{}",
            label,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp test dir");
        dir
    }

    #[test]
    fn test_root_resolution_priority_order() {
        let tmp = make_temp_dir("priority");
        let pd_file = tmp.join("programdata_ws.json");
        let la_file = tmp.join("localappdata_ws.json");
        let dev_root = tmp.join("dev_ws");
        let exe_dir = tmp.join("bin");

        fs::create_dir_all(dev_root.join("Templete")).unwrap();
        fs::create_dir_all(dev_root.join("Database")).unwrap();
        fs::create_dir_all(&exe_dir).unwrap();

        let pd_ptr = WorkspacePointer {
            workspace_root: tmp.join("PD_WS").to_string_lossy().to_string(),
            templates_dir: tmp.join("PD_WS").join("Templete").to_string_lossy().to_string(),
            ai_framework: "CUDA_NVIDIA".to_string(),
            ai_framework_explicit: true,
            installed_mode: true,
        };
        let la_ptr = WorkspacePointer {
            workspace_root: tmp.join("LA_WS").to_string_lossy().to_string(),
            templates_dir: tmp.join("LA_WS").join("Templete").to_string_lossy().to_string(),
            ai_framework: "OPENVINO_INTEL".to_string(),
            ai_framework_explicit: true,
            installed_mode: false,
        };
        write_pointer_file(&pd_file, &pd_ptr).unwrap();
        write_pointer_file(&la_file, &la_ptr).unwrap();

        // 1. ProgramData wins over LocalAppData & dev scan
        let r1 = resolve_ssm_root_with_inputs(
            Some(&pd_file),
            Some(&la_file),
            &[dev_root.clone()],
            Some(&exe_dir),
        );
        assert_eq!(r1, PathBuf::from(&pd_ptr.workspace_root));

        // 2. LocalAppData wins when ProgramData missing
        let r2 = resolve_ssm_root_with_inputs(
            None,
            Some(&la_file),
            &[dev_root.clone()],
            Some(&exe_dir),
        );
        assert_eq!(r2, PathBuf::from(&la_ptr.workspace_root));

        // 3. Portable/dev ancestor scan wins when both pointers missing
        let nested = dev_root.join("Automation").join("src-tauri");
        fs::create_dir_all(&nested).unwrap();
        let r3 = resolve_ssm_root_with_inputs(None, None, &[nested], Some(&exe_dir));
        assert_eq!(r3, dev_root);

        // 4. Safe <AppExeDir>\Workspace fallback when nothing matches
        let r4 = resolve_ssm_root_with_inputs(None, None, &[exe_dir.clone()], Some(&exe_dir));
        assert_eq!(r4, exe_dir.join("Workspace"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_bootstrap_status_and_restore_from_db_dir_and_zip() {
        let tmp = make_temp_dir("restore");
        let src_ws = tmp.join("source_ws");
        ensure_workspace_dirs(&src_ws).unwrap();

        // Initialize fresh DB (workspace.db) and seed demo data so existing_data_detected = true
        {
            let conn = crate::db::init_database(&src_ws).unwrap();
            let fresh_status = build_bootstrap_status(&src_ws, None);
            assert!(fresh_status.database_exists);
            assert!(fresh_status.database_path.ends_with("workspace.db"));
            assert!(!fresh_status.existing_data_detected);
            assert!(!fresh_status.setup_completed);
            assert!(!fresh_status.has_company_logo);
            assert_eq!(fresh_status.app_version, "1.3.2");

            crate::db::seed_demo_sample_data(&conn).unwrap();
        }

        // Re-init marks populated DB as setup_completed = 1
        {
            let _conn = crate::db::init_database(&src_ws).unwrap();
        }
        let populated = build_bootstrap_status(&src_ws, None);
        assert!(populated.existing_data_detected);
        assert!(populated.setup_completed);

        // 1. Restore from raw .db file
        let target_db_ws = tmp.join("target_from_db");
        let src_db = src_ws.join("Database").join(DEFAULT_DB_FILENAME);
        let msg1 = restore_existing_workspace_to(src_db.to_str().unwrap(), &target_db_ws).unwrap();
        assert!(msg1.contains("SQLite database file"));
        let st1 = build_bootstrap_status(&target_db_ws, None);
        assert!(st1.database_exists && st1.existing_data_detected && st1.setup_completed);

        // 2. Restore from workspace folder
        let target_dir_ws = tmp.join("target_from_dir");
        let msg2 = restore_existing_workspace_to(src_ws.to_str().unwrap(), &target_dir_ws).unwrap();
        assert!(msg2.contains("workspace directory"));
        let st2 = build_bootstrap_status(&target_dir_ws, None);
        assert!(st2.database_exists && st2.existing_data_detected);

        // 3. Restore from FerroDesk ZIP archive (workspace.db)
        let zip_path = tmp.join("FerroDesk_Backup_test.zip");
        {
            let zf = File::create(&zip_path).unwrap();
            let mut zw = ZipWriter::new(zf);
            let opts = SimpleFileOptions::default();
            zw.start_file("Database/workspace.db", opts).unwrap();
            let bytes = fs::read(&src_db).unwrap();
            zw.write_all(&bytes).unwrap();
            zw.finish().unwrap();
        }
        let target_zip_ws = tmp.join("target_from_zip");
        let msg3 = restore_existing_workspace_to(zip_path.to_str().unwrap(), &target_zip_ws).unwrap();
        assert!(msg3.contains("ZIP backup"));
        let st3 = build_bootstrap_status(&target_zip_ws, None);
        assert!(st3.database_exists && st3.existing_data_detected);

        // 4. Restore from legacy ZIP archive (Database/admnz_ssm.db)
        let legacy_zip = tmp.join("Legacy_Backup_test.zip");
        {
            let zf = File::create(&legacy_zip).unwrap();
            let mut zw = ZipWriter::new(zf);
            let opts = SimpleFileOptions::default();
            zw.start_file("Database/admnz_ssm.db", opts).unwrap();
            let bytes = fs::read(&src_db).unwrap();
            zw.write_all(&bytes).unwrap();
            zw.finish().unwrap();
        }
        let target_legacy_ws = tmp.join("target_from_legacy_zip");
        restore_existing_workspace_to(legacy_zip.to_str().unwrap(), &target_legacy_ws).unwrap();
        let st4 = build_bootstrap_status(&target_legacy_ws, None);
        assert!(st4.database_exists && st4.existing_data_detected);
        assert!(st4.database_path.ends_with("admnz_ssm.db"));

        // 5. Reject corrupt/non-SQLite file
        let fake_db = tmp.join("corrupt.db");
        fs::write(&fake_db, b"not a sqlite file").unwrap();
        let err = restore_existing_workspace_to(fake_db.to_str().unwrap(), &target_zip_ws);
        assert!(err.is_err());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_resolve_effective_ai_framework_respects_compiled_features() {
        let cuda_only = vec!["ai-cuda".to_string()];
        let lemonade_only = vec!["ai-lemonade".to_string()];
        let all_feats = vec![
            "ai-lemonade".to_string(),
            "ai-cuda".to_string(),
            "ai-openvino".to_string(),
        ];

        // Stale LEMONADE_AMD persisted in workspace.json must be overridden to CUDA_NVIDIA in ai-cuda build
        assert_eq!(
            resolve_effective_ai_framework(Some("LEMONADE_AMD"), &cuda_only, Some("CUDA_NVIDIA")),
            "CUDA_NVIDIA"
        );
        assert_eq!(
            resolve_effective_ai_framework(Some("LEMONADE_AMD"), &cuda_only, None),
            "CUDA_NVIDIA"
        );

        // CLOUD_ONLY is always permitted even in single-vendor builds
        assert_eq!(
            resolve_effective_ai_framework(Some("CLOUD_ONLY"), &cuda_only, Some("CUDA_NVIDIA")),
            "CLOUD_ONLY"
        );

        // Stale CUDA_NVIDIA persisted in ai-lemonade-only build overrides to LEMONADE_AMD
        assert_eq!(
            resolve_effective_ai_framework(Some("CUDA_NVIDIA"), &lemonade_only, None),
            "LEMONADE_AMD"
        );

        // In ai-all build, valid persisted framework is kept; missing persisted uses hardware rec
        assert_eq!(
            resolve_effective_ai_framework(Some("LEMONADE_AMD"), &all_feats, Some("CUDA_NVIDIA")),
            "LEMONADE_AMD"
        );
        assert_eq!(
            resolve_effective_ai_framework(None, &all_feats, Some("CUDA_NVIDIA")),
            "CUDA_NVIDIA"
        );

        // Cloud-only build (no local features) always resolves to CLOUD_ONLY
        assert_eq!(
            resolve_effective_ai_framework(Some("CUDA_NVIDIA"), &[], Some("CUDA_NVIDIA")),
            "CLOUD_ONLY"
        );
    }

    #[test]
    fn test_dual_framework_nvidia_and_amd_resolution_and_legacy_upgrade() {
        let dual_feats = vec!["ai-lemonade".to_string(), "ai-cuda".to_string()];
        let nvidia_runtimes = vec!["nvidia_cuda".to_string()];
        let amd_runtimes = vec!["lemonade".to_string(), "ryzen_ai".to_string()];
        let hybrid_runtimes = vec!["nvidia_cuda".to_string(), "lemonade".to_string()];

        // 1. NVIDIA PC with no persisted choice -> auto-detects CUDA_NVIDIA
        assert_eq!(
            resolve_effective_ai_framework_with_runtimes(
                None,
                &dual_feats,
                Some("CUDA_NVIDIA"),
                &nvidia_runtimes,
                false
            ),
            "CUDA_NVIDIA"
        );

        // 2. AMD-only PC with no persisted choice -> auto-detects LEMONADE_AMD
        assert_eq!(
            resolve_effective_ai_framework_with_runtimes(
                None,
                &dual_feats,
                Some("LEMONADE_AMD"),
                &amd_runtimes,
                false
            ),
            "LEMONADE_AMD"
        );

        // 3. Stale v0.1.0 non-explicit LEMONADE_AMD on NVIDIA PC without Lemonade CLI -> upgrades to CUDA_NVIDIA
        assert_eq!(
            resolve_effective_ai_framework_with_runtimes(
                Some("LEMONADE_AMD"),
                &dual_feats,
                Some("CUDA_NVIDIA"),
                &nvidia_runtimes,
                false
            ),
            "CUDA_NVIDIA"
        );

        // 4. Stale v0.1.0 non-explicit LEMONADE_AMD on hybrid PC WITH Lemonade CLI installed -> keeps LEMONADE_AMD
        assert_eq!(
            resolve_effective_ai_framework_with_runtimes(
                Some("LEMONADE_AMD"),
                &dual_feats,
                Some("CUDA_NVIDIA"),
                &hybrid_runtimes,
                false
            ),
            "LEMONADE_AMD"
        );

        // 5. Explicit user selection via set_active_ai_framework("LEMONADE_AMD") on NVIDIA PC -> strictly honored
        assert_eq!(
            resolve_effective_ai_framework_with_runtimes(
                Some("LEMONADE_AMD"),
                &dual_feats,
                Some("CUDA_NVIDIA"),
                &nvidia_runtimes,
                true
            ),
            "LEMONADE_AMD"
        );

        // 6. Explicit user selection via set_active_ai_framework("CUDA_NVIDIA") on AMD PC -> strictly honored
        assert_eq!(
            resolve_effective_ai_framework_with_runtimes(
                Some("CUDA_NVIDIA"),
                &dual_feats,
                Some("LEMONADE_AMD"),
                &amd_runtimes,
                true
            ),
            "CUDA_NVIDIA"
        );
    }

    #[test]
    fn test_embedded_master_templates_are_valid_zips_and_zero_pii() {
        use std::io::Read;
        assert_eq!(EMBEDDED_MASTER_TEMPLATES.len(), 5);
        let forbidden = [
            "adhamdtk17",
            "3309 9036",
            "202403245096",
            "003647613",
            "lombong timah",
            "innocube",
            "elvira",
            "symmid",
        ];

        for (name, bytes) in EMBEDDED_MASTER_TEMPLATES {
            assert!(bytes.len() > 4096, "{name} embedded bytes unexpectedly small");
            let cursor = std::io::Cursor::new(*bytes);
            let mut archive = ZipArchive::new(cursor)
                .unwrap_or_else(|e| panic!("Embedded {name} is not a valid ZIP: {e}"));
            assert!(
                archive.by_name("xl/workbook.xml").is_ok(),
                "Embedded {name} missing xl/workbook.xml"
            );
            for i in 0..archive.len() {
                let mut entry = archive.by_index(i).unwrap();
                let entry_name = entry.name().to_string();
                let lower_name = entry_name.to_ascii_lowercase();
                assert!(
                    !lower_name.starts_with("xl/media/")
                        && !lower_name.starts_with("xl/drawings/")
                        && !lower_name.starts_with("xl/richdata/"),
                    "Embedded blank template {name} must not contain media/drawings/richData: {entry_name}"
                );
                if lower_name.ends_with(".xml") || lower_name.ends_with(".rels") {
                    let mut xml = String::new();
                    entry.read_to_string(&mut xml).unwrap();
                    let lower_xml = xml.to_ascii_lowercase();
                    for pat in forbidden {
                        assert!(
                            !lower_xml.contains(pat),
                            "Embedded blank template {name} ({entry_name}) leaked forbidden PII token '{pat}'"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn test_ensure_all_master_templates_seeds_all_six_and_preserves_existing() {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let temp_root = std::env::temp_dir().join(format!("ferrodesk_seed_all6_{ts}"));
        fs::create_dir_all(&temp_root).unwrap();

        let seeded = ensure_all_master_templates(&temp_root).unwrap();
        let expected = [
            "Quotation_Template.xlsx",
            "Invoice_Template.xlsx",
            "Local_Order_Template.xlsx",
            "Service_Order_Itemized_Template.xlsx",
            "Service_Order_Package_Template.xlsx",
            "Claim_Form_Template.xlsx",
        ];
        for fname in expected {
            assert!(
                temp_root.join("Templete").join(fname).is_file(),
                "Expected {fname} to be seeded on fresh portable launch"
            );
            assert!(
                seeded.contains(&fname.to_string()),
                "Expected {fname} to be reported in newly_seeded"
            );
        }

        // Customize one template and confirm re-running never overwrites it
        let custom_marker = b"CUSTOM_USER_TEMPLATE_MARKER";
        let qt_path = temp_root.join("Templete").join("Quotation_Template.xlsx");
        fs::write(&qt_path, custom_marker).unwrap();

        let seeded_again = ensure_all_master_templates(&temp_root).unwrap();
        assert!(
            seeded_again.is_empty(),
            "No templates should be re-seeded when all 6 exist"
        );
        assert_eq!(
            fs::read(&qt_path).unwrap().as_slice(),
            custom_marker,
            "Existing user template must never be overwritten"
        );

        let _ = fs::remove_dir_all(&temp_root);
    }
}
