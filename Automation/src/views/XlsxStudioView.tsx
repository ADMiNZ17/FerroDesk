import React, {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  AlertCircle,
  AlertTriangle,
  ChevronDown,
  ChevronRight,
  Copy,
  Database,
  ExternalLink,
  FilePlus2,
  FileSpreadsheet,
  FolderOpen,
  LayoutTemplate,
  Loader2,
  RefreshCw,
  Save,
  Search,
  Upload,
  X,
} from "lucide-react";
import { openWorkspaceFile } from "../lib/tauri";
import {
  XlsxGridEditor,
  makeCellEditKey,
  parseCellRef,
  stripLeadingEquals,
  type XlsxCellData,
  type XlsxCellEdit,
  type XlsxFileEntry,
  type XlsxSheetData,
  type XlsxWorkbookData,
} from "../components/XlsxGridEditor";

export type {
  XlsxCellData,
  XlsxCellEdit,
  XlsxFileEntry,
  XlsxSheetData,
  XlsxWorkbookData,
};

export interface XlsxStudioViewProps {
  initialFilePath?: string | null;
  onNotify: (msg: string, isError?: boolean) => void;
  onDatabaseSynced?: () => void;
}

/* ============================================================================
   Self-Contained Tauri IPC Layer with Browser-Preview Mock Fallback
   ============================================================================ */

