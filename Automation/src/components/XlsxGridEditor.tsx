import React, {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  Columns3,
  Eye,
  EyeOff,
  Keyboard,
  Plus,
  RotateCcw,
  Rows3,
  Sigma,
  Table2,
} from "lucide-react";

/* ============================================================================
   Shared XLSX Studio IPC Contracts (matches xlsx_studio.rs & tauri.ts)
   ============================================================================ */

export interface XlsxFileEntry {
  rel_path: string;
  filename: string;
  folder: string;
  category: "template" | "filing";
  size_bytes: number;
  modified_at: string;
  sheet_names: string[];
}

export interface XlsxCellData {
  col: number;
  row: number;
  cell_ref: string;
  value: string;
  formula: string | null;
  cell_type: string;
}

export interface XlsxSheetData {
  index: number;
  name: string;
  max_row: number;
  max_col: number;
  cells: XlsxCellData[];
}

export interface XlsxWorkbookData {
  rel_path: string;
  filename: string;
  sheets: XlsxSheetData[];
}

export interface XlsxCellEdit {
  sheet_index: number;
  cell_ref: string;
  value: string;
  is_formula: boolean;
}

/* ============================================================================
   Coordinate & Formula Helpers
   ============================================================================ */

const MIN_VIEWPORT_COLS = 12;
const MIN_VIEWPORT_ROWS = 30;
const INITIAL_ROW_CAP = 200;
const ROW_EXPAND_STEP = 200;

/** Convert 1-based column index to Excel column letters (1 -> A, 27 -> AA). */
export function colIndexToLetter(col: number): string {
  let n = Math.max(1, Math.floor(col));
  let letters = "";
  while (n > 0) {
    const rem = (n - 1) % 26;
    letters = String.fromCharCode(65 + rem) + letters;
    n = Math.floor((n - 1) / 26);
  }
  return letters;
}

/** Convert Excel column letters to 1-based column index (A -> 1, AA -> 27). */
export function letterToColIndex(letters: string): number {
  let col = 0;
  const upper = letters.toUpperCase();
  for (let i = 0; i < upper.length; i += 1) {
    const code = upper.charCodeAt(i);
    if (code < 65 || code > 90) return 0;
    col = col * 26 + (code - 64);
  }
  return col;
}

/** Build an Excel cell reference from 1-based row and col (e.g. (15, 3) -> "C15"). */
export function makeCellRef(row: number, col: number): string {
  return `${colIndexToLetter(col)}${row}`;
}

/** Parse an Excel cell reference like "C15" into 1-based { row, col }. */
export function parseCellRef(
  cellRef: string
): { row: number; col: number } | null {
  const match = /^([A-Za-z]+)(\d+)$/.exec(cellRef.trim());
  if (!match) return null;
  const col = letterToColIndex(match[1]);
  const row = Number.parseInt(match[2], 10);
  if (col < 1 || !Number.isFinite(row) || row < 1) return null;
  return { row, col };
}

/** Stable dictionary key for pendingEdits across multi-sheet workbooks. */
export function makeCellEditKey(sheetIndex: number, cellRef: string): string {
  return `${sheetIndex}!${cellRef.toUpperCase()}`;
}

/** Normalize formula string without leading "=". */
export function stripLeadingEquals(formula: string): string {
  const trimmed = formula.trim();
  return trimmed.startsWith("=") ? trimmed.slice(1).trim() : trimmed;
}

/** Format a cell's editable input string (prefixed with "=" if formula). */
function getEditableText(value: string, formula: string | null): string {
  if (formula !== null && formula.trim().length > 0) {
    return `=${stripLeadingEquals(formula)}`;
  }
  return value;
}

/** Parse user input into XlsxCellEdit. Auto-detects formulas when input starts with "=". */
function parseInputToEdit(
  sheetIndex: number,
  cellRef: string,
  rawInput: string
): XlsxCellEdit {
  const trimmed = rawInput.trim();
  if (trimmed.startsWith("=") && trimmed.length > 1) {
    return {
      sheet_index: sheetIndex,
      cell_ref: cellRef.toUpperCase(),
      value: stripLeadingEquals(trimmed),
      is_formula: true,
    };
  }
  return {
    sheet_index: sheetIndex,
    cell_ref: cellRef.toUpperCase(),
    value: rawInput,
    is_formula: false,
  };
}