function isTauriDesktop(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function extractMessage(res: unknown, fallback: string): string {
  if (typeof res === "string" && res.trim().length > 0) return res;
  if (
    res &&
    typeof res === "object" &&
    "message" in res &&
    typeof (res as { message?: unknown }).message === "string"
  ) {
    return (res as { message: string }).message;
  }
  return fallback;
}

const PREVIEW_FILES: XlsxFileEntry[] = [
  {
    rel_path: "Templete/Quotation_Template.xlsx",
    filename: "Quotation_Template.xlsx",
    folder: "Templete",
    category: "template",
    size_bytes: 48120,
    modified_at: "2026-12-24T08:00:00Z",
    sheet_names: ["Quotation", "Company Setup", "Log"],
  },
  {
    rel_path: "Templete/Invoice_Template.xlsx",
    filename: "Invoice_Template.xlsx",
    folder: "Templete",
    category: "template",
    size_bytes: 48510,
    modified_at: "2026-12-24T08:00:00Z",
    sheet_names: ["Invoice", "Company Setup", "Log"],
  },
  {
    rel_path: "Templete/Local_Order_Template.xlsx",
    filename: "Local_Order_Template.xlsx",
    folder: "Templete",
    category: "template",
    size_bytes: 45890,
    modified_at: "2026-12-24T08:00:00Z",
    sheet_names: ["Local Order", "Company Setup", "Log"],
  },
  {
    rel_path: "Templete/Service_Order_Itemized_Template.xlsx",
    filename: "Service_Order_Itemized_Template.xlsx",
    folder: "Templete",
    category: "template",
    size_bytes: 47210,
    modified_at: "2026-12-24T08:00:00Z",
    sheet_names: ["Service Order", "Company Setup", "Log"],
  },
  {
    rel_path: "Quatation/QT-COMP-0001_Quotation.xlsx",
    filename: "QT-COMP-0001_Quotation.xlsx",
    folder: "Quatation",
    category: "filing",
    size_bytes: 49320,
    modified_at: "2026-12-24T08:10:00Z",
    sheet_names: ["Quotation", "Company Setup", "Log"],
  },
  {
    rel_path: "Invoice/INV-COMP-0001_Invoice.xlsx",
    filename: "INV-COMP-0001_Invoice.xlsx",
    folder: "Invoice",
    category: "filing",
    size_bytes: 50180,
    modified_at: "2026-12-24T08:15:00Z",
    sheet_names: ["Invoice", "Company Setup", "Log"],
  },
];

const previewWorkbooks = new Map<string, XlsxWorkbookData>();

function buildPreviewWorkbook(entry: XlsxFileEntry): XlsxWorkbookData {
  const existing = previewWorkbooks.get(entry.rel_path);
  if (existing) {
    return structuredClone(existing);
  }
  const primaryName = entry.sheet_names[0] ?? "Sheet1";
  const wb: XlsxWorkbookData = {
    rel_path: entry.rel_path,
    filename: entry.filename,
    sheets: [
      {
        index: 0,
        name: primaryName,
        max_row: 12,
        max_col: 6,
        cells: [
          {
            col: 1,
            row: 1,
            cell_ref: "A1",
            value: primaryName.toUpperCase(),
            formula: null,
            cell_type: "s",
          },
          {
            col: 1,
            row: 3,
            cell_ref: "A3",
            value: "Item Description",
            formula: null,
            cell_type: "s",
          },
          {
            col: 2,
            row: 3,
            cell_ref: "B3",
            value: "Qty",
            formula: null,
            cell_type: "s",
          },
          {
            col: 3,
            row: 3,
            cell_ref: "C3",
            value: "Unit Price (RM)",
            formula: null,
            cell_type: "s",
          },
          {
            col: 4,
            row: 3,
            cell_ref: "D3",
            value: "Amount (RM)",
            formula: null,
            cell_type: "s",
          },
          {
            col: 1,
            row: 4,
            cell_ref: "A4",
            value: "Sample Consulting Service",
            formula: null,
            cell_type: "s",
          },
          {
            col: 2,
            row: 4,
            cell_ref: "B4",
            value: "2",
            formula: null,
            cell_type: "n",
          },
          {
            col: 3,
            row: 4,
            cell_ref: "C4",
            value: "450.00",
            formula: null,
            cell_type: "n",
          },
          {
            col: 4,
            row: 4,
            cell_ref: "D4",
            value: "900.00",
            formula: "B4*C4",
            cell_type: "n",
          },
          {
            col: 3,
            row: 6,
            cell_ref: "C6",
            value: "TOTAL (RM)",
            formula: null,
            cell_type: "s",
          },
          {
            col: 4,
            row: 6,
            cell_ref: "D6",
            value: "900.00",
            formula: "SUM(D4:D5)",
            cell_type: "n",
          },
        ],
      },
      {
        index: 1,
        name: entry.sheet_names[1] ?? "Company Setup",
        max_row: 8,
        max_col: 4,
        cells: [
          {
            col: 1,
            row: 1,
            cell_ref: "A1",
            value: "Field",
            formula: null,
            cell_type: "s",
          },
          {
            col: 2,
            row: 1,
            cell_ref: "B1",
            value: "Value",
            formula: null,
            cell_type: "s",
          },
          {
            col: 1,
            row: 2,
            cell_ref: "A2",
            value: "Company Name",
            formula: null,
            cell_type: "s",
          },
          {
            col: 2,
            row: 2,
            cell_ref: "B2",
            value: "Acme Business Sdn Bhd",
            formula: null,
            cell_type: "s",
          },
          {
            col: 1,
            row: 3,
            cell_ref: "A3",
            value: "Doc Prefix",
            formula: null,
            cell_type: "s",
          },
          {
            col: 2,
            row: 3,
            cell_ref: "B3",
            value: "COMP",
            formula: null,
            cell_type: "s",
          },
        ],
      },
    ],
  };
  previewWorkbooks.set(entry.rel_path, structuredClone(wb));
  return wb;
}

export async function listXlsxFilesIpc(): Promise<XlsxFileEntry[]> {
  if (isTauriDesktop()) {
    return invoke<XlsxFileEntry[]>("list_xlsx_files");
  }
  return [...PREVIEW_FILES];
}

export async function readXlsxWorkbookIpc(
  relPath: string
): Promise<XlsxWorkbookData> {
  if (isTauriDesktop()) {
    return invoke<XlsxWorkbookData>("read_xlsx_workbook", { relPath });
  }
  const found =
    PREVIEW_FILES.find(
      (f) =>
        normalizeRelPath(f.rel_path).toLowerCase() ===
        normalizeRelPath(relPath).toLowerCase()
    ) ?? {
      rel_path: relPath,
      filename: relPath.split("/").pop() ?? "Workbook.xlsx",
      folder: relPath.split("/")[0] ?? "Templete",
      category: relPath.toLowerCase().startsWith("templete/")
        ? ("template" as const)
        : ("filing" as const),
      size_bytes: 16384,
      modified_at: new Date().toISOString(),
      sheet_names: ["Sheet1"],
    };
  return buildPreviewWorkbook(found);
}

export async function saveXlsxEditsIpc(
  relPath: string,
  edits: XlsxCellEdit[]
): Promise<string> {
  if (isTauriDesktop()) {
    const res = await invoke<unknown>("save_xlsx_edits", { relPath, edits });
    return extractMessage(
      res,
      `Saved ${edits.length} cell edit(s) to ${relPath}.`
    );
  }
  const existing = previewWorkbooks.get(relPath);
  if (existing) {
    for (const edit of edits) {
      const sheet = existing.sheets.find((s) => s.index === edit.sheet_index);
      const parsed = parseCellRef(edit.cell_ref);
      if (!sheet || !parsed) continue;
      const idx = sheet.cells.findIndex(
        (c) => c.cell_ref.toUpperCase() === edit.cell_ref.toUpperCase()
      );
      const nextCell: XlsxCellData = {
        col: parsed.col,
        row: parsed.row,
        cell_ref: edit.cell_ref.toUpperCase(),
        value: edit.is_formula ? "" : edit.value,
        formula: edit.is_formula ? stripLeadingEquals(edit.value) : null,
        cell_type: edit.is_formula ? "f" : "s",
      };
      if (idx >= 0) {
        sheet.cells[idx] = nextCell;
      } else {
        sheet.cells.push(nextCell);
      }
      sheet.max_row = Math.max(sheet.max_row, parsed.row);
      sheet.max_col = Math.max(sheet.max_col, parsed.col);
    }
  }
  return `Browser preview: saved ${edits.length} edit(s) to ${relPath}.`;
}

export async function createXlsxFileIpc(
  folder: string,
  filename: string,
  copyFromRelPath: string | null
): Promise<XlsxFileEntry> {
  if (isTauriDesktop()) {
    return invoke<XlsxFileEntry>("create_xlsx_file", {
      folder,
      filename,
      copyFromRelPath,
    });
  }
  const safeName = filename.toLowerCase().endsWith(".xlsx")
    ? filename
    : `${filename}.xlsx`;
  const entry: XlsxFileEntry = {
    rel_path: `${folder}/${safeName}`,
    filename: safeName,
    folder,
    category: folder.toLowerCase() === "templete" ? "template" : "filing",
    size_bytes: copyFromRelPath ? 46080 : 8192,
    modified_at: new Date().toISOString(),
    sheet_names: ["Sheet1"],
  };
  PREVIEW_FILES.push(entry);
  return entry;
}

export async function importXlsxFileIpc(
  folder: string,
  filename: string,
  base64Bytes: string
): Promise<XlsxFileEntry> {
  if (isTauriDesktop()) {
    return invoke<XlsxFileEntry>("import_xlsx_file", {
      folder,
      filename,
      base64Bytes,
    });
  }
  const safeName = filename.toLowerCase().endsWith(".xlsx")
    ? filename
    : `${filename}.xlsx`;
  const entry: XlsxFileEntry = {
    rel_path: `${folder}/${safeName}`,
    filename: safeName,
    folder,
    category: folder.toLowerCase() === "templete" ? "template" : "filing",
    size_bytes: Math.max(4096, Math.floor((base64Bytes.length * 3) / 4)),
    modified_at: new Date().toISOString(),
    sheet_names: ["Sheet1"],
  };
  PREVIEW_FILES.push(entry);
  return entry;
}

export async function syncXlsxToDatabaseIpc(relPath: string): Promise<string> {
  if (isTauriDesktop()) {
    const res = await invoke<unknown>("sync_xlsx_to_database", { relPath });
    return extractMessage(res, `Synced ${relPath} with SQLite database.`);
  }
  return `Browser preview: reloaded ${relPath} and synced with SQLite.`;
}

/* ============================================================================
   Folder & File Helpers
   ============================================================================ */

const STUDIO_FOLDERS = [
  { value: "Templete", label: "Templete/ (Master Templates)" },
  { value: "Quatation", label: "Quotation/ (Quatation)" },
  { value: "Invoice", label: "Invoice/" },
  { value: "Local Order", label: "Local Order/" },
  { value: "Service Order", label: "Service Order/" },
] as const;

const FILING_GROUP_ORDER = [
  "Quotation",
  "Invoice",
  "Local Order",
  "Service Order",
] as const;

function normalizeRelPath(p: string): string {
  return p.replace(/\\/g, "/").replace(/^\/+/, "");
}

function getFilingDisplayGroup(folder: string): string {
  const lower = folder.trim().toLowerCase();
  if (lower === "quatation" || lower === "quotations" || lower === "quotation") {
    return "Quotation";
  }
  if (lower === "invoice" || lower === "invoices") return "Invoice";
  if (lower === "local order") return "Local Order";
  if (lower === "service order") return "Service Order";
  return folder || "Other Filings";
}

function formatFileSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "0 B";
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(1)} KB`;
  return `${(kb / 1024).toFixed(2)} MB`;
}

function sanitizeFilenameInput(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (
    trimmed.includes("/") ||
    trimmed.includes("\\") ||
    trimmed.includes("..")
  ) {
    return null;
  }
  return trimmed.toLowerCase().endsWith(".xlsx") ? trimmed : `${trimmed}.xlsx`;
}

function fileToBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const result = reader.result;
      if (typeof result !== "string") {
        reject(new Error("Could not read selected file as base64."));
        return;
      }
      const commaIdx = result.indexOf(",");
      resolve(commaIdx >= 0 ? result.slice(commaIdx + 1) : result);
    };
    reader.onerror = () =>
      reject(reader.error ?? new Error("Failed to read file."));
    reader.readAsDataURL(file);
  });
}

type PendingAction =
  | { type: "switch"; relPath: string }
  | { type: "sync" };

type ModalMode = "blank" | "duplicate" | "import" | null;

/* ============================================================================
   Main Component: Hybrid XLSX Studio
   ============================================================================ */

export const XlsxStudioView: React.FC<XlsxStudioViewProps> = ({
  initialFilePath,
  onNotify,
  onDatabaseSynced,
}) => {
  const [files, setFiles] = useState<XlsxFileEntry[]>([]);
  const [loadingFiles, setLoadingFiles] = useState(true);
  const [fileListError, setFileListError] = useState<string | null>(null);
  const [searchQuery, setSearchQuery] = useState("");
  const [templatesExpanded, setTemplatesExpanded] = useState(true);
  const [filingsExpanded, setFilingsExpanded] = useState(true);

  const [activeRelPath, setActiveRelPath] = useState<string | null>(null);
  const [workbook, setWorkbook] = useState<XlsxWorkbookData | null>(null);
  const [activeSheetIndex, setActiveSheetIndex] = useState<number>(0);
  const [loadingWorkbook, setLoadingWorkbook] = useState(false);
  const [workbookError, setWorkbookError] = useState<string | null>(null);

  const [pendingEdits, setPendingEdits] = useState<
    Record<string, XlsxCellEdit>
  >({});
  const [extraRowsBySheet, setExtraRowsBySheet] = useState<
    Record<number, number>
  >({});
  const [extraColsBySheet, setExtraColsBySheet] = useState<
    Record<number, number>
  >({});
  const [showFormulas, setShowFormulas] = useState(false);

  const [saving, setSaving] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const [pendingGuard, setPendingGuard] = useState<PendingAction | null>(null);

  // Create / Duplicate / Import modal state
  const [modalMode, setModalMode] = useState<ModalMode>(null);
  const [modalFolder, setModalFolder] = useState<string>("Templete");
  const [modalFilename, setModalFilename] = useState<string>("");
  const [modalSourceRelPath, setModalSourceRelPath] = useState<string>("");
  const [importFileObj, setImportFileObj] = useState<File | null>(null);
  const [modalSubmitting, setModalSubmitting] = useState(false);
  const [modalError, setModalError] = useState<string | null>(null);

  const importInputRef = useRef<HTMLInputElement | null>(null);
  const lastAppliedInitialPathRef = useRef<string | null>(null);

  const pendingEditsList = useMemo(
    () => Object.values(pendingEdits),
    [pendingEdits]
  );
  const pendingCount = pendingEditsList.length;

  const activeFileEntry = useMemo(() => {
    if (!activeRelPath) return null;
    const norm = normalizeRelPath(activeRelPath).toLowerCase();
    return (
      files.find((f) => normalizeRelPath(f.rel_path).toLowerCase() === norm) ??
      null
    );
  }, [files, activeRelPath]);

  const isActiveTemplate = useMemo(() => {
    if (activeFileEntry) return activeFileEntry.category === "template";
    if (!activeRelPath) return false;
    return normalizeRelPath(activeRelPath).toLowerCase().startsWith("templete/");
  }, [activeFileEntry, activeRelPath]);

  const refreshFileList = useCallback(async () => {
    setLoadingFiles(true);
    setFileListError(null);
    try {
      const list = await listXlsxFilesIpc();
      setFiles(list);
      return list;
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setFileListError(msg);
      onNotify(`Failed to list XLSX files: ${msg}`, true);
      return [] as XlsxFileEntry[];
    } finally {
      setLoadingFiles(false);
    }
  }, [onNotify]);

  const openWorkbookDirect = useCallback(
    async (relPath: string, preserveSheetIndex?: number) => {
      const normalized = normalizeRelPath(relPath);
      setActiveRelPath(normalized);
      setLoadingWorkbook(true);
      setWorkbookError(null);
      setPendingGuard(null);
      try {
        const data = await readXlsxWorkbookIpc(normalized);
        setWorkbook(data);
        setPendingEdits({});
        setExtraRowsBySheet({});
        setExtraColsBySheet({});
        const hasPreserved =
          preserveSheetIndex !== undefined &&
          data.sheets.some((s) => s.index === preserveSheetIndex);
        setActiveSheetIndex(
          hasPreserved ? preserveSheetIndex : (data.sheets[0]?.index ?? 0)
        );
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        setWorkbook(null);
        setWorkbookError(msg);
      } finally {
        setLoadingWorkbook(false);
      }
    },
    []
  );

  // Initial mount: load workspace files.
  useEffect(() => {
    void refreshFileList();
  }, [refreshFileList]);

  // React to initialFilePath (both on mount and when navigating from FilingsView).
  useEffect(() => {
    if (!initialFilePath) return;
    const norm = normalizeRelPath(initialFilePath);
    if (norm === lastAppliedInitialPathRef.current) return;
    lastAppliedInitialPathRef.current = norm;

    if (
      activeRelPath &&
      normalizeRelPath(activeRelPath).toLowerCase() === norm.toLowerCase()
    ) {
      return;
    }
    if (pendingCount > 0) {
      setPendingGuard({ type: "switch", relPath: norm });
    } else {
      void openWorkbookDirect(norm);
    }
  }, [initialFilePath, activeRelPath, pendingCount, openWorkbookDirect]);

  const requestSelectFile = useCallback(
    (relPath: string) => {
      const norm = normalizeRelPath(relPath);
      if (
        activeRelPath &&
        normalizeRelPath(activeRelPath).toLowerCase() === norm.toLowerCase() &&
        !workbookError
      ) {
        return;
      }
      if (pendingCount > 0) {
        setPendingGuard({ type: "switch", relPath: norm });
        return;
      }
      void openWorkbookDirect(norm);
    },
    [activeRelPath, workbookError, pendingCount, openWorkbookDirect]
  );

  const handleCellEdit = useCallback(
    (edit: XlsxCellEdit) => {
      const key = makeCellEditKey(edit.sheet_index, edit.cell_ref);
      setPendingEdits((prev) => {
        const next = { ...prev };
        // If edit reverts back to original cell on disk, clear dirty entry.
        const sheet = workbook?.sheets.find(
          (s) => s.index === edit.sheet_index
        );
        const parsed = parseCellRef(edit.cell_ref);
        const origCell = sheet?.cells.find((c) => {
          if (c.cell_ref.toUpperCase() === edit.cell_ref.toUpperCase()) {
            return true;
          }
          return (
            parsed !== null && c.row === parsed.row && c.col === parsed.col
          );
        });

        const origVal = origCell?.value ?? "";
        const origHasFormula = Boolean(
          origCell?.formula && origCell.formula.trim().length > 0
        );
        const origFormulaNorm = origHasFormula
          ? stripLeadingEquals(origCell!.formula!)
          : "";
        const nextFormulaNorm = edit.is_formula
          ? stripLeadingEquals(edit.value)
          : "";

        const matchesOriginal =
          origHasFormula === edit.is_formula &&
          (edit.is_formula
            ? origFormulaNorm === nextFormulaNorm
            : origVal === edit.value);

        if (matchesOriginal) {
          delete next[key];
        } else {
          next[key] = {
            sheet_index: edit.sheet_index,
            cell_ref: edit.cell_ref.toUpperCase(),
            value: edit.is_formula ? nextFormulaNorm : edit.value,
            is_formula: edit.is_formula,
          };
        }
        return next;
      });
    },
    [workbook]
  );

  const handleSave = useCallback(async (): Promise<boolean> => {
    if (!activeRelPath || pendingCount === 0 || saving) return false;
    setSaving(true);
    try {
      const msg = await saveXlsxEditsIpc(activeRelPath, pendingEditsList);
      onNotify(msg);
      await openWorkbookDirect(activeRelPath, activeSheetIndex);
      void refreshFileList();
      return true;
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      onNotify(`Save failed: ${msg}`, true);
      return false;
    } finally {
      setSaving(false);
    }
  }, [
    activeRelPath,
    pendingCount,
    saving,
    pendingEditsList,
    onNotify,
    openWorkbookDirect,
    activeSheetIndex,
    refreshFileList,
  ]);

  // Ctrl+S / Cmd+S keyboard shortcut to save edits.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
        if (activeRelPath && pendingCount > 0) {
          e.preventDefault();
          void handleSave();
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [activeRelPath, pendingCount, handleSave]);

  const executeSyncAndReload = useCallback(async () => {
    if (!activeRelPath || syncing) return;
    setSyncing(true);
    setPendingGuard(null);
    try {
      const syncMsg = await syncXlsxToDatabaseIpc(activeRelPath);
      await openWorkbookDirect(activeRelPath, activeSheetIndex);
      await refreshFileList();
      onDatabaseSynced?.();
      onNotify(syncMsg);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      onNotify(`Reload & Sync failed: ${msg}`, true);
    } finally {
      setSyncing(false);
    }
  }, [
    activeRelPath,
    syncing,
    openWorkbookDirect,
    activeSheetIndex,
    refreshFileList,
    onDatabaseSynced,
    onNotify,
  ]);

  const handleRequestSync = useCallback(() => {
    if (!activeRelPath || syncing) return;
    if (pendingCount > 0) {
      setPendingGuard({ type: "sync" });
      return;
    }
    void executeSyncAndReload();
  }, [activeRelPath, syncing, pendingCount, executeSyncAndReload]);

  const handleOpenExternalClick = useCallback(async () => {
    if (!activeRelPath) return;
    try {
      await openWorkspaceFile(activeRelPath);
      onNotify(
        `Opened ${activeRelPath} in Excel / LibreOffice. Click "Reload & Sync to DB" once you save.`
      );
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    }
  }, [activeRelPath, onNotify]);

  const handleGuardProceed = useCallback(
    async (saveFirst: boolean) => {
      if (!pendingGuard) return;
      const action = pendingGuard;
      if (saveFirst) {
        const ok = await handleSave();
        if (!ok) return;
      } else {
        setPendingEdits({});
      }
      setPendingGuard(null);
      if (action.type === "switch") {
        await openWorkbookDirect(action.relPath);
      } else if (action.type === "sync") {
        await executeSyncAndReload();
      }
    },
    [pendingGuard, handleSave, openWorkbookDirect, executeSyncAndReload]
  );

  // Open Create / Duplicate / Import modal
  const openModal = useCallback(
    (mode: Exclude<ModalMode, null>) => {
      setModalError(null);
      setImportFileObj(null);
      setModalMode(mode);

      if (mode === "blank") {
        setModalFolder("Templete");
        setModalFilename("");
        setModalSourceRelPath("");
      } else if (mode === "duplicate") {
        const defaultSource =
          activeRelPath ??
          files.find((f) => f.category === "template")?.rel_path ??
          files[0]?.rel_path ??
          "";
        setModalSourceRelPath(defaultSource);
        const sourceEntry = files.find(
          (f) =>
            normalizeRelPath(f.rel_path).toLowerCase() ===
            normalizeRelPath(defaultSource).toLowerCase()
        );
        setModalFolder(sourceEntry?.folder ?? "Templete");
        const baseName =
          sourceEntry?.filename.replace(/\.xlsx$/i, "") ?? "Workbook";
        setModalFilename(`${baseName}_Copy.xlsx`);
      } else if (mode === "import") {
        setModalFolder("Templete");
        setModalFilename("");
        setModalSourceRelPath("");
      }
    },
    [activeRelPath, files]
  );

  const handleModalSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!modalMode) return;
    setModalError(null);

    const finalFilename = sanitizeFilenameInput(modalFilename);
    if (!finalFilename) {
      setModalError(
        "Please enter a valid filename (no slashes or '..' path segments)."
      );
      return;
    }

    if (modalMode === "duplicate" && !modalSourceRelPath) {
      setModalError("Please select a source workbook to duplicate.");
      return;
    }

    if (modalMode === "import" && !importFileObj) {
      setModalError("Please choose an .xlsx file to import.");
      return;
    }

    setModalSubmitting(true);
    try {
      let created: XlsxFileEntry;
      if (modalMode === "blank") {
        created = await createXlsxFileIpc(modalFolder, finalFilename, null);
        onNotify(`Created blank workbook: ${created.rel_path}`);
      } else if (modalMode === "duplicate") {
        created = await createXlsxFileIpc(
          modalFolder,
          finalFilename,
          modalSourceRelPath
        );
        onNotify(`Duplicated workbook to ${created.rel_path}`);
      } else {
        const base64Bytes = await fileToBase64(importFileObj!);
        created = await importXlsxFileIpc(
          modalFolder,
          finalFilename,
          base64Bytes
        );
        onNotify(`Imported workbook: ${created.rel_path}`);
      }

      setModalMode(null);
      await refreshFileList();
      if (pendingCount > 0) {
        setPendingGuard({ type: "switch", relPath: created.rel_path });
      } else {
        await openWorkbookDirect(created.rel_path);
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setModalError(msg);
      onNotify(msg, true);
    } finally {
      setModalSubmitting(false);
    }
  };

  // Filtered & grouped explorer lists
  const filteredFiles = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return files;
    return files.filter(
      (f) =>
        f.filename.toLowerCase().includes(q) ||
        f.folder.toLowerCase().includes(q) ||
        f.rel_path.toLowerCase().includes(q) ||
        f.sheet_names.some((s) => s.toLowerCase().includes(q))
    );
  }, [files, searchQuery]);

  const templateFiles = useMemo(
    () =>
      filteredFiles.filter(
        (f) =>
          f.category === "template" || f.folder.toLowerCase() === "templete"
      ),
    [filteredFiles]
  );

  const filingGroups = useMemo(() => {
    const nonTemplates = filteredFiles.filter(
      (f) => f.category !== "template" && f.folder.toLowerCase() !== "templete"
    );
    const map = new Map<string, XlsxFileEntry[]>();
    for (const label of FILING_GROUP_ORDER) {
      map.set(label, []);
    }
    for (const entry of nonTemplates) {
      const groupLabel = getFilingDisplayGroup(entry.folder);
      const list = map.get(groupLabel) ?? [];
      list.push(entry);
      map.set(groupLabel, list);
    }
    return Array.from(map.entries()).filter(([, items]) => items.length > 0);
  }, [filteredFiles]);

  const totalFilingCount = useMemo(
    () => filingGroups.reduce((sum, [, items]) => sum + items.length, 0),
    [filingGroups]
  );

  const currentExtraRows = extraRowsBySheet[activeSheetIndex] ?? 0;
  const currentExtraCols = extraColsBySheet[activeSheetIndex] ?? 0;

  const handleAddRow = useCallback(() => {
    setExtraRowsBySheet((prev) => ({
      ...prev,
      [activeSheetIndex]: (prev[activeSheetIndex] ?? 0) + 1,
    }));
  }, [activeSheetIndex]);

  const handleAddColumn = useCallback(() => {
    setExtraColsBySheet((prev) => ({
      ...prev,
      [activeSheetIndex]: (prev[activeSheetIndex] ?? 0) + 1,
    }));
  }, [activeSheetIndex]);

  const breadcrumbParts = useMemo(() => {
    if (!activeRelPath) return [];
    return normalizeRelPath(activeRelPath).split("/").filter(Boolean);
  }, [activeRelPath]);

  const activeSheetCount =
    workbook?.sheets.length ?? activeFileEntry?.sheet_names.length ?? 0;

  const renderFileItem = (entry: XlsxFileEntry) => {
    const isActive =
      activeRelPath !== null &&
      normalizeRelPath(activeRelPath).toLowerCase() ===
        normalizeRelPath(entry.rel_path).toLowerCase();
    const isTemplate =
      entry.category === "template" ||
      entry.folder.toLowerCase() === "templete";
    const sheetCount = entry.sheet_names?.length ?? 0;

    return (
      <button
        key={entry.rel_path}
        type="button"
        onClick={() => requestSelectFile(entry.rel_path)}
        title={entry.rel_path}
        className={`group flex w-full items-start gap-2.5 rounded-xl border px-2.5 py-2 text-left transition-colors ${
          isActive
            ? "border-[var(--border-active)] bg-sky-500/10"
            : "border-transparent hover:border-[var(--border-subtle)] hover:bg-[var(--bg-surface-elevated)]/70"
        }`}
      >
        <div
          className={`mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-lg transition-colors ${
            isActive
              ? "bg-sky-500 text-white"
              : isTemplate
                ? "bg-indigo-500/15 text-indigo-500 group-hover:bg-indigo-500/25"
                : "bg-emerald-500/15 text-emerald-500 group-hover:bg-emerald-500/25"
          }`}
        >
          <FileSpreadsheet className="h-3.5 w-3.5" />
        </div>
        <div className="min-w-0 flex-1">
          <div className="flex items-center justify-between gap-1.5">
            <span
              className={`truncate text-xs font-medium ${
                isActive
                  ? "font-semibold text-sky-600 dark:text-sky-300"
                  : "text-[var(--text-primary)]"
              }`}
            >
              {entry.filename}
            </span>
            {isActive && pendingCount > 0 && (
              <span
                className="h-2 w-2 shrink-0 rounded-full bg-amber-400"
                title={`${pendingCount} unsaved edit(s)`}
              />
            )}
          </div>
          <div className="font-mono-num mt-0.5 flex items-center gap-2 text-[10px] text-[var(--text-muted)]">
            <span>
              {sheetCount} {sheetCount === 1 ? "sheet" : "sheets"}
            </span>
            <span>•</span>
            <span>{formatFileSize(entry.size_bytes)}</span>
          </div>
        </div>
      </button>
    );
  };

  return (
    <div className="flex h-[calc(100vh-8.25rem)] min-h-[540px] gap-4">
      {/* Left File Explorer Panel */}
      <aside className="surface-card flex w-72 shrink-0 flex-col overflow-hidden rounded-2xl">
        {/* Panel Header */}
        <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-4 py-3">
          <div className="flex items-center gap-2">
            <div className="flex h-7 w-7 items-center justify-center rounded-lg bg-sky-500/15 text-sky-500">
              <FileSpreadsheet className="h-4 w-4" />
            </div>
            <div>
              <h2 className="text-xs font-semibold text-[var(--text-primary)]">
                XLSX Explorer
              </h2>
              <p className="font-mono-num text-[10px] text-[var(--text-muted)]">
                {files.length} workbook{files.length === 1 ? "" : "s"}
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={() => void refreshFileList()}
            disabled={loadingFiles}
            className="rounded-lg p-1.5 text-[var(--text-muted)] transition-colors hover:bg-[var(--bg-surface-elevated)] hover:text-[var(--text-primary)] disabled:opacity-50"
            title="Refresh workbook list"
          >
            <RefreshCw
              className={`h-3.5 w-3.5 ${loadingFiles ? "motion-safe:animate-spin" : ""}`}
            />
          </button>
        </div>

        {/* Search Input + Top Action Buttons */}
        <div className="space-y-2.5 border-b border-[var(--border-subtle)] p-3">
          <div className="relative">
            <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
            <input
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="Search workbooks or sheets..."
              className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/70 py-1.5 pr-7 pl-8 text-xs text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--border-active)] focus:outline-none"
            />
            {searchQuery && (
              <button
                type="button"
                onClick={() => setSearchQuery("")}
                className="absolute top-1/2 right-2 -translate-y-1/2 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                aria-label="Clear search filter"
              >
                <X className="h-3 w-3" />
              </button>
            )}
          </div>

          <div className="grid grid-cols-3 gap-1.5">
            <button
              type="button"
              onClick={() => openModal("blank")}
              className="inline-flex flex-col items-center justify-center gap-1 rounded-xl border border-sky-500/30 bg-sky-500/10 px-1.5 py-1.5 text-[10px] font-semibold text-sky-600 transition-colors hover:bg-sky-500/20 dark:text-sky-300"
              title="Create a new blank .xlsx workbook"
            >
              <FilePlus2 className="h-3.5 w-3.5" />
              <span>+ New Blank</span>
            </button>
            <button
              type="button"
              onClick={() => openModal("duplicate")}
              disabled={files.length === 0}
              className="inline-flex flex-col items-center justify-center gap-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-1.5 py-1.5 text-[10px] font-semibold text-[var(--text-secondary)] transition-colors hover:border-[var(--border-active)] hover:text-[var(--text-primary)] disabled:opacity-45"
              title="Duplicate the selected workbook or template"
            >
              <Copy className="h-3.5 w-3.5" />
              <span>+ Duplicate</span>
            </button>
            <button
              type="button"
              onClick={() => openModal("import")}
              className="inline-flex flex-col items-center justify-center gap-1 rounded-xl border border-emerald-500/30 bg-emerald-500/10 px-1.5 py-1.5 text-[10px] font-semibold text-emerald-600 transition-colors hover:bg-emerald-500/20 dark:text-emerald-300"
              title="Import an .xlsx file into the workspace"
            >
              <Upload className="h-3.5 w-3.5" />
              <span>Import .xlsx</span>
            </button>
          </div>
        </div>

        {/* Grouped Collapsible File Lists */}
        <div className="scroll-region-y flex-1 space-y-3 p-2.5">
          {fileListError && (
            <div className="rounded-xl border border-rose-500/35 bg-rose-500/10 p-2.5 text-[11px] text-rose-500">
              {fileListError}
            </div>
          )}

          {loadingFiles && files.length === 0 ? (
            <div className="flex items-center justify-center gap-2 py-8 text-xs text-[var(--text-muted)]">
              <Loader2 className="h-4 w-4 text-sky-400 motion-safe:animate-spin" />
              Scanning workspace...
            </div>
          ) : (
            <>
              {/* Templates Section */}
              <div>
                <button
                  type="button"
                  onClick={() => setTemplatesExpanded((v) => !v)}
                  className="flex w-full items-center justify-between rounded-lg px-2 py-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)] hover:bg-[var(--bg-surface-elevated)]/60 hover:text-[var(--text-primary)]"
                >
                  <span className="inline-flex items-center gap-1.5">
                    {templatesExpanded ? (
                      <ChevronDown className="h-3.5 w-3.5" />
                    ) : (
                      <ChevronRight className="h-3.5 w-3.5" />
                    )}
                    <LayoutTemplate className="h-3.5 w-3.5 text-indigo-400" />
                    Templates (Templete/)
                  </span>
                  <span className="font-mono-num rounded-full bg-indigo-500/15 px-1.5 py-0.5 text-[10px] text-indigo-500 dark:text-indigo-300">
                    {templateFiles.length}
                  </span>
                </button>
                {templatesExpanded && (
                  <div className="mt-1 space-y-0.5">
                    {templateFiles.length === 0 ? (
                      <p className="px-3 py-2 text-[11px] text-[var(--text-muted)]">
                        No matching templates.
                      </p>
                    ) : (
                      templateFiles.map(renderFileItem)
                    )}
                  </div>
                )}
              </div>

              {/* Generated Filings Section */}
              <div>
                <button
                  type="button"
                  onClick={() => setFilingsExpanded((v) => !v)}
                  className="flex w-full items-center justify-between rounded-lg px-2 py-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)] hover:bg-[var(--bg-surface-elevated)]/60 hover:text-[var(--text-primary)]"
                >
                  <span className="inline-flex items-center gap-1.5">
                    {filingsExpanded ? (
                      <ChevronDown className="h-3.5 w-3.5" />
                    ) : (
                      <ChevronRight className="h-3.5 w-3.5" />
                    )}
                    <FolderOpen className="h-3.5 w-3.5 text-emerald-400" />
                    Generated Filings
                  </span>
                  <span className="font-mono-num rounded-full bg-emerald-500/15 px-1.5 py-0.5 text-[10px] text-emerald-600 dark:text-emerald-300">
                    {totalFilingCount}
                  </span>
                </button>
                {filingsExpanded && (
                  <div className="mt-1 space-y-2">
                    {filingGroups.length === 0 ? (
                      <p className="px-3 py-2 text-[11px] text-[var(--text-muted)]">
                        No matching filings yet.
                      </p>
                    ) : (
                      filingGroups.map(([groupLabel, items]) => (
                        <div key={groupLabel} className="space-y-0.5">
                          <div className="flex items-center justify-between px-3 pt-1 text-[10px] font-semibold text-[var(--text-muted)]">
                            <span>{groupLabel}</span>
                            <span className="font-mono-num">{items.length}</span>
                          </div>
                          {items.map(renderFileItem)}
                        </div>
                      ))
                    )}
                  </div>
                )}
              </div>
            </>
          )}
        </div>
      </aside>

      {/* Main Workspace Container */}
      <section className="surface-card flex min-w-0 flex-1 flex-col overflow-hidden rounded-2xl">
        {/* Main Workspace Toolbar */}
        <header className="flex flex-wrap items-center justify-between gap-2.5 border-b border-[var(--border-subtle)] px-4 py-3">
          <div className="flex min-w-0 flex-1 flex-wrap items-center gap-2">
            {activeRelPath ? (
              <>
                {/* Breadcrumb */}
                <nav
                  aria-label="Selected workbook breadcrumb"
                  className="font-mono-num flex max-w-md items-center gap-1 truncate rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1 text-xs"
                  title={activeRelPath}
                >
                  {breadcrumbParts.map((part, idx) => {
                    const isLast = idx === breadcrumbParts.length - 1;
                    return (
                      <React.Fragment key={`${part}-${idx}`}>
                        {idx > 0 && (
                          <ChevronRight className="h-3 w-3 shrink-0 text-[var(--text-muted)]" />
                        )}
                        <span
                          className={
                            isLast
                              ? "truncate font-semibold text-[var(--text-primary)]"
                              : "shrink-0 text-[var(--text-muted)]"
                          }
                        >
                          {part}
                        </span>
                      </React.Fragment>
                    );
                  })}
                </nav>

                {/* Category Pill */}
                <span
                  className={`inline-flex items-center rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                    isActiveTemplate
                      ? "bg-indigo-500/15 text-indigo-600 dark:text-indigo-300"
                      : "bg-emerald-500/15 text-emerald-600 dark:text-emerald-300"
                  }`}
                >
                  {isActiveTemplate ? "Template" : "Filing"}
                </span>

                {/* Sheet Count Pill */}
                {activeSheetCount > 0 && (
                  <span className="font-mono-num inline-flex items-center rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2 py-0.5 text-[10px] font-medium text-[var(--text-secondary)]">
                    {activeSheetCount}{" "}
                    {activeSheetCount === 1 ? "sheet" : "sheets"}
                  </span>
                )}

                {/* Unsaved Edits Counter Pill */}
                {pendingCount > 0 && (
                  <div className="inline-flex items-center gap-1.5 rounded-full border border-amber-500/40 bg-amber-500/15 px-2.5 py-0.5 text-[11px] font-semibold text-amber-600 dark:text-amber-300">
                    <span className="h-1.5 w-1.5 rounded-full bg-amber-400" />
                    <span className="font-mono-num">
                      {pendingCount} unsaved{" "}
                      {pendingCount === 1 ? "edit" : "edits"}
                    </span>
                  </div>
                )}
              </>
            ) : (
              <div>
                <h1 className="text-sm font-semibold text-[var(--text-primary)]">
                  XLSX Studio
                </h1>
                <p className="text-[11px] text-[var(--text-muted)]">
                  Edit templates &amp; filings in-app or launch Excel / LibreOffice directly and sync changes back to SQLite
                </p>
              </div>
            )}
          </div>

          {/* Primary Workspace Actions */}
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={!activeRelPath || pendingCount === 0 || saving}
              onClick={() => void handleSave()}
              className="inline-flex items-center gap-1.5 rounded-xl bg-sky-600 px-3 py-1.5 text-xs font-semibold text-white transition-colors hover:bg-sky-500 disabled:cursor-not-allowed disabled:opacity-45"
              title="Save pending edits into the .xlsx file while preserving styles, borders, merged cells, formulas & logos (Ctrl+S)"
            >
              {saving ? (
                <Loader2 className="h-3.5 w-3.5 motion-safe:animate-spin" />
              ) : (
                <Save className="h-3.5 w-3.5" />
              )}
              <span>{saving ? "Saving..." : "Save Changes to .xlsx"}</span>
            </button>

            <button
              type="button"
              disabled={!activeRelPath}
              onClick={() => void handleOpenExternalClick()}
              className="inline-flex items-center gap-1.5 rounded-xl border border-emerald-500/35 bg-emerald-500/10 px-3 py-1.5 text-xs font-semibold text-emerald-600 transition-colors hover:bg-emerald-500/20 disabled:cursor-not-allowed disabled:opacity-45 dark:text-emerald-300"
              title="Open this workbook directly in Microsoft Excel or LibreOffice Calc"
            >
              <ExternalLink className="h-3.5 w-3.5" />
              <span>Open in Excel / LibreOffice (Direct Edit)</span>
            </button>

            <button
              type="button"
              disabled={!activeRelPath || syncing}
              onClick={handleRequestSync}
              className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-1.5 text-xs font-semibold text-[var(--text-primary)] transition-colors hover:border-[var(--border-active)] disabled:cursor-not-allowed disabled:opacity-45"
              title="Reload workbook from disk after external Excel edits and sync updated records into SQLite"
            >
              {syncing ? (
                <Loader2 className="h-3.5 w-3.5 text-sky-400 motion-safe:animate-spin" />
              ) : (
                <Database className="h-3.5 w-3.5 text-amber-500" />
              )}
              <span>{syncing ? "Syncing..." : "Reload & Sync to DB"}</span>
            </button>
          </div>
        </header>

        {/* Unsaved Changes Inline Confirmation Banner */}
        {pendingGuard && (
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-amber-500/40 bg-amber-500/10 px-4 py-2.5 text-xs">
            <div className="flex items-center gap-2 text-amber-700 dark:text-amber-300">
              <AlertTriangle className="h-4 w-4 shrink-0" />
              <span>
                You have{" "}
                <strong className="font-mono-num">{pendingCount}</strong>{" "}
                unsaved edit{pendingCount === 1 ? "" : "s"} in{" "}
                <strong className="font-mono-num">{activeRelPath}</strong>.{" "}
                {pendingGuard.type === "switch"
                  ? `Save before opening ${pendingGuard.relPath}?`
                  : "Save before reloading from disk & syncing to SQLite?"}
              </span>
            </div>
            <div className="flex items-center gap-2">
              <button
                type="button"
                disabled={saving}
                onClick={() => void handleGuardProceed(true)}
                className="rounded-lg bg-sky-600 px-2.5 py-1 text-[11px] font-semibold text-white hover:bg-sky-500 disabled:opacity-50"
              >
                Save &amp; Continue
              </button>
              <button
                type="button"
                disabled={saving}
                onClick={() => void handleGuardProceed(false)}
                className="rounded-lg bg-rose-500/15 px-2.5 py-1 text-[11px] font-semibold text-rose-600 hover:bg-rose-500/25 dark:text-rose-300"
              >
                Discard Edits
              </button>
              <button
                type="button"
                onClick={() => setPendingGuard(null)}
                className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              >
                Stay Here
              </button>
            </div>
          </div>
        )}

        {/* Workspace Body: Empty / Loading / Error / Interactive Multi-Sheet Grid */}
        {!activeRelPath ? (
          <div className="flex flex-1 flex-col items-center justify-center p-8 text-center">
            <div className="flex h-14 w-14 items-center justify-center rounded-2xl bg-sky-500/15 text-sky-500">
              <FileSpreadsheet className="h-7 w-7" />
            </div>
            <h2 className="mt-4 text-base font-semibold text-[var(--text-primary)]">
              Select a Workbook to Start Editing
            </h2>
            <p className="mt-1.5 max-w-md text-xs leading-relaxed text-[var(--text-muted)]">
              Choose any Master Template or Generated Filing from the left
              explorer to inspect and edit cells or formulas in place — or open
              directly in Excel / LibreOffice and sync changes back to SQLite.
            </p>

            <div className="mt-5 flex flex-wrap items-center justify-center gap-2">
              <button
                type="button"
                onClick={() => openModal("blank")}
                className="inline-flex items-center gap-1.5 rounded-xl bg-sky-600 px-3.5 py-2 text-xs font-semibold text-white hover:bg-sky-500"
              >
                <FilePlus2 className="h-3.5 w-3.5" />
                + New Blank .xlsx
              </button>
              <button
                type="button"
                onClick={() => openModal("import")}
                className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3.5 py-2 text-xs font-semibold text-[var(--text-primary)] hover:border-[var(--border-active)]"
              >
                <Upload className="h-3.5 w-3.5 text-emerald-500" />
                Import .xlsx
              </button>
            </div>

            {templateFiles.length > 0 && (
              <div className="mt-6 w-full max-w-lg">
                <p className="mb-2 text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                  Quick-Open Master Templates
                </p>
                <div className="flex flex-wrap justify-center gap-1.5">
                  {templateFiles.slice(0, 5).map((tpl) => (
                    <button
                      key={tpl.rel_path}
                      type="button"
                      onClick={() => requestSelectFile(tpl.rel_path)}
                      className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/70 px-2.5 py-1.5 text-[11px] font-medium text-[var(--text-secondary)] transition-colors hover:border-sky-500/50 hover:text-sky-500"
                    >
                      <FileSpreadsheet className="h-3 w-3 text-indigo-400" />
                      <span className="max-w-[210px] truncate">
                        {tpl.filename}
                      </span>
                    </button>
                  ))}
                </div>
              </div>
            )}
          </div>
        ) : loadingWorkbook ? (
          <div className="flex flex-1 flex-col items-center justify-center gap-3 p-8 text-xs text-[var(--text-muted)]">
            <Loader2 className="h-6 w-6 text-sky-500 motion-safe:animate-spin" />
            <span>
              Reading sheets &amp; formulas from{" "}
              <strong className="font-mono-num text-[var(--text-primary)]">
                {activeRelPath}
              </strong>
              ...
            </span>
          </div>
        ) : workbookError || !workbook ? (
          <div className="flex flex-1 flex-col items-center justify-center p-8 text-center">
            <div className="flex h-12 w-12 items-center justify-center rounded-2xl bg-rose-500/15 text-rose-500">
              <AlertCircle className="h-6 w-6" />
            </div>
            <h3 className="mt-3 text-sm font-semibold text-[var(--text-primary)]">
              Unable to Read Workbook
            </h3>
            <p className="mt-1.5 max-w-md rounded-xl border border-rose-500/30 bg-rose-500/10 px-3.5 py-2 text-xs text-rose-500">
              {workbookError ?? "Unknown workbook error."}
            </p>
            <p className="mt-2 max-w-md text-[11px] text-[var(--text-muted)]">
              If this workbook is currently open and locked in Microsoft Excel
              or LibreOffice, close it there and click Retry Read.
            </p>
            <div className="mt-4 flex items-center gap-2">
              <button
                type="button"
                onClick={() => void openWorkbookDirect(activeRelPath)}
                className="inline-flex items-center gap-1.5 rounded-xl bg-sky-600 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-sky-500"
              >
                <RefreshCw className="h-3.5 w-3.5" />
                Retry Read
              </button>
              <button
                type="button"
                onClick={() => void handleOpenExternalClick()}
                className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3.5 py-1.5 text-xs font-semibold text-[var(--text-primary)] hover:border-[var(--border-active)]"
              >
                <ExternalLink className="h-3.5 w-3.5 text-emerald-500" />
                Open in Excel / LibreOffice
              </button>
            </div>
          </div>
        ) : (
          <XlsxGridEditor
            workbook={workbook}
            activeSheetIndex={activeSheetIndex}
            onSelectSheet={setActiveSheetIndex}
            pendingEdits={pendingEdits}
            onCellEdit={handleCellEdit}
            onDiscardChanges={() => setPendingEdits({})}
            showFormulas={showFormulas}
            onToggleFormulas={() => setShowFormulas((v) => !v)}
            extraRows={currentExtraRows}
            extraCols={currentExtraCols}
            onAddRow={handleAddRow}
            onAddColumn={handleAddColumn}
          />
        )}
      </section>

      {/* New Blank / Duplicate / Import Modal */}
      {modalMode && (
        <div className="fixed inset-0 z-50 flex items-center justify-center p-4">
          <div
            className="fixed inset-0 bg-black/50"
            onClick={() => !modalSubmitting && setModalMode(null)}
          />
          <div className="surface-card relative z-10 w-full max-w-md overflow-hidden rounded-2xl shadow-2xl">
            <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-5 py-4">
              <div>
                <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                  {modalMode === "blank"
                    ? "Create New Blank .xlsx"
                    : modalMode === "duplicate"
                      ? "Duplicate Selected .xlsx"
                      : "Import .xlsx Workbook"}
                </h3>
                <p className="text-[11px] text-[var(--text-muted)]">
                  {modalMode === "blank"
                    ? "Creates a clean OOXML workbook ready for editing."
                    : modalMode === "duplicate"
                      ? "Clones all sheets, styles, formulas & logos into a new workbook."
                      : "Reads a local .xlsx file into your FerroDesk workspace."}
                </p>
              </div>
              <button
                type="button"
                disabled={modalSubmitting}
                onClick={() => setModalMode(null)}
                className="rounded-lg p-1.5 text-[var(--text-muted)] hover:bg-[var(--bg-surface-elevated)] hover:text-[var(--text-primary)]"
                aria-label="Close modal"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <form
              onSubmit={(e) => void handleModalSubmit(e)}
              className="space-y-4 p-5"
            >
              {modalError && (
                <div className="rounded-xl border border-rose-500/40 bg-rose-500/10 px-3 py-2 text-xs text-rose-500">
                  {modalError}
                </div>
              )}

              {/* Mode Toggle between Blank & Duplicate */}
              {modalMode !== "import" && (
                <div className="grid grid-cols-2 gap-1.5 rounded-xl bg-[var(--bg-surface-elevated)] p-1">
                  <button
                    type="button"
                    onClick={() => openModal("blank")}
                    className={`rounded-lg py-1.5 text-xs font-semibold transition-colors ${
                      modalMode === "blank"
                        ? "bg-[var(--bg-surface)] text-sky-600 shadow-xs dark:text-sky-300"
                        : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                    }`}
                  >
                    + New Blank .xlsx
                  </button>
                  <button
                    type="button"
                    disabled={files.length === 0}
                    onClick={() => openModal("duplicate")}
                    className={`rounded-lg py-1.5 text-xs font-semibold transition-colors disabled:opacity-40 ${
                      modalMode === "duplicate"
                        ? "bg-[var(--bg-surface)] text-sky-600 shadow-xs dark:text-sky-300"
                        : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                    }`}
                  >
                    + Duplicate Existing
                  </button>
                </div>
              )}

              {/* Source Workbook Picker for Duplicate */}
              {modalMode === "duplicate" && (
                <div>
                  <label className="mb-1.5 block text-xs font-medium text-[var(--text-secondary)]">
                    Copy From Workbook
                  </label>
                  <select
                    value={modalSourceRelPath}
                    onChange={(e) => {
                      const val = e.target.value;
                      setModalSourceRelPath(val);
                      const found = files.find((f) => f.rel_path === val);
                      if (found && !modalFilename.trim()) {
                        setModalFilename(
                          `${found.filename.replace(/\.xlsx$/i, "")}_Copy.xlsx`
                        );
                      }
                    }}
                    className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-xs text-[var(--text-primary)] focus:border-[var(--border-active)] focus:outline-none"
                  >
                    <option value="" disabled>
                      Select source workbook...
                    </option>
                    {files.map((f) => (
                      <option key={f.rel_path} value={f.rel_path}>
                        {f.rel_path}
                      </option>
                    ))}
                  </select>
                </div>
              )}

              {/* HTML File Picker for Import */}
              {modalMode === "import" && (
                <div>
                  <label className="mb-1.5 block text-xs font-medium text-[var(--text-secondary)]">
                    Select `.xlsx` File
                  </label>
                  <input
                    ref={importInputRef}
                    type="file"
                    accept=".xlsx,application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
                    onChange={(e) => {
                      const picked = e.target.files?.[0] ?? null;
                      setImportFileObj(picked);
                      if (picked) {
                        setModalFilename(picked.name);
                      }
                    }}
                    className="hidden"
                  />
                  <button
                    type="button"
                    onClick={() => importInputRef.current?.click()}
                    className="flex w-full items-center justify-between gap-3 rounded-xl border border-dashed border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/60 px-3.5 py-3 text-left transition-colors hover:border-sky-500/60"
                  >
                    <div className="flex min-w-0 items-center gap-2.5">
                      <Upload className="h-4 w-4 shrink-0 text-emerald-500" />
                      <div className="min-w-0">
                        <p className="truncate text-xs font-semibold text-[var(--text-primary)]">
                          {importFileObj
                            ? importFileObj.name
                            : "Click to pick an .xlsx file"}
                        </p>
                        <p className="font-mono-num text-[10px] text-[var(--text-muted)]">
                          {importFileObj
                            ? formatFileSize(importFileObj.size)
                            : "Standard Excel OOXML (.xlsx) workbook"}
                        </p>
                      </div>
                    </div>
                    <span className="shrink-0 rounded-lg bg-sky-500/15 px-2 py-1 text-[10px] font-semibold text-sky-600 dark:text-sky-300">
                      Browse
                    </span>
                  </button>
                </div>
              )}

              {/* Target Folder Dropdown */}
              <div>
                <label className="mb-1.5 block text-xs font-medium text-[var(--text-secondary)]">
                  Target Workspace Folder
                </label>
                <select
                  value={modalFolder}
                  onChange={(e) => setModalFolder(e.target.value)}
                  className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-xs text-[var(--text-primary)] focus:border-[var(--border-active)] focus:outline-none"
                >
                  {STUDIO_FOLDERS.map((folder) => (
                    <option key={folder.value} value={folder.value}>
                      {folder.label}
                    </option>
                  ))}
                </select>
              </div>

              {/* Filename Input */}
              <div>
                <label className="mb-1.5 block text-xs font-medium text-[var(--text-secondary)]">
                  Filename
                </label>
                <input
                  type="text"
                  value={modalFilename}
                  onChange={(e) => setModalFilename(e.target.value)}
                  placeholder="e.g. Custom_Quotation_Template.xlsx"
                  className="font-mono-num w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-xs text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--border-active)] focus:outline-none"
                />
                <p className="mt-1 text-[10px] text-[var(--text-muted)]">
                  `.xlsx` extension is appended automatically if omitted.
                </p>
              </div>

              <div className="flex items-center justify-end gap-2 border-t border-[var(--border-subtle)] pt-3">
                <button
                  type="button"
                  disabled={modalSubmitting}
                  onClick={() => setModalMode(null)}
                  className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3.5 py-2 text-xs font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  disabled={modalSubmitting}
                  className="inline-flex items-center gap-1.5 rounded-xl bg-sky-600 px-4 py-2 text-xs font-semibold text-white hover:bg-sky-500 disabled:opacity-50"
                >
                  {modalSubmitting && (
                    <Loader2 className="h-3.5 w-3.5 motion-safe:animate-spin" />
                  )}
                  <span>
                    {modalMode === "blank"
                      ? "Create Workbook"
                      : modalMode === "duplicate"
                        ? "Duplicate Workbook"
                        : "Import Workbook"}
                  </span>
                </button>
              </div>
            </form>
          </div>
        </div>
      )}
    </div>
  );
};