/** Heuristic to right-align numeric values in cells for financial readability. */
function isNumericDisplay(value: string, cellType?: string): boolean {
  if (cellType === "n") return true;
  const trimmed = value.trim();
  if (!trimmed) return false;
  return /^-?[\d,]+(\.\d+)?%?$/.test(trimmed);
}

/* ============================================================================
   Component Props
   ============================================================================ */

export interface XlsxGridEditorProps {
  workbook: XlsxWorkbookData;
  activeSheetIndex: number;
  onSelectSheet: (sheetIndex: number) => void;
  pendingEdits: Record<string, XlsxCellEdit>;
  onCellEdit: (edit: XlsxCellEdit) => void;
  onDiscardChanges: () => void;
  showFormulas: boolean;
  onToggleFormulas: () => void;
  extraRows: number;
  extraCols: number;
  onAddRow: () => void;
  onAddColumn: () => void;
}

interface Coord {
  row: number;
  col: number;
}

export const XlsxGridEditor: React.FC<XlsxGridEditorProps> = ({
  workbook,
  activeSheetIndex,
  onSelectSheet,
  pendingEdits,
  onCellEdit,
  onDiscardChanges,
  showFormulas,
  onToggleFormulas,
  extraRows,
  extraCols,
  onAddRow,
  onAddColumn,
}) => {
  const activeSheet = useMemo<XlsxSheetData | null>(() => {
    if (!workbook.sheets.length) return null;
    return (
      workbook.sheets.find((s) => s.index === activeSheetIndex) ??
      workbook.sheets[0]
    );
  }, [workbook.sheets, activeSheetIndex]);

  const currentSheetIndex = activeSheet?.index ?? activeSheetIndex;
  const currentSheetName = activeSheet?.name ?? "Sheet1";

  const [selected, setSelected] = useState<Coord>({ row: 1, col: 1 });
  const [editingCoord, setEditingCoord] = useState<Coord | null>(null);
  const [draftValue, setDraftValue] = useState<string>("");
  const [formulaBarFocused, setFormulaBarFocused] = useState(false);
  const [rowCap, setRowCap] = useState<number>(INITIAL_ROW_CAP);

  const gridContainerRef = useRef<HTMLDivElement | null>(null);
  const inlineInputRef = useRef<HTMLInputElement | null>(null);
  const formulaInputRef = useRef<HTMLInputElement | null>(null);
  const skipNextBlurCommitRef = useRef(false);

  // Reset selection & row cap when switching workbooks or sheets.
  useEffect(() => {
    setSelected({ row: 1, col: 1 });
    setEditingCoord(null);
    setFormulaBarFocused(false);
    setRowCap(INITIAL_ROW_CAP);
  }, [workbook.rel_path, currentSheetIndex]);

  // Index existing cells by "row:col" for O(1) lookup.
  const cellMap = useMemo(() => {
    const map = new Map<string, XlsxCellData>();
    if (!activeSheet) return map;
    for (const cell of activeSheet.cells) {
      if (cell.row >= 1 && cell.col >= 1) {
        map.set(`${cell.row}:${cell.col}`, cell);
      } else {
        const parsed = parseCellRef(cell.cell_ref);
        if (parsed) {
          map.set(`${parsed.row}:${parsed.col}`, {
            ...cell,
            row: parsed.row,
            col: parsed.col,
          });
        }
      }
    }
    return map;
  }, [activeSheet]);

  // Index pending edits for the active sheet by "row:col" and count per sheet for tab badges.
  const {
    activePendingByCoord,
    pendingCountBySheet,
    totalPendingCount,
    maxPendingRow,
    maxPendingCol,
  } = useMemo(() => {
    const byCoord = new Map<string, XlsxCellEdit>();
    const bySheet = new Map<number, number>();
    let maxR = 0;
    let maxC = 0;
    const allEdits = Object.values(pendingEdits);

    for (const edit of allEdits) {
      bySheet.set(edit.sheet_index, (bySheet.get(edit.sheet_index) ?? 0) + 1);
      if (edit.sheet_index === currentSheetIndex) {
        const parsed = parseCellRef(edit.cell_ref);
        if (parsed) {
          byCoord.set(`${parsed.row}:${parsed.col}`, edit);
          if (parsed.row > maxR) maxR = parsed.row;
          if (parsed.col > maxC) maxC = parsed.col;
        }
      }
    }
    return {
      activePendingByCoord: byCoord,
      pendingCountBySheet: bySheet,
      totalPendingCount: allEdits.length,
      maxPendingRow: maxR,
      maxPendingCol: maxC,
    };
  }, [pendingEdits, currentSheetIndex]);

  const totalCols = useMemo(() => {
    const baseCols = Math.max(
      activeSheet?.max_col ?? 0,
      maxPendingCol,
      MIN_VIEWPORT_COLS
    );
    return baseCols + Math.max(0, extraCols);
  }, [activeSheet, extraCols, maxPendingCol]);

  const totalRows = useMemo(() => {
    const baseRows = Math.max(
      activeSheet?.max_row ?? 0,
      maxPendingRow,
      MIN_VIEWPORT_ROWS
    );
    return baseRows + Math.max(0, extraRows);
  }, [activeSheet, extraRows, maxPendingRow]);

  const renderedRows = Math.min(totalRows, rowCap);
  const hiddenRowCount = Math.max(0, totalRows - renderedRows);

  // Compute effective (disk + pending edit overlay) cell state.
  const getEffectiveCell = useCallback(
    (row: number, col: number) => {
      const key = `${row}:${col}`;
      const base = cellMap.get(key);
      const pending = activePendingByCoord.get(key);

      if (pending) {
        const formula = pending.is_formula
          ? stripLeadingEquals(pending.value)
          : null;
        const value = pending.is_formula ? "" : pending.value;
        const cellType = pending.is_formula
          ? "f"
          : isNumericDisplay(value)
            ? "n"
            : "s";
        return {
          base,
          pending,
          value,
          formula,
          cellType,
          isDirty: true,
          hasFormula: formula !== null && formula.length > 0,
        };
      }

      const value = base?.value ?? "";
      const formula =
        base?.formula && base.formula.trim().length > 0
          ? stripLeadingEquals(base.formula)
          : null;
      return {
        base,
        pending: undefined,
        value,
        formula,
        cellType: base?.cell_type ?? "",
        isDirty: false,
        hasFormula: formula !== null && formula.length > 0,
      };
    },
    [cellMap, activePendingByCoord]
  );

  // Sync formula bar draft whenever selection or underlying cell changes.
  const selectedEffective = getEffectiveCell(selected.row, selected.col);
  const selectedCellRef = makeCellRef(selected.row, selected.col);

  useEffect(() => {
    if (!editingCoord && !formulaBarFocused) {
      setDraftValue(
        getEditableText(selectedEffective.value, selectedEffective.formula)
      );
    }
  }, [
    selected.row,
    selected.col,
    selectedEffective.value,
    selectedEffective.formula,
    editingCoord,
    formulaBarFocused,
  ]);

  // Auto-focus inline input when entering edit mode.
  useEffect(() => {
    if (editingCoord && inlineInputRef.current) {
      inlineInputRef.current.focus();
      const len = inlineInputRef.current.value.length;
      inlineInputRef.current.setSelectionRange(len, len);
    }
  }, [editingCoord]);

  // Commit draft to parent only if effective value/formula actually changed.
  const commitDraft = useCallback(
    (coord: Coord, rawText: string) => {
      if (!activeSheet) return;
      const cellRef = makeCellRef(coord.row, coord.col);
      const nextEdit = parseInputToEdit(currentSheetIndex, cellRef, rawText);
      const current = getEffectiveCell(coord.row, coord.col);

      const curIsFormula = current.hasFormula;
      const curFormulaNorm = current.formula
        ? stripLeadingEquals(current.formula)
        : "";
      const nextFormulaNorm = nextEdit.is_formula
        ? stripLeadingEquals(nextEdit.value)
        : "";

      if (curIsFormula === nextEdit.is_formula) {
        if (curIsFormula && curFormulaNorm === nextFormulaNorm) return;
        if (!curIsFormula && current.value === nextEdit.value) return;
      }

      onCellEdit(nextEdit);
    },
    [activeSheet, currentSheetIndex, getEffectiveCell, onCellEdit]
  );

  const scrollCellIntoView = useCallback((row: number, col: number) => {
    const container = gridContainerRef.current;
    if (!container) return;
    const target = container.querySelector<HTMLElement>(
      `[data-cell-coord="${row}:${col}"]`
    );
    target?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, []);

  const moveSelection = useCallback(
    (dRow: number, dCol: number) => {
      setSelected((prev) => {
        const nextRow = Math.min(Math.max(1, prev.row + dRow), renderedRows);
        const nextCol = Math.min(Math.max(1, prev.col + dCol), totalCols);
        requestAnimationFrame(() => scrollCellIntoView(nextRow, nextCol));
        return { row: nextRow, col: nextCol };
      });
    },
    [renderedRows, totalCols, scrollCellIntoView]
  );

  const startEditingCell = useCallback(
    (coord: Coord, initialChar?: string) => {
      setSelected(coord);
      setEditingCoord(coord);
      if (initialChar !== undefined) {
        setDraftValue(initialChar);
      } else {
        const eff = getEffectiveCell(coord.row, coord.col);
        setDraftValue(getEditableText(eff.value, eff.formula));
      }
    },
    [getEffectiveCell]
  );

  const cancelEditing = useCallback(() => {
    skipNextBlurCommitRef.current = true;
    setEditingCoord(null);
    setFormulaBarFocused(false);
    const eff = getEffectiveCell(selected.row, selected.col);
    setDraftValue(getEditableText(eff.value, eff.formula));
    requestAnimationFrame(() => gridContainerRef.current?.focus());
  }, [getEffectiveCell, selected.row, selected.col]);

  const handleCellClick = useCallback(
    (row: number, col: number) => {
      if (
        editingCoord &&
        (editingCoord.row !== row || editingCoord.col !== col)
      ) {
        commitDraft(editingCoord, draftValue);
        setEditingCoord(null);
      }
      setSelected({ row, col });
      if (!editingCoord || editingCoord.row !== row || editingCoord.col !== col) {
        gridContainerRef.current?.focus();
      }
    },
    [editingCoord, commitDraft, draftValue]
  );

  const handleCellDoubleClick = useCallback(
    (row: number, col: number) => {
      if (
        editingCoord &&
        (editingCoord.row !== row || editingCoord.col !== col)
      ) {
        commitDraft(editingCoord, draftValue);
      }
      startEditingCell({ row, col });
    },
    [editingCoord, commitDraft, draftValue, startEditingCell]
  );

  const handleGridKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLDivElement>) => {
      if (editingCoord || formulaBarFocused) return;

      if (e.key === "ArrowUp") {
        e.preventDefault();
        moveSelection(-1, 0);
        return;
      }
      if (e.key === "ArrowDown") {
        e.preventDefault();
        moveSelection(1, 0);
        return;
      }
      if (e.key === "ArrowLeft") {
        e.preventDefault();
        moveSelection(0, -1);
        return;
      }
      if (e.key === "ArrowRight") {
        e.preventDefault();
        moveSelection(0, 1);
        return;
      }
      if (e.key === "Tab") {
        e.preventDefault();
        moveSelection(0, e.shiftKey ? -1 : 1);
        return;
      }
      if (e.key === "Enter" || e.key === "F2") {
        e.preventDefault();
        startEditingCell(selected);
        return;
      }
      if (e.key === "Delete" || e.key === "Backspace") {
        e.preventDefault();
        commitDraft(selected, "");
        return;
      }

      // Direct typing enters inline edit mode immediately.
      if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
        e.preventDefault();
        startEditingCell(selected, e.key);
      }
    },
    [
      editingCoord,
      formulaBarFocused,
      moveSelection,
      startEditingCell,
      selected,
      commitDraft,
    ]
  );

  const handleInlineKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLInputElement>) => {
      if (!editingCoord) return;
      if (e.key === "Enter") {
        e.preventDefault();
        skipNextBlurCommitRef.current = true;
        commitDraft(editingCoord, draftValue);
        setEditingCoord(null);
        moveSelection(e.shiftKey ? -1 : 1, 0);
        requestAnimationFrame(() => gridContainerRef.current?.focus());
      } else if (e.key === "Tab") {
        e.preventDefault();
        skipNextBlurCommitRef.current = true;
        commitDraft(editingCoord, draftValue);
        setEditingCoord(null);
        moveSelection(0, e.shiftKey ? -1 : 1);
        requestAnimationFrame(() => gridContainerRef.current?.focus());
      } else if (e.key === "Escape") {
        e.preventDefault();
        cancelEditing();
      }
    },
    [editingCoord, draftValue, commitDraft, moveSelection, cancelEditing]
  );

  const handleInlineBlur = useCallback(() => {
    if (skipNextBlurCommitRef.current) {
      skipNextBlurCommitRef.current = false;
      return;
    }
    if (editingCoord) {
      commitDraft(editingCoord, draftValue);
      setEditingCoord(null);
    }
  }, [editingCoord, commitDraft, draftValue]);

  const handleFormulaBarKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLInputElement>) => {
      if (e.key === "Enter") {
        e.preventDefault();
        skipNextBlurCommitRef.current = true;
        commitDraft(selected, draftValue);
        setFormulaBarFocused(false);
        setEditingCoord(null);
        moveSelection(e.shiftKey ? -1 : 1, 0);
        formulaInputRef.current?.blur();
        requestAnimationFrame(() => gridContainerRef.current?.focus());
      } else if (e.key === "Tab") {
        e.preventDefault();
        skipNextBlurCommitRef.current = true;
        commitDraft(selected, draftValue);
        setFormulaBarFocused(false);
        setEditingCoord(null);
        moveSelection(0, e.shiftKey ? -1 : 1);
        formulaInputRef.current?.blur();
        requestAnimationFrame(() => gridContainerRef.current?.focus());
      } else if (e.key === "Escape") {
        e.preventDefault();
        cancelEditing();
        formulaInputRef.current?.blur();
      }
    },
    [selected, draftValue, commitDraft, moveSelection, cancelEditing]
  );

  const handleFormulaBarBlur = useCallback(() => {
    setFormulaBarFocused(false);
    if (skipNextBlurCommitRef.current) {
      skipNextBlurCommitRef.current = false;
      return;
    }
    commitDraft(selected, draftValue);
  }, [selected, draftValue, commitDraft]);

  const handleAddRowClick = useCallback(() => {
    onAddRow();
    const nextRow = totalRows + 1;
    if (nextRow > rowCap) {
      setRowCap(nextRow);
    }
    setSelected({ row: nextRow, col: 1 });
    requestAnimationFrame(() => scrollCellIntoView(nextRow, 1));
  }, [onAddRow, totalRows, rowCap, scrollCellIntoView]);

  const handleAddColumnClick = useCallback(() => {
    onAddColumn();
    const nextCol = totalCols + 1;
    setSelected((prev) => ({ row: prev.row, col: nextCol }));
    requestAnimationFrame(() => scrollCellIntoView(selected.row, nextCol));
  }, [onAddColumn, totalCols, selected.row, scrollCellIntoView]);

  const colIndices = useMemo(
    () => Array.from({ length: totalCols }, (_, i) => i + 1),
    [totalCols]
  );
  const rowIndices = useMemo(
    () => Array.from({ length: renderedRows }, (_, i) => i + 1),
    [renderedRows]
  );

  const isDraftFormula = draftValue.trim().startsWith("=");

  if (!activeSheet) {
    return (
      <div className="flex flex-1 items-center justify-center p-8 text-xs text-[var(--text-muted)]">
        This workbook contains no readable worksheets.
      </div>
    );
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
      {/* Top Worksheet Tab Bar with Sheet Cell Count Indicators */}
      <div className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/85 px-3 py-1.5">
        <div className="scroll-region-x flex min-w-0 flex-1 items-center gap-1">
          {workbook.sheets.map((sheet) => {
            const isActive = sheet.index === currentSheetIndex;
            const sheetDirtyCount = pendingCountBySheet.get(sheet.index) ?? 0;
            return (
              <button
                key={`${sheet.index}-${sheet.name}`}
                type="button"
                onClick={() => {
                  if (editingCoord) {
                    commitDraft(editingCoord, draftValue);
                    setEditingCoord(null);
                  }
                  onSelectSheet(sheet.index);
                }}
                className={`inline-flex shrink-0 items-center gap-1.5 rounded-lg border px-2.5 py-1 text-xs font-medium transition-colors ${
                  isActive
                    ? "border-[var(--border-active)] bg-[var(--bg-surface)] font-semibold text-sky-600 shadow-xs dark:text-sky-300"
                    : "border-transparent text-[var(--text-secondary)] hover:bg-[var(--bg-surface)]/70 hover:text-[var(--text-primary)]"
                }`}
              >
                <Table2 className="h-3.5 w-3.5 opacity-75" />
                <span>{sheet.name}</span>
                <span
                  className="font-mono-num rounded-md bg-[var(--bg-surface-elevated)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--text-muted)]"
                  title={`${sheet.cells.length} populated cell(s) on ${sheet.name}`}
                >
                  {sheet.cells.length}
                </span>
                {sheetDirtyCount > 0 && (
                  <span
                    className="font-mono-num inline-flex h-4 min-w-[1rem] items-center justify-center rounded-full bg-amber-500/20 px-1 text-[10px] font-semibold text-amber-600 dark:text-amber-300"
                    title={`${sheetDirtyCount} unsaved edit(s) in ${sheet.name}`}
                  >
                    {sheetDirtyCount}
                  </span>
                )}
              </button>
            );
          })}
        </div>

        <span className="font-mono-num hidden shrink-0 text-[11px] text-[var(--text-muted)] sm:inline">
          {totalRows}r × {totalCols}c
        </span>
      </div>

      {/* Excel-Style Formula / Cell Address Bar + Grid Action Controls */}
      <div className="flex flex-wrap items-center gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/55 px-3 py-2">
        {/* Selected Cell Address Pill */}
        <div
          className="font-mono-num flex h-8 min-w-[4.25rem] items-center justify-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-xs font-semibold text-sky-600 dark:text-sky-300"
          title={`Active cell: ${currentSheetName}!${selectedCellRef}`}
        >
          <span>{selectedCellRef}</span>
          {selectedEffective.isDirty && (
            <span
              className="h-1.5 w-1.5 rounded-full bg-amber-400"
              title="Unsaved edit"
            />
          )}
        </div>

        {/* Formula Input */}
        <div
          className={`flex h-8 min-w-[200px] flex-1 items-center gap-2 rounded-lg border bg-[var(--bg-surface)] px-2.5 transition-colors ${
            formulaBarFocused || isDraftFormula
              ? "border-[var(--border-active)] ring-1 ring-sky-500/20"
              : "border-[var(--border-subtle)]"
          }`}
        >
          <span
            className={`inline-flex items-center gap-0.5 rounded px-1 py-0.5 font-mono text-[11px] font-bold italic select-none ${
              isDraftFormula || selectedEffective.hasFormula
                ? "bg-indigo-500/15 text-indigo-600 dark:text-indigo-300"
                : "text-[var(--text-muted)]"
            }`}
            title="Start with '=' for Excel formulas (e.g. =SUM(F15:F25))"
          >
            <Sigma className="h-3 w-3" />
            fx
          </span>
          <input
            ref={formulaInputRef}
            type="text"
            value={draftValue}
            onFocus={() => setFormulaBarFocused(true)}
            onChange={(e) => setDraftValue(e.target.value)}
            onKeyDown={handleFormulaBarKeyDown}
            onBlur={handleFormulaBarBlur}
            placeholder="Enter value, number, or =SUM(...)"
            aria-label={`Formula bar for cell ${selectedCellRef}`}
            className={`w-full bg-transparent text-xs text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none ${
              isDraftFormula
                ? "font-mono-num text-indigo-600 dark:text-indigo-300"
                : ""
            }`}
          />
          {selectedEffective.hasFormula &&
            !showFormulas &&
            !formulaBarFocused &&
            selectedEffective.value && (
              <span
                className="font-mono-num hidden shrink-0 rounded bg-emerald-500/10 px-1.5 py-0.5 text-[10px] font-medium text-emerald-600 sm:inline-block dark:text-emerald-300"
                title="Cached value from spreadsheet"
              >
                = {selectedEffective.value}
              </span>
            )}
        </div>

        {/* Grid Toolbar Actions */}
        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={handleAddRowClick}
            className="inline-flex h-8 items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-xs font-medium text-[var(--text-secondary)] transition-colors hover:border-[var(--border-active)] hover:text-sky-600 dark:hover:text-sky-300"
            title="Append a new editable row to this sheet"
          >
            <Plus className="h-3 w-3" />
            <Rows3 className="h-3.5 w-3.5" />
            <span>Add Row</span>
          </button>

          <button
            type="button"
            onClick={handleAddColumnClick}
            className="inline-flex h-8 items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-xs font-medium text-[var(--text-secondary)] transition-colors hover:border-[var(--border-active)] hover:text-sky-600 dark:hover:text-sky-300"
            title="Append a new editable column to this sheet"
          >
            <Plus className="h-3 w-3" />
            <Columns3 className="h-3.5 w-3.5" />
            <span>Add Column</span>
          </button>

          <button
            type="button"
            onClick={onToggleFormulas}
            className={`inline-flex h-8 items-center gap-1.5 rounded-lg border px-2.5 text-xs font-medium transition-colors ${
              showFormulas
                ? "border-indigo-500/50 bg-indigo-500/15 text-indigo-600 dark:text-indigo-300"
                : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:border-[var(--border-active)] hover:text-[var(--text-primary)]"
            }`}
            title="Switch between showing raw Excel formulas and computed values"
          >
            {showFormulas ? (
              <Eye className="h-3.5 w-3.5" />
            ) : (
              <EyeOff className="h-3.5 w-3.5" />
            )}
            <span>{showFormulas ? "Show Values" : "Show Formulas"}</span>
          </button>

          <button
            type="button"
            disabled={totalPendingCount === 0}
            onClick={() => {
              setEditingCoord(null);
              setFormulaBarFocused(false);
              onDiscardChanges();
            }}
            className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-amber-500/35 bg-amber-500/10 px-2.5 text-xs font-medium text-amber-600 transition-colors hover:bg-amber-500/20 disabled:cursor-not-allowed disabled:opacity-40 dark:text-amber-300"
            title="Discard all unsaved edits across every worksheet"
          >
            <RotateCcw className="h-3.5 w-3.5" />
            <span className="hidden xl:inline">Discard Unsaved Changes</span>
            <span className="xl:hidden">Discard</span>
          </button>

          <span
            className="hidden items-center gap-1 pl-1 text-[10px] text-[var(--text-muted)] 2xl:inline-flex"
            title="Arrows navigate • Double-click or type to edit • Enter commits & moves down • Tab moves right • Esc cancels"
          >
            <Keyboard className="h-3 w-3" />
            Enter ↓ · Tab → · Esc
          </span>
        </div>
      </div>

      {/* Main Scrollable Spreadsheet Grid */}
      <div
        ref={gridContainerRef}
        tabIndex={0}
        onKeyDown={handleGridKeyDown}
        style={{ touchAction: "pan-x pan-y" }}
        className="scroll-region-y !overflow-x-auto relative min-h-0 flex-1 bg-[var(--bg-surface)] outline-none"
      >
        <table className="w-max min-w-full border-separate border-spacing-0 text-xs select-none">
          <thead>
            <tr>
              {/* Sticky Top-Left Corner */}
              <th
                className="sticky top-0 left-0 z-30 h-7 w-11 min-w-[2.75rem] border-r border-b border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] text-center text-[10px] font-semibold text-[var(--text-muted)]"
                aria-label="Grid corner"
              >
                #
              </th>
              {colIndices.map((col) => {
                const isSelectedCol = selected.col === col;
                return (
                  <th
                    key={col}
                    onClick={() => handleCellClick(1, col)}
                    className={`sticky top-0 z-20 h-7 min-w-[7.5rem] max-w-[16rem] cursor-pointer border-r border-b border-[var(--border-subtle)] px-2 text-center font-mono text-[11px] font-semibold transition-colors ${
                      isSelectedCol
                        ? "bg-sky-500/15 text-sky-600 dark:text-sky-300"
                        : "bg-[var(--bg-surface-elevated)] text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                    }`}
                  >
                    {colIndexToLetter(col)}
                  </th>
                );
              })}
            </tr>
          </thead>

          <tbody>
            {rowIndices.map((row) => {
              const isSelectedRow = selected.row === row;
              return (
                <tr key={row}>
                  {/* Sticky Row Number */}
                  <td
                    onClick={() => handleCellClick(row, 1)}
                    className={`font-mono-num sticky left-0 z-10 h-7 w-11 min-w-[2.75rem] cursor-pointer border-r border-b border-[var(--border-subtle)] px-1.5 text-center text-[11px] font-medium transition-colors ${
                      isSelectedRow
                        ? "bg-sky-500/15 font-semibold text-sky-600 dark:text-sky-300"
                        : "bg-[var(--bg-surface-elevated)] text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                    }`}
                  >
                    {row}
                  </td>

                  {colIndices.map((col) => {
                    const isSelected =
                      selected.row === row && selected.col === col;
                    const isEditing =
                      editingCoord?.row === row && editingCoord?.col === col;
                    const eff = getEffectiveCell(row, col);

                    const displayText = (() => {
                      if (eff.hasFormula) {
                        const formulaText = `=${stripLeadingEquals(eff.formula!)}`;
                        if (showFormulas) return formulaText;
                        return eff.value !== "" ? eff.value : formulaText;
                      }
                      return eff.value;
                    })();

                    const numericAlign =
                      !showFormulas &&
                      !eff.hasFormula &&
                      isNumericDisplay(displayText, eff.cellType);
                    const formulaNumericAlign =
                      !showFormulas &&
                      eff.hasFormula &&
                      eff.value !== "" &&
                      isNumericDisplay(eff.value, eff.cellType);

                    return (
                      <td
                        key={col}
                        data-cell-coord={`${row}:${col}`}
                        onClick={() => handleCellClick(row, col)}
                        onDoubleClick={() => handleCellDoubleClick(row, col)}
                        className={`relative h-7 min-w-[7.5rem] max-w-[16rem] cursor-cell border-r border-b border-[var(--border-subtle)]/75 p-0 align-middle transition-colors ${
                          eff.isDirty
                            ? "bg-amber-500/10 ring-1 ring-inset ring-amber-400/60"
                            : isSelected
                              ? "bg-sky-500/[0.07]"
                              : "bg-[var(--bg-surface)] hover:bg-[var(--bg-surface-elevated)]/55"
                        } ${
                          isSelected && !isEditing
                            ? "z-[5] ring-2 ring-inset ring-sky-500 dark:ring-sky-400"
                            : ""
                        }`}
                      >
                        {isEditing ? (
                          <input
                            ref={inlineInputRef}
                            type="text"
                            value={draftValue}
                            onChange={(e) => setDraftValue(e.target.value)}
                            onKeyDown={handleInlineKeyDown}
                            onBlur={handleInlineBlur}
                            aria-label={`Edit cell ${makeCellRef(row, col)}`}
                            className={`h-full w-full bg-[var(--bg-surface)] px-2 text-xs text-[var(--text-primary)] ring-2 ring-inset ring-sky-500 outline-none ${
                              draftValue.trim().startsWith("=")
                                ? "font-mono-num text-indigo-600 dark:text-indigo-300"
                                : ""
                            }`}
                          />
                        ) : (
                          <div
                            className={`flex h-7 w-full items-center px-2 ${
                              numericAlign || formulaNumericAlign
                                ? "font-mono-num justify-end"
                                : "justify-start"
                            }`}
                            title={
                              eff.hasFormula
                                ? `Formula: =${stripLeadingEquals(eff.formula!)}${
                                    eff.value ? ` (Value: ${eff.value})` : ""
                                  }`
                                : displayText || undefined
                            }
                          >
                            <span
                              className={`truncate ${
                                eff.hasFormula &&
                                (showFormulas || eff.value === "")
                                  ? "font-mono-num text-indigo-600 dark:text-indigo-300"
                                  : "text-[var(--text-primary)]"
                              }`}
                            >
                              {displayText}
                            </span>

                            {/* Subtle Formula Indicator */}
                            {eff.hasFormula && (
                              <span
                                className="pointer-events-none ml-1 shrink-0 rounded bg-indigo-500/15 px-1 text-[9px] font-bold italic text-indigo-600 dark:text-indigo-300"
                                aria-hidden="true"
                              >
                                fx
                              </span>
                            )}

                            {/* Subtle Unsaved Accent Dot */}
                            {eff.isDirty && (
                              <span
                                className="pointer-events-none absolute top-0.5 right-0.5 h-1.5 w-1.5 rounded-full bg-amber-400"
                                aria-hidden="true"
                              />
                            )}
                          </div>
                        )}
                      </td>
                    );
                  })}
                </tr>
              );
            })}
          </tbody>
        </table>

        {/* Safe Row-Cap Expand Banner for Large Sheets */}
        {hiddenRowCount > 0 && (
          <div className="sticky left-0 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-4 py-2.5 text-xs">
            <span className="text-[var(--text-secondary)]">
              Showing{" "}
              <strong className="font-mono-num text-[var(--text-primary)]">
                {renderedRows}
              </strong>{" "}
              of{" "}
              <strong className="font-mono-num text-[var(--text-primary)]">
                {totalRows}
              </strong>{" "}
              rows (capped for smooth editing).
            </span>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() =>
                  setRowCap((prev) =>
                    Math.min(totalRows, prev + ROW_EXPAND_STEP)
                  )
                }
                className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1 text-[11px] font-semibold text-[var(--text-primary)] transition-colors hover:border-sky-500/50 hover:text-sky-500"
              >
                + Show {Math.min(ROW_EXPAND_STEP, hiddenRowCount)} More
              </button>
              <button
                type="button"
                onClick={() => setRowCap(totalRows)}
                className="rounded-lg bg-sky-500/15 px-2.5 py-1 text-[11px] font-semibold text-sky-600 transition-colors hover:bg-sky-500/25 dark:text-sky-300"
              >
                Show All ({totalRows})
              </button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
};
