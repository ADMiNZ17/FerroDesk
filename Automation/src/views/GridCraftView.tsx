import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  AlignCenter,
  AlignLeft,
  AlignRight,
  AlignVerticalJustifyCenter,
  AlignVerticalJustifyEnd,
  AlignVerticalJustifyStart,
  ArrowDownAZ,
  ArrowUpZA,
  BarChart3,
  Bold,
  Calculator,
  Check,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Clipboard,
  Columns3,
  Combine,
  Copy,
  CopyPlus,
  Database,
  Eraser,
  ExternalLink,
  Eye,
  EyeOff,
  FilePlus2,
  FileSpreadsheet,
  FileText,
  Filter,
  FolderOpen,
  GitBranch,
  Grid3X3,
  Highlighter,
  Home,
  Image as ImageIcon,
  ImagePlus,
  IndentDecrease,
  IndentIncrease,
  Info,
  Italic,
  LayoutGrid,
  LayoutTemplate,
  Link2,
  Loader2,
  Lock,
  MessageSquarePlus,
  Minus,
  Moon,
  PaintBucket,
  Paintbrush,
  Palette,
  PanelLeftClose,
  PanelLeftOpen,
  PieChart as PieChartIcon,
  Plus,
  Printer,
  Redo2,
  RefreshCw,
  Replace,
  Rows3,
  Save,
  Scissors,
  Search,
  ShieldCheck,
  Sigma,
  Snowflake,
  Sparkles,
  SplitSquareHorizontal,
  Strikethrough,
  Sun,
  Table2,
  Trash2,
  Type,
  Underline,
  Undo2,
  Unlock,
  Upload,
  WrapText,
  X,
} from "lucide-react";
import {
  Bar,
  BarChart,
  CartesianGrid,
  Cell as RechartsCell,
  Legend,
  Line,
  LineChart,
  Pie,
  PieChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import {
  addXlsxSheet,
  createXlsxFile,
  gridcraftEvaluateWorkbook,
  gridcraftFillDown,
  gridcraftGetMeta,
  importXlsxFile,
  listXlsxFiles,
  openExternalUrl,
  openWorkspaceFile,
  readXlsxWorkbook,
  saveXlsxEdits,
  saveXlsxImages,
  syncXlsxToDatabase,
} from "../lib/tauri";
import type {
  GridCraftMeta,
  XlsxBorderEdge,
  XlsxCellData,
  XlsxCellEdit,
  XlsxCellStyle,
  XlsxCellStyleOverride,
  XlsxFileEntry,
  XlsxImageSaveItem,
  XlsxMergeRange,
  XlsxSheetData,
  XlsxSheetImage,
  XlsxWorkbookData,
} from "../types/app";

interface GridCraftViewProps {
  initialFilePath?: string | null;
  onNotify: (msg: string, isError?: boolean) => void;
  onDatabaseSynced?: () => void;
}

type RibbonTab =
  | "home"
  | "insert"
  | "draw"
  | "page_layout"
  | "formulas"
  | "data"
  | "review"
  | "view"
  | "automate";

type ViewMode = "normal" | "page_layout" | "page_break";
type CondFormatMode =
  | "none"
  | "gt_zero"
  | "negative"
  | "top_values"
  | "data_bars"
  | "duplicates"
  | "text_contains";

type ContextMenuState =
  | { kind: "cell"; x: number; y: number; row: number; col: number; ref: string }
  | { kind: "row"; x: number; y: number; row: number }
  | { kind: "col"; x: number; y: number; col: number }
  | { kind: "sheet"; x: number; y: number; sheetIdx: number; sheetName: string }
  | { kind: "image"; x: number; y: number; imageId: string };

interface ValidationRule {
  type: "list" | "number";
  options?: string[];
  min?: number;
  max?: number;
}

const PIE_COLORS = ["#107C41", "#1F6E8C", "#D96B27", "#7C3AED", "#DB2777", "#0284C7", "#CA8A04", "#059669"];

interface CellCoord {
  row: number;
  col: number;
}

interface SelectionRange {
  start: CellCoord;
  end: CellCoord;
}

const RIBBON_TABS: Array<{ id: RibbonTab; label: string }> = [
  { id: "home", label: "Home" },
  { id: "insert", label: "Insert" },
  { id: "draw", label: "Draw" },
  { id: "page_layout", label: "Page Layout" },
  { id: "formulas", label: "Formulas" },
  { id: "data", label: "Data" },
  { id: "review", label: "Review" },
  { id: "view", label: "View" },
  { id: "automate", label: "Automate" },
];

const FONT_FAMILIES = ["Calibri", "Segoe UI", "Arial", "Inter", "Consolas"];
const FONT_SIZES = [8, 9, 10, 11, 12, 14, 16, 18, 20, 24];

const FILL_SWATCHES = [
  { label: "No Fill", value: "none" },
  { label: "Soft Yellow", value: "#FEF08A" },
  { label: "Mint Green", value: "#BBF7D0" },
  { label: "Soft Rose", value: "#FECACA" },
  { label: "Sky Tint", value: "#DBEAFE" },
  { label: "Slate Tint", value: "#F1F5F9" },
  { label: "Header Slate", value: "#E2E8F0" },
  { label: "Navy Banner", value: "#1E293B" },
  { label: "Excel Green", value: "#107C41" },
  { label: "Amber Soft", value: "#FDE68A" },
];

const FONT_SWATCHES = [
  { label: "Black", value: "#0F172A" },
  { label: "Slate", value: "#475569" },
  { label: "White", value: "#FFFFFF" },
  { label: "Excel Green", value: "#107C41" },
  { label: "Navy", value: "#1E3A5F" },
  { label: "Red", value: "#DC2626" },
  { label: "Blue", value: "#2563EB" },
  { label: "Amber", value: "#B45309" },
];

const HIGHLIGHTER_COLORS = [
  { label: "Yellow", value: "rgba(254, 240, 138, 0.72)" },
  { label: "Green", value: "rgba(187, 247, 208, 0.72)" },
  { label: "Coral", value: "rgba(254, 202, 202, 0.72)" },
  { label: "Sky", value: "rgba(191, 219, 254, 0.72)" },
];

const NUM_FORMAT_OPTIONS = [
  { label: "General", code: "General" },
  { label: "Number (0.00)", code: "#,##0.00" },
  { label: "Integer (#,##0)", code: "#,##0" },
  { label: "Currency (RM)", code: '"RM "#,##0.00' },
  { label: "Accounting (RM)", code: '"RM "#,##0.00;("RM "#,##0.00);"-"' },
  { label: "Short Date (dd/mm/yyyy)", code: "dd/mm/yyyy" },
  { label: "ISO Date (yyyy-mm-dd)", code: "yyyy-mm-dd" },
  { label: "Percentage (0%)", code: "0%" },
  { label: "Percent (0.00%)", code: "0.00%" },
  { label: "Scientific (0.00E+00)", code: "0.00E+00" },
  { label: "Text (@)", code: "@" },
];

const CELL_STYLE_PRESETS: Array<{ label: string; override: XlsxCellStyleOverride }> = [
  {
    label: "Title",
    override: { bold: true, font_size: 16, font_color: "#1E293B", bg_color: "none" },
  },
  {
    label: "Heading 1",
    override: { bold: true, font_size: 11, font_color: "#FFFFFF", bg_color: "#1E293B" },
  },
  {
    label: "Subheader",
    override: { bold: true, font_size: 10, font_color: "#0F172A", bg_color: "#E2E8F0" },
  },
  {
    label: "Good (Green)",
    override: { font_color: "#166534", bg_color: "#DCFCE7" },
  },
  {
    label: "Bad (Red)",
    override: { font_color: "#991B1B", bg_color: "#FEE2E2" },
  },
  {
    label: "Neutral (Amber)",
    override: { font_color: "#92400E", bg_color: "#FEF3C7" },
  },
  {
    label: "Total Row",
    override: { bold: true, font_color: "#0F172A", bg_color: "#F1F5F9", border_preset: "double_bottom" },
  },
];

const EXCEL_FUNCTIONS_CATALOG: Array<{
  name: string;
  category: "Logical" | "Math & Trig" | "Statistical" | "Text" | "Lookup & Ref" | "Date & Time" | "Info";
  syntax: string;
  snippet: string;
  desc: string;
}> = [
  { name: "IF", category: "Logical", syntax: "IF(test, val_true, val_false)", snippet: '=IF(A1>0,"Yes","No")', desc: "Returns one value if condition is TRUE and another if FALSE" },
  { name: "IFS", category: "Logical", syntax: "IFS(test1, val1, test2, val2)", snippet: '=IFS(A1>=100,"High",A1>=50,"Mid",TRUE,"Low")', desc: "Evaluates multiple conditions in order" },
  { name: "IFERROR", category: "Logical", syntax: "IFERROR(value, fallback)", snippet: "=IFERROR(A1/B1,0)", desc: "Returns fallback if formula evaluates to an error" },
  { name: "AND", category: "Logical", syntax: "AND(cond1, cond2, ...)", snippet: "=AND(A1>0,B1>0)", desc: "TRUE if all arguments are TRUE" },
  { name: "OR", category: "Logical", syntax: "OR(cond1, cond2, ...)", snippet: "=OR(A1>0,B1>0)", desc: "TRUE if any argument is TRUE" },
  { name: "NOT", category: "Logical", syntax: "NOT(logical)", snippet: "=NOT(A1=0)", desc: "Reverses the logical value of its argument" },
  { name: "SUM", category: "Math & Trig", syntax: "SUM(range)", snippet: "=SUM(E10:E34)", desc: "Adds all numbers in a range of cells" },
  { name: "SUMIF", category: "Math & Trig", syntax: "SUMIF(range, criteria, [sum_range])", snippet: '=SUMIF(A1:A10,">0",E1:E10)', desc: "Sums cells specified by a given criteria" },
  { name: "SUMIFS", category: "Math & Trig", syntax: "SUMIFS(sum_range, crit_range1, crit1, ...)", snippet: '=SUMIFS(E1:E10,A1:A10,"Travel",B1:B10,">0")', desc: "Sums cells matching multiple criteria" },
  { name: "SUMPRODUCT", category: "Math & Trig", syntax: "SUMPRODUCT(array1, array2)", snippet: "=SUMPRODUCT(C10:C20,D10:D20)", desc: "Returns the sum of products of corresponding ranges" },
  { name: "ROUND", category: "Math & Trig", syntax: "ROUND(number, num_digits)", snippet: "=ROUND(A1,2)", desc: "Rounds a number to a specified number of digits" },
  { name: "ROUNDUP", category: "Math & Trig", syntax: "ROUNDUP(number, num_digits)", snippet: "=ROUNDUP(A1,2)", desc: "Rounds a number up, away from zero" },
  { name: "ROUNDDOWN", category: "Math & Trig", syntax: "ROUNDDOWN(number, num_digits)", snippet: "=ROUNDDOWN(A1,2)", desc: "Rounds a number down, toward zero" },
  { name: "INT", category: "Math & Trig", syntax: "INT(number)", snippet: "=INT(A1)", desc: "Rounds a number down to the nearest integer" },
  { name: "ABS", category: "Math & Trig", syntax: "ABS(number)", snippet: "=ABS(A1)", desc: "Returns the absolute value of a number" },
  { name: "MOD", category: "Math & Trig", syntax: "MOD(number, divisor)", snippet: "=MOD(A1,2)", desc: "Returns the remainder after division" },
  { name: "POWER", category: "Math & Trig", syntax: "POWER(number, power)", snippet: "=POWER(A1,2)", desc: "Returns a number raised to a power" },
  { name: "SQRT", category: "Math & Trig", syntax: "SQRT(number)", snippet: "=SQRT(A1)", desc: "Returns the positive square root" },
  { name: "AVERAGE", category: "Statistical", syntax: "AVERAGE(range)", snippet: "=AVERAGE(E10:E34)", desc: "Returns the average (arithmetic mean) of arguments" },
  { name: "AVERAGEIF", category: "Statistical", syntax: "AVERAGEIF(range, criteria, [avg_range])", snippet: '=AVERAGEIF(E10:E34,">0")', desc: "Averages cells matching a criteria" },
  { name: "MIN", category: "Statistical", syntax: "MIN(range)", snippet: "=MIN(E10:E34)", desc: "Returns the minimum value in a range" },
  { name: "MAX", category: "Statistical", syntax: "MAX(range)", snippet: "=MAX(E10:E34)", desc: "Returns the maximum value in a range" },
  { name: "COUNT", category: "Statistical", syntax: "COUNT(range)", snippet: "=COUNT(E10:E34)", desc: "Counts cells containing numbers" },
  { name: "COUNTA", category: "Statistical", syntax: "COUNTA(range)", snippet: "=COUNTA(B10:B34)", desc: "Counts non-empty cells" },
  { name: "COUNTIF", category: "Statistical", syntax: "COUNTIF(range, criteria)", snippet: '=COUNTIF(E10:E34,">0")', desc: "Counts cells matching a criteria" },
  { name: "COUNTBLANK", category: "Statistical", syntax: "COUNTBLANK(range)", snippet: "=COUNTBLANK(B10:B34)", desc: "Counts empty cells in a range" },
  { name: "CONCAT", category: "Text", syntax: "CONCAT(text1, text2, ...)", snippet: '=CONCAT(A1," ",B1)', desc: "Combines text from multiple ranges/strings" },
  { name: "CONCATENATE", category: "Text", syntax: "CONCATENATE(text1, text2)", snippet: '=CONCATENATE(A1," - ",B1)', desc: "Joins several text strings into one" },
  { name: "TEXTJOIN", category: "Text", syntax: "TEXTJOIN(delim, ignore_empty, text1, ...)", snippet: '=TEXTJOIN(", ",TRUE,A1:A5)', desc: "Joins text with a delimiter" },
  { name: "LEFT", category: "Text", syntax: "LEFT(text, num_chars)", snippet: "=LEFT(A1,4)", desc: "Returns leftmost characters from text" },
  { name: "RIGHT", category: "Text", syntax: "RIGHT(text, num_chars)", snippet: "=RIGHT(A1,4)", desc: "Returns rightmost characters from text" },
  { name: "MID", category: "Text", syntax: "MID(text, start_num, num_chars)", snippet: "=MID(A1,2,4)", desc: "Extracts substring from middle of text" },
  { name: "LEN", category: "Text", syntax: "LEN(text)", snippet: "=LEN(A1)", desc: "Returns the number of characters in text" },
  { name: "TRIM", category: "Text", syntax: "TRIM(text)", snippet: "=TRIM(A1)", desc: "Removes extra spaces from text" },
  { name: "UPPER", category: "Text", syntax: "UPPER(text)", snippet: "=UPPER(A1)", desc: "Converts text to uppercase" },
  { name: "LOWER", category: "Text", syntax: "LOWER(text)", snippet: "=LOWER(A1)", desc: "Converts text to lowercase" },
  { name: "PROPER", category: "Text", syntax: "PROPER(text)", snippet: "=PROPER(A1)", desc: "Capitalizes the first letter of each word" },
  { name: "SUBSTITUTE", category: "Text", syntax: "SUBSTITUTE(text, old, new)", snippet: '=SUBSTITUTE(A1,"old","new")', desc: "Replaces occurrences of old text with new text" },
  { name: "FIND", category: "Text", syntax: "FIND(find_text, within_text)", snippet: '=FIND("-",A1)', desc: "Case-sensitive search returning position" },
  { name: "SEARCH", category: "Text", syntax: "SEARCH(find_text, within_text)", snippet: '=SEARCH("rm",A1)', desc: "Case-insensitive search returning position" },
  { name: "VALUE", category: "Text", syntax: "VALUE(text)", snippet: "=VALUE(A1)", desc: "Converts a text string representing a number to numeric" },
  { name: "TEXT", category: "Text", syntax: "TEXT(value, format_text)", snippet: '=TEXT(A1,"#,##0.00")', desc: "Formats a number as text using a format code" },
  { name: "VLOOKUP", category: "Lookup & Ref", syntax: "VLOOKUP(lookup, table, col_idx, FALSE)", snippet: "=VLOOKUP(A1,A2:D20,2,FALSE)", desc: "Looks up a value in the first column of a table" },
  { name: "INDEX", category: "Lookup & Ref", syntax: "INDEX(array, row_num, [col_num])", snippet: "=INDEX(B2:B20,1)", desc: "Returns value at specified row and column in a range" },
  { name: "MATCH", category: "Lookup & Ref", syntax: "MATCH(lookup, lookup_array, 0)", snippet: "=MATCH(A1,B2:B20,0)", desc: "Returns relative position of an item in a range" },
  { name: "TODAY", category: "Date & Time", syntax: "TODAY()", snippet: "=TODAY()", desc: "Returns today's date" },
  { name: "NOW", category: "Date & Time", syntax: "NOW()", snippet: "=NOW()", desc: "Returns current date and time" },
  { name: "ISBLANK", category: "Info", syntax: "ISBLANK(value)", snippet: "=ISBLANK(A1)", desc: "TRUE if cell is empty" },
  { name: "ISNUMBER", category: "Info", syntax: "ISNUMBER(value)", snippet: "=ISNUMBER(A1)", desc: "TRUE if value is a number" },
  { name: "ISTEXT", category: "Info", syntax: "ISTEXT(value)", snippet: "=ISTEXT(A1)", desc: "TRUE if value is text" },
  { name: "ISERROR", category: "Info", syntax: "ISERROR(value)", snippet: "=ISERROR(A1)", desc: "TRUE if value is any Excel error" },
];

function colToLetters(col: number): string {
  let n = col;
  let out = "";
  while (n > 0) {
    const r = (n - 1) % 26;
    out = String.fromCharCode(65 + r) + out;
    n = Math.floor((n - 1) / 26);
  }
  return out;
}

function parseCellRef(ref: string): CellCoord | null {
  const m = /^([A-Z]+)(\d+)$/i.exec(ref.trim().replace(/\$/g, ""));
  if (!m) return null;
  const letters = m[1].toUpperCase();
  const row = parseInt(m[2], 10);
  if (!row || row < 1) return null;
  let col = 0;
  for (let i = 0; i < letters.length; i++) {
    col = col * 26 + (letters.charCodeAt(i) - 64);
  }
  return { col, row };
}

function coordToRef(c: CellCoord): string {
  return `${colToLetters(c.col)}${c.row}`;
}

function normalizeSelection(sel: SelectionRange): {
  minRow: number;
  maxRow: number;
  minCol: number;
  maxCol: number;
} {
  return {
    minRow: Math.min(sel.start.row, sel.end.row),
    maxRow: Math.max(sel.start.row, sel.end.row),
    minCol: Math.min(sel.start.col, sel.end.col),
    maxCol: Math.max(sel.start.col, sel.end.col),
  };
}

function selectionToRef(sel: SelectionRange): string {
  const { minRow, maxRow, minCol, maxCol } = normalizeSelection(sel);
  const a = `${colToLetters(minCol)}${minRow}`;
  const b = `${colToLetters(maxCol)}${maxRow}`;
  return a === b ? a : `${a}:${b}`;
}

function editKey(sheetIdx: number, cellRef: string): string {
  return `${sheetIdx}:${cellRef.toUpperCase()}`;
}

function excelSerialToDate(serial: number): string | null {
  if (!Number.isFinite(serial) || serial < 20000 || serial > 90000) return null;
  const utcDays = Math.floor(serial - 25569);
  const d = new Date(utcDays * 86400 * 1000);
  if (Number.isNaN(d.getTime())) return null;
  const dd = String(d.getUTCDate()).padStart(2, "0");
  const mm = String(d.getUTCMonth() + 1).padStart(2, "0");
  const yyyy = d.getUTCFullYear();
  return `${dd}/${mm}/${yyyy}`;
}

function isRmFormat(fmtLower: string): boolean {
  return fmtLower.includes("rm");
}

function formatByNumFmt(raw: string, numFmt?: string | null): string {
  if (!raw) return "";
  if (!numFmt || numFmt === "General" || numFmt === "@") return raw;
  const trimmed = raw.trim();
  if (trimmed.startsWith("#") || trimmed === "TRUE" || trimmed === "FALSE") return raw;

  const cleaned = trimmed.replace(/,/g, "").replace(/^RM\s*/i, "").replace(/^\$\s*/, "");
  const num = Number(cleaned);
  if (!Number.isFinite(num) || cleaned === "") return raw;

  const fmtLower = numFmt.toLowerCase();
  if (
    (fmtLower.includes("dd") || fmtLower.includes("mm") || fmtLower.includes("yy")) &&
    !fmtLower.includes("#") &&
    !fmtLower.includes("0")
  ) {
    const dt = excelSerialToDate(num);
    if (dt) {
      if (fmtLower.startsWith("yyyy")) {
        const [dd, mm, yyyy] = dt.split("/");
        return `${yyyy}-${mm}-${dd}`;
      }
      return dt;
    }
  }

  if (fmtLower.includes("e+")) {
    return num.toExponential(2).toUpperCase();
  }

  if (numFmt.includes("%")) {
    const decMatch = /\.([0#]+)/.exec(numFmt);
    const decimals = decMatch ? decMatch[1].length : 0;
    return `${(num * 100).toFixed(decimals)}%`;
  }

  if (num === 0 && numFmt.includes('"-"')) {
    return isRmFormat(fmtLower) ? "RM -" : "-";
  }

  const isRm = isRmFormat(fmtLower);
  const isDollar = numFmt.includes("$");
  const decMatch = /\.([0#]+)/.exec(numFmt);
  const decimals = decMatch ? decMatch[1].length : isRm || isDollar ? 2 : 0;
  const useGrouping = numFmt.includes(",");
  const absFormatted = Math.abs(num).toLocaleString("en-MY", {
    useGrouping,
    minimumFractionDigits: decimals,
    maximumFractionDigits: decimals,
  });

  const negParen = num < 0 && numFmt.includes("(");
  const signed = negParen
    ? `(${absFormatted})`
    : num < 0
      ? `-${absFormatted}`
      : absFormatted;

  if (isRm) return `RM ${signed}`;
  if (isDollar) return `$ ${signed}`;
  return signed;
}

function borderEdgeToCss(edge?: XlsxBorderEdge | null): string | undefined {
  if (!edge || !edge.style || edge.style === "none") return undefined;
  const col = edge.color || "#334155";
  switch (edge.style.toLowerCase()) {
    case "medium":
      return `2px solid ${col}`;
    case "thick":
      return `3px solid ${col}`;
    case "double":
      return `3px double ${col}`;
    case "dashed":
    case "mediumdashed":
      return `1px dashed ${col}`;
    case "dotted":
      return `1px dotted ${col}`;
    default:
      return `1px solid ${col}`;
  }
}

function isDarkHex(hex?: string | null): boolean {
  if (!hex) return false;
  const clean = hex.replace(/^#/, "");
  if (clean.length !== 6) return false;
  const r = parseInt(clean.slice(0, 2), 16);
  const g = parseInt(clean.slice(2, 4), 16);
  const b = parseInt(clean.slice(4, 6), 16);
  if ([r, g, b].some(Number.isNaN)) return false;
  const lum = 0.299 * r + 0.587 * g + 0.114 * b;
  return lum < 120;
}

function mergeStyleWithOverride(
  base?: XlsxCellStyle | null,
  ov?: XlsxCellStyleOverride | null
): XlsxCellStyle {
  const merged: XlsxCellStyle = { ...(base ?? {}) };
  if (!ov) return merged;
  if (ov.font_name !== undefined && ov.font_name !== null) merged.font_name = ov.font_name;
  if (ov.font_size !== undefined && ov.font_size !== null) merged.font_size = ov.font_size;
  if (ov.bold !== undefined && ov.bold !== null) merged.bold = ov.bold;
  if (ov.italic !== undefined && ov.italic !== null) merged.italic = ov.italic;
  if (ov.underline !== undefined && ov.underline !== null) merged.underline = ov.underline;
  if (ov.strike !== undefined && ov.strike !== null) merged.strike = ov.strike;
  if (ov.font_color !== undefined && ov.font_color !== null) merged.font_color = ov.font_color;
  if (ov.bg_color !== undefined && ov.bg_color !== null) {
    merged.bg_color = ov.bg_color === "none" ? null : ov.bg_color;
  }
  if (ov.h_align !== undefined && ov.h_align !== null) merged.h_align = ov.h_align;
  if (ov.v_align !== undefined && ov.v_align !== null) merged.v_align = ov.v_align;
  if (ov.wrap_text !== undefined && ov.wrap_text !== null) merged.wrap_text = ov.wrap_text;
  if (ov.num_fmt !== undefined && ov.num_fmt !== null) merged.num_fmt = ov.num_fmt;
  if (ov.border_preset) {
    if (ov.border_preset === "none") {
      merged.borders = null;
    } else if (ov.border_preset === "thin") {
      const e = { style: "thin", color: "#94A3B8" };
      merged.borders = { top: e, right: e, bottom: e, left: e };
    } else if (ov.border_preset === "medium") {
      const e = { style: "medium", color: "#1E293B" };
      merged.borders = { top: e, right: e, bottom: e, left: e };
    } else if (ov.border_preset === "double_bottom") {
      merged.borders = {
        top: { style: "thin", color: "#1E293B" },
        bottom: { style: "double", color: "#1E293B" },
      };
    }
  }
  return merged;
}

export const GridCraftView: React.FC<GridCraftViewProps> = ({
  initialFilePath,
  onNotify,
  onDatabaseSynced,
}) => {
  // Workbook & File Drawer state
  const [files, setFiles] = useState<XlsxFileEntry[]>([]);
  const [drawerOpen, setDrawerOpen] = useState(!initialFilePath);
  const [search, setSearch] = useState("");
  const [selectedPath, setSelectedPath] = useState<string | null>(initialFilePath ?? null);
  const [workbook, setWorkbook] = useState<XlsxWorkbookData | null>(null);
  const [activeSheetIdx, setActiveSheetIdx] = useState(0);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [syncing, setSyncing] = useState(false);
  const [addingSheet, setAddingSheet] = useState(false);

  // Canvas & Chrome preferences (DEFAULT: Light Excel-Paper Mode matching Image 7!)
  const [canvasTheme, setCanvasTheme] = useState<"light" | "dark">("light");
  const [autoSave, setAutoSave] = useState(false);
  const [ribbonTab, setRibbonTab] = useState<RibbonTab>("home");
  const [viewMode, setViewMode] = useState<ViewMode>("normal");
  const [zoom, setZoom] = useState(100);
  const [showGridlines, setShowGridlines] = useState(true);
  const [showHeadings, setShowHeadings] = useState(true);
  const [showFormulaBar, setShowFormulaBar] = useState(true);
  const [showFormulas, setShowFormulas] = useState(false);
  const [showPageBreaks, setShowPageBreaks] = useState(false);
  const [pageOrientation, setPageOrientation] = useState<"portrait" | "landscape">("portrait");

  // Selection, Editing & Undo/Redo state
  const [extraRows, setExtraRows] = useState(8);
  const [extraCols, setExtraCols] = useState(4);
  const [pendingEdits, setPendingEdits] = useState<Record<string, XlsxCellEdit>>({});
  const [pendingMerges, setPendingMerges] = useState<Record<number, XlsxMergeRange[]>>({});
  const [undoStack, setUndoStack] = useState<Array<Record<string, XlsxCellEdit>>>([]);
  const [redoStack, setRedoStack] = useState<Array<Record<string, XlsxCellEdit>>>([]);
  const [evalValues, setEvalValues] = useState<Record<string, string>>({});
  const [evalMeta, setEvalMeta] = useState<{ count: number; errors: number }>({ count: 0, errors: 0 });
  const [selection, setSelection] = useState<SelectionRange>({
    start: { row: 1, col: 1 },
    end: { row: 1, col: 1 },
  });
  const [isDraggingSel, setIsDraggingSel] = useState(false);
  const [nameBoxVal, setNameBoxVal] = useState("A1");
  const [formulaBarVal, setFormulaBarVal] = useState("");
  const [editingCell, setEditingCell] = useState<string | null>(null);
  const [cellDraft, setCellDraft] = useState("");
  const [clipboardText, setClipboardText] = useState<string>("");

  // Popovers & Rich Ribbon Feature State
  const [templatesOpen, setTemplatesOpen] = useState(true);
  const [filingsOpen, setFilingsOpen] = useState(true);
  const [attrHover, setAttrHover] = useState(false);
  const [openMenu, setOpenMenu] = useState<
    | null
    | "paste"
    | "fill"
    | "fontColor"
    | "borders"
    | "condFmt"
    | "cellStyles"
    | "fxPicker"
    | "sortFilter"
    | "clear"
    | "insertCells"
    | "deleteCells"
    | "formatCells"
    | "autoSum"
    | "fillDir"
    | "freezePanes"
    | "margins"
  >(null);
  const [condFmtMode, setCondFmtMode] = useState<CondFormatMode>("none");
  const [condTextQuery, setCondTextQuery] = useState("");
  const [showFindBar, setShowFindBar] = useState(false);
  const [showFindReplaceModal, setShowFindReplaceModal] = useState(false);
  const [findQuery, setFindQuery] = useState("");
  const [replaceQuery, setReplaceQuery] = useState("");
  const [findMatchCase, setFindMatchCase] = useState(false);
  const [findWholeCell, setFindWholeCell] = useState(false);
  const [colFilter, setColFilter] = useState("");
  const [showFilterInput, setShowFilterInput] = useState(false);
  const [showChartCard, setShowChartCard] = useState(false);
  const [chartType, setChartType] = useState<"bar" | "line" | "pie">("bar");

  // Excel Context Menu, Freeze Panes, Page Setup, Sheet Protection, Format Painter, Trace, Modals
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null);
  const [freezeRows, setFreezeRows] = useState(0);
  const [freezeCols, setFreezeCols] = useState(0);
  const [paperSize, setPaperSize] = useState<"A4" | "Letter">("A4");
  const [pageMargins, setPageMargins] = useState<"normal" | "narrow" | "wide">("normal");
  const [sheetProtected, setSheetProtected] = useState(false);
  const [showAllNotes, setShowAllNotes] = useState(false);
  const [showAuditDrawer, setShowAuditDrawer] = useState(false);
  const [showFxModal, setShowFxModal] = useState(false);
  const [fxSearch, setFxSearch] = useState("");
  const [fxCategory, setFxCategory] = useState<string>("All");
  const [showFormatDialog, setShowFormatDialog] = useState(false);
  const [showHyperlinkModal, setShowHyperlinkModal] = useState(false);
  const [hyperlinkUrl, setHyperlinkUrl] = useState("");
  const [hyperlinkLabel, setHyperlinkLabel] = useState("");
  const [cellLinks, setCellLinks] = useState<Record<string, string>>({});
  const [showValidationModal, setShowValidationModal] = useState(false);
  const [validationRules, setValidationRules] = useState<Record<string, ValidationRule>>({});
  const [valRuleType, setValRuleType] = useState<"list" | "number">("list");
  const [valRuleList, setValRuleList] = useState("Approved, Pending, Rejected");
  const [valRuleMin, setValRuleMin] = useState("0");
  const [valRuleMax, setValRuleMax] = useState("10000");
  const [showTextToColsModal, setShowTextToColsModal] = useState(false);
  const [ttcDelimiter, setTtcDelimiter] = useState(",");
  const [formatPainterStyle, setFormatPainterStyle] = useState<XlsxCellStyle | null>(null);
  const [cellIndents, setCellIndents] = useState<Record<string, number>>({});
  const [colWidthOverrides, setColWidthOverrides] = useState<Record<number, number>>({});
  const [rowHeightOverrides, setRowHeightOverrides] = useState<Record<number, number>>({});
  const [hiddenRows, setHiddenRows] = useState<Record<number, number[]>>({});
  const [hiddenCols, setHiddenCols] = useState<Record<number, number[]>>({});
  const [tracePrecedentsCells, setTracePrecedentsCells] = useState<Set<string>>(new Set());
  const [traceDependentsCells, setTraceDependentsCells] = useState<Set<string>>(new Set());
  const [renameSheetModal, setRenameSheetModal] = useState<{ idx: number; name: string } | null>(null);
  const [structuredClipboard, setStructuredClipboard] = useState<{
    raw: string[][];
    values: string[][];
    styles: XlsxCellStyle[][];
  } | null>(null);

  // Draw & Review Annotations
  const [drawMode, setDrawMode] = useState<"off" | "highlight" | "eraser">("off");
  const [highlighterColor, setHighlighterColor] = useState(HIGHLIGHTER_COLORS[0].value);
  const [highlights, setHighlights] = useState<Record<string, string>>({});
  const [cellNotes, setCellNotes] = useState<Record<string, string>>({});
  const [noteModalCell, setNoteModalCell] = useState<string | null>(null);
  const [noteDraft, setNoteDraft] = useState("");

  // New/Duplicate Dialog
  const [showNewDialog, setShowNewDialog] = useState(false);
  const [newFolder, setNewFolder] = useState("Templete");
  const [newName, setNewName] = useState("");
  const [copyFrom, setCopyFrom] = useState<string | null>(null);

  // Attribution metadata
  const [meta, setMeta] = useState<GridCraftMeta>({
    engine_name: "GridCraft-Compatible Pure-Rust Engine",
    license: "MIT OR Apache-2.0 (ArtCraft / storytold/gridcraft)",
    app_url: "https://getartcraft.com/apps/gridcraft",
    wiki_url: "https://craft.wiki/apps/gridcraft/overview/",
    repo_url: "https://github.com/storytold/gridcraft",
    supported_functions: ["SUM", "AVERAGE", "MIN", "MAX", "COUNT", "IF", "ROUND", "SUMIF"],
  });

  // Workbook Images (Excel 365 RichData "in_cell" + DrawingML "over_cells")
  const [sheetImages, setSheetImages] = useState<Record<number, XlsxSheetImage[]>>({});
  const [imagesDirty, setImagesDirty] = useState(false);
  const [selectedOverImageId, setSelectedOverImageId] = useState<string | null>(null);
  const [hoveredImageToggle, setHoveredImageToggle] = useState<string | null>(null);
  const picFileInputRef = useRef<HTMLInputElement | null>(null);
  const picInsertModeRef = useRef<"in_cell" | "over_cells">("in_cell");
  const overImgDragRef = useRef<
    | null
    | {
        mode: "move" | "resize";
        imageId: string;
        startX: number;
        startY: number;
        origFromRow: number;
        origFromCol: number;
        origToRow: number;
        origToCol: number;
      }
  >(null);

  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const sheetTabsRef = useRef<HTMLDivElement | null>(null);
  const gridContainerRef = useRef<HTMLDivElement | null>(null);
  const formulaBarInputRef = useRef<HTMLInputElement | null>(null);
  const formulaBarFocusedRef = useRef<boolean>(false);
  const formulaBarDirtyRef = useRef<boolean>(false);
  const activeCellRef = useRef<string>("A1");
  const resizeDragRef = useRef<
    | null
    | { kind: "col"; idx: number; startX: number; startPx: number }
    | { kind: "row"; idx: number; startY: number; startPx: number }
  >(null);

  const activeCell = useMemo(() => coordToRef(selection.start), [selection.start]);
  const editList = useMemo(() => Object.values(pendingEdits), [pendingEdits]);
  const unsavedCount = editList.length + (imagesDirty ? 1 : 0);
  const isLight = canvasTheme === "light";

  // Refresh workspace files
  const refreshFiles = useCallback(async () => {
    try {
      const list = await listXlsxFiles();
      setFiles(list);
      return list;
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
      return [];
    }
  }, [onNotify]);

  useEffect(() => {
    void refreshFiles();
    void gridcraftGetMeta().then(setMeta).catch(() => {});
  }, [refreshFiles]);

  // Global mouseup to end drag selection & resize drag, plus close context menu on outside click/Esc
  useEffect(() => {
    const onUp = () => {
      setIsDraggingSel(false);
      resizeDragRef.current = null;
      overImgDragRef.current = null;
    };
    const onMove = (e: MouseEvent) => {
      const imgDrag = overImgDragRef.current;
      if (imgDrag) {
        const sc = zoom / 100;
        const dCols = Math.round((e.clientX - imgDrag.startX) / (72 * sc));
        const dRows = Math.round((e.clientY - imgDrag.startY) / (23 * sc));
        if (dCols !== 0 || dRows !== 0) {
          setSheetImages((prev) => {
            const cur = prev[activeSheetIdx] ?? [];
            const next = cur.map((im) => {
              if (im.id !== imgDrag.imageId) return im;
              if (imgDrag.mode === "move") {
                const spanR = Math.max(0, imgDrag.origToRow - imgDrag.origFromRow);
                const spanC = Math.max(0, imgDrag.origToCol - imgDrag.origFromCol);
                const nr = Math.max(1, imgDrag.origFromRow + dRows);
                const nc = Math.max(1, imgDrag.origFromCol + dCols);
                return {
                  ...im,
                  from_row: nr,
                  from_col: nc,
                  to_row: nr + spanR,
                  to_col: nc + spanC,
                  cell_ref: `${colToLetters(nc)}${nr}`,
                };
              } else {
                const ntr = Math.max(imgDrag.origFromRow, imgDrag.origToRow + dRows);
                const ntc = Math.max(imgDrag.origFromCol, imgDrag.origToCol + dCols);
                return {
                  ...im,
                  to_row: ntr,
                  to_col: ntc,
                };
              }
            });
            return { ...prev, [activeSheetIdx]: next };
          });
          setImagesDirty(true);
        }
        return;
      }
      const drag = resizeDragRef.current;
      if (!drag) return;
      const sc = zoom / 100;
      if (drag.kind === "col") {
        const deltaBase = (e.clientX - drag.startX) / sc;
        const nextBase = Math.max(28, Math.min(520, Math.round(drag.startPx + deltaBase)));
        setColWidthOverrides((prev) => ({ ...prev, [drag.idx]: nextBase }));
      } else {
        const deltaBase = (e.clientY - drag.startY) / sc;
        const nextBase = Math.max(16, Math.min(300, Math.round(drag.startPx + deltaBase)));
        setRowHeightOverrides((prev) => ({ ...prev, [drag.idx]: nextBase }));
      }
    };
    const onWinClick = () => setContextMenu(null);
    const onWinKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setContextMenu(null);
        setOpenMenu(null);
        setFormatPainterStyle(null);
        setSelectedOverImageId(null);
      }
    };
    window.addEventListener("mouseup", onUp);
    window.addEventListener("mousemove", onMove);
    window.addEventListener("click", onWinClick);
    window.addEventListener("keydown", onWinKey);
    return () => {
      window.removeEventListener("mouseup", onUp);
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("click", onWinClick);
      window.removeEventListener("keydown", onWinKey);
    };
  }, [zoom, activeSheetIdx]);

  const loadWorkbook = useCallback(
    async (relPath: string, preserveSheetIdx?: number) => {
      setLoading(true);
      try {
        const wb = await readXlsxWorkbook(relPath);
        setWorkbook(wb);
        setSelectedPath(relPath);
        const nextIdx =
          preserveSheetIdx !== undefined && preserveSheetIdx < wb.sheets.length
            ? preserveSheetIdx
            : 0;
        setActiveSheetIdx(nextIdx);
        setPendingEdits({});
        setPendingMerges({});
        const initImgs: Record<number, XlsxSheetImage[]> = {};
        wb.sheets.forEach((sh, i) => {
          const idx = sh.index ?? sh.sheet_index ?? i;
          initImgs[idx] = sh.images ? sh.images.map((im) => ({ ...im })) : [];
        });
        setSheetImages(initImgs);
        setImagesDirty(false);
        setSelectedOverImageId(null);
        setHoveredImageToggle(null);
        setUndoStack([]);
        setRedoStack([]);
        setSelection({ start: { row: 1, col: 1 }, end: { row: 1, col: 1 } });
        setEditingCell(null);
        setDrawerOpen(false);
        const ps = wb.sheets[nextIdx]?.page_setup;
        if (ps?.orientation === "landscape") setPageOrientation("landscape");
        else setPageOrientation("portrait");

        const ev = await gridcraftEvaluateWorkbook(wb, []);
        setEvalValues(ev.values);
        setEvalMeta({ count: ev.evaluated_formulas, errors: ev.error_count });
      } catch (err) {
        onNotify(err instanceof Error ? err.message : String(err), true);
      } finally {
        setLoading(false);
      }
    },
    [onNotify]
  );

  useEffect(() => {
    if (initialFilePath) {
      void loadWorkbook(initialFilePath);
    }
  }, [initialFilePath, loadWorkbook]);

  const currentSheet: XlsxSheetData | null = workbook?.sheets[activeSheetIdx] ?? null;

  useEffect(() => {
    const ori = currentSheet?.page_setup?.orientation;
    if (ori === "landscape") setPageOrientation("landscape");
    else if (ori === "portrait") setPageOrientation("portrait");
  }, [currentSheet]);

  // Re-evaluate formulas via Rust GridCraft engine when pending edits change
  useEffect(() => {
    if (!workbook) return;
    let cancelled = false;
    const timer = window.setTimeout(() => {
      void gridcraftEvaluateWorkbook(workbook, editList).then((ev) => {
        if (!cancelled) {
          setEvalValues(ev.values);
          setEvalMeta({ count: ev.evaluated_formulas, errors: ev.error_count });
        }
      });
    }, 110);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [workbook, editList]);

  // AutoSave debounce when AutoSave toggle is enabled
  const handleSave = useCallback(async () => {
    if (!selectedPath || (editList.length === 0 && !imagesDirty)) return;
    setSaving(true);
    try {
      const msgs: string[] = [];
      if (editList.length > 0) {
        const res = await saveXlsxEdits(selectedPath, editList);
        msgs.push(res.message || `Saved ${editList.length} cell(s)`);
      }
      if (imagesDirty) {
        const allItems: XlsxImageSaveItem[] = [];
        Object.entries(sheetImages).forEach(([sIdxStr, imgs]) => {
          const sIdx = Number(sIdxStr);
          for (const im of imgs) {
            allItems.push({
              sheet_index: sIdx,
              placement: im.placement,
              cell_ref: im.cell_ref,
              from_row: im.from_row,
              from_col: im.from_col,
              to_row: im.to_row,
              to_col: im.to_col,
              alt_text: im.alt_text,
              data_url: im.data_url,
            });
          }
        });
        const imgRes = await saveXlsxImages(selectedPath, allItems);
        msgs.push(imgRes.message || `Saved ${allItems.length} picture(s)`);
      }
      onNotify(msgs.join(" • ") || `Saved changes to ${selectedPath}`);
      await loadWorkbook(selectedPath, activeSheetIdx);
      await refreshFiles();
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    } finally {
      setSaving(false);
    }
  }, [selectedPath, editList, imagesDirty, sheetImages, onNotify, loadWorkbook, activeSheetIdx, refreshFiles]);

  useEffect(() => {
    if (!autoSave || !selectedPath || (editList.length === 0 && !imagesDirty) || saving) return;
    const timer = window.setTimeout(() => {
      void handleSave();
    }, 1500);
    return () => window.clearTimeout(timer);
  }, [autoSave, selectedPath, editList.length, imagesDirty, saving, handleSave]);

  // Fast cell lookup map for active sheet
  const baseCellMap = useMemo(() => {
    const map = new Map<string, XlsxCellData>();
    if (!currentSheet) return map;
    for (const c of currentSheet.cells) {
      map.set(c.cell_ref.toUpperCase(), c);
    }
    return map;
  }, [currentSheet]);

  // Merge lookup maps (original + pending merges)
  const activeMerges = useMemo(() => {
    if (!currentSheet) return [] as XlsxMergeRange[];
    return pendingMerges[activeSheetIdx] ?? currentSheet.merges ?? [];
  }, [currentSheet, pendingMerges, activeSheetIdx]);

  const { mergeOriginMap, mergeCoveredSet } = useMemo(() => {
    const origins = new Map<string, { rowSpan: number; colSpan: number; merge: XlsxMergeRange }>();
    const covered = new Set<string>();
    for (const m of activeMerges) {
      const rowSpan = Math.max(1, m.end_row - m.start_row + 1);
      const colSpan = Math.max(1, m.end_col - m.start_col + 1);
      origins.set(`${m.start_row}:${m.start_col}`, { rowSpan, colSpan, merge: m });
      for (let r = m.start_row; r <= m.end_row; r++) {
        for (let c = m.start_col; c <= m.end_col; c++) {
          if (r === m.start_row && c === m.start_col) continue;
          covered.add(`${r}:${c}`);
        }
      }
    }
    return { mergeOriginMap: origins, mergeCoveredSet: covered };
  }, [activeMerges]);

  const getCellStyle = useCallback(
    (sheetIdx: number, cellRef: string): XlsxCellStyle => {
      const refU = cellRef.toUpperCase();
      const base = sheetIdx === activeSheetIdx ? baseCellMap.get(refU)?.style : undefined;
      const pend = pendingEdits[editKey(sheetIdx, refU)]?.style_override;
      return mergeStyleWithOverride(base, pend);
    },
    [activeSheetIdx, baseCellMap, pendingEdits]
  );

  const getCellRawInput = useCallback(
    (sheetIdx: number, cellRef: string): string => {
      const refU = cellRef.toUpperCase();
      const pend = pendingEdits[editKey(sheetIdx, refU)];
      if (pend) {
        return pend.is_formula || pend.formula
          ? `=${(pend.formula ?? pend.value).replace(/^=/, "")}`
          : pend.value;
      }
      if (sheetIdx === activeSheetIdx) {
        const base = baseCellMap.get(refU);
        if (!base) return "";
        return base.formula ? `=${base.formula.replace(/^=/, "")}` : base.value;
      }
      return "";
    },
    [pendingEdits, activeSheetIdx, baseCellMap]
  );

  const getCellUnformattedValue = useCallback(
    (sheetIdx: number, cellRef: string): string => {
      const refU = cellRef.toUpperCase();
      const key = editKey(sheetIdx, refU);
      const pend = pendingEdits[key];
      const hasFormula =
        (pend && (pend.is_formula || !!pend.formula)) ||
        (!pend && sheetIdx === activeSheetIdx && !!baseCellMap.get(refU)?.formula);

      if (hasFormula && evalValues[key] !== undefined) {
        return evalValues[key];
      }
      if (pend) {
        return pend.value;
      }
      const base = sheetIdx === activeSheetIdx ? baseCellMap.get(refU) : undefined;
      return base?.value ?? "";
    },
    [pendingEdits, activeSheetIdx, baseCellMap, evalValues]
  );

  const getCellDisplay = useCallback(
    (sheetIdx: number, cellRef: string): string => {
      const refU = cellRef.toUpperCase();
      const key = editKey(sheetIdx, refU);
      const pend = pendingEdits[key];
      const hasFormula =
        (pend && (pend.is_formula || !!pend.formula)) ||
        (!pend && sheetIdx === activeSheetIdx && !!baseCellMap.get(refU)?.formula);

      if (showFormulas && hasFormula) {
        return getCellRawInput(sheetIdx, refU);
      }
      const rawVal = getCellUnformattedValue(sheetIdx, refU);
      const style = getCellStyle(sheetIdx, refU);
      return formatByNumFmt(rawVal, style.num_fmt);
    },
    [pendingEdits, activeSheetIdx, baseCellMap, showFormulas, getCellRawInput, getCellUnformattedValue, getCellStyle]
  );

  useEffect(() => {
    activeCellRef.current = activeCell;
    formulaBarDirtyRef.current = false;
    setNameBoxVal(selectionToRef(selection));
    setFormulaBarVal(getCellRawInput(activeSheetIdx, activeCell));
  }, [selection, activeCell, activeSheetIdx, getCellRawInput]);

  const activeCellStyle = useMemo(
    () => getCellStyle(activeSheetIdx, activeCell),
    [getCellStyle, activeSheetIdx, activeCell]
  );

  const applyEdits = useCallback(
    (nextEdits: XlsxCellEdit[]) => {
      if (nextEdits.length === 0) return;
      if (sheetProtected) {
        onNotify("Sheet is protected. Unprotect it in the Review tab to edit cells.", true);
        return;
      }
      setUndoStack((s) => [...s.slice(-29), { ...pendingEdits }]);
      setRedoStack([]);
      setPendingEdits((prev) => {
        const copy = { ...prev };
        for (const ed of nextEdits) {
          const sIdx = ed.sheet_index ?? activeSheetIdx;
          const k = editKey(sIdx, ed.cell_ref);
          const existing = copy[k];
          copy[k] = {
            ...existing,
            ...ed,
            sheet_index: sIdx,
            sheet_name: workbook?.sheets[sIdx]?.name,
            style_override:
              ed.style_override || existing?.style_override
                ? { ...(existing?.style_override ?? {}), ...(ed.style_override ?? {}) }
                : undefined,
            merge_range: ed.merge_range ?? existing?.merge_range ?? undefined,
          };
        }
        return copy;
      });
    },
    [pendingEdits, activeSheetIdx, workbook, sheetProtected, onNotify]
  );

  const commitCellValue = useCallback(
    (cellRef: string, rawText: string) => {
      if (sheetProtected) {
        onNotify("Sheet is protected. Unprotect it in the Review tab to edit cells.", true);
        return;
      }
      const refU = cellRef.toUpperCase();
      const k = editKey(activeSheetIdx, refU);
      const rule = validationRules[k];
      if (rule && rawText.trim() !== "" && !rawText.trimStart().startsWith("=")) {
        if (rule.type === "list" && rule.options && rule.options.length > 0) {
          const match = rule.options.some((o) => o.toLowerCase() === rawText.trim().toLowerCase());
          if (!match) {
            onNotify(`Validation failed on ${refU}: allowed values are ${rule.options.join(", ")}`, true);
            return;
          }
        } else if (rule.type === "number") {
          const num = Number(rawText.replace(/,/g, ""));
          if (!Number.isFinite(num) || (rule.min !== undefined && num < rule.min) || (rule.max !== undefined && num > rule.max)) {
            onNotify(
              `Validation failed on ${refU}: enter a number between ${rule.min ?? "-∞"} and ${rule.max ?? "∞"}`,
              true
            );
            return;
          }
        }
      }
      const isFormula = rawText.trimStart().startsWith("=");
      const bare = isFormula ? rawText.trimStart().slice(1) : rawText;
      applyEdits([
        {
          sheet_index: activeSheetIdx,
          cell_ref: refU,
          value: bare,
          formula: isFormula ? bare : null,
          is_formula: isFormula,
        },
      ]);
    },
    [activeSheetIdx, applyEdits, sheetProtected, validationRules, onNotify]
  );

  const applyStyleToSelection = useCallback(
    (override: XlsxCellStyleOverride) => {
      const { minRow, maxRow, minCol, maxCol } = normalizeSelection(selection);
      const edits: XlsxCellEdit[] = [];
      for (let r = minRow; r <= maxRow; r++) {
        for (let c = minCol; c <= maxCol; c++) {
          const ref = `${colToLetters(c)}${r}`;
          const raw = getCellRawInput(activeSheetIdx, ref);
          const isF = raw.trimStart().startsWith("=");
          const bare = isF ? raw.trimStart().slice(1) : raw;
          edits.push({
            sheet_index: activeSheetIdx,
            cell_ref: ref,
            value: bare,
            formula: isF ? bare : null,
            is_formula: isF,
            style_override: override,
          });
        }
      }
      applyEdits(edits);
    },
    [selection, activeSheetIdx, getCellRawInput, applyEdits]
  );

  // Max rows/cols visible
  const maxRow = Math.min(Math.max((currentSheet?.max_row ?? 28) + extraRows, 36), 180);
  const maxCol = Math.min(Math.max((currentSheet?.max_col ?? 14) + extraCols, 18), 32);

  // Active sheet hidden rows & columns
  const activeHiddenRows = useMemo(
    () => new Set<number>(hiddenRows[activeSheetIdx] ?? []),
    [hiddenRows, activeSheetIdx]
  );
  const activeHiddenCols = useMemo(
    () => new Set<number>(hiddenCols[activeSheetIdx] ?? []),
    [hiddenCols, activeSheetIdx]
  );

  // Base unscaled col width / row height helpers (scaled by zoom/100 at render time so sticky headers stay glued)
  const getBaseColWidthPx = useCallback(
    (colIdx: number): number => {
      if (colWidthOverrides[colIdx] !== undefined) return colWidthOverrides[colIdx];
      const excelW = currentSheet?.col_widths?.[String(colIdx)];
      return excelW ? Math.max(40, Math.min(440, Math.round(excelW * 7.8 + 12))) : 96;
    },
    [colWidthOverrides, currentSheet]
  );

  const getBaseRowHeightPx = useCallback(
    (r: number): number => {
      if (rowHeightOverrides[r] !== undefined) return rowHeightOverrides[r];
      const excelHt = currentSheet?.row_heights?.[String(r)];
      return excelHt ? Math.max(20, Math.min(240, Math.round(excelHt * 1.333))) : 23;
    },
    [rowHeightOverrides, currentSheet]
  );

  // Excel-accurate navigation that skips merged interior cells & hidden rows/cols
  const moveCell = useCallback(
    (from: CellCoord, dr: number, dc: number): CellCoord => {
      let r = from.row;
      let c = from.col;
      const originMerge = mergeOriginMap.get(`${r}:${c}`);
      if (originMerge) {
        if (dc > 0) c = originMerge.merge.end_col + 1;
        else if (dc < 0) c = originMerge.merge.start_col - 1;
        else if (dr > 0) r = originMerge.merge.end_row + 1;
        else if (dr < 0) r = originMerge.merge.start_row - 1;
      } else {
        r += dr;
        c += dc;
      }
      r = Math.max(1, Math.min(maxRow, r));
      c = Math.max(1, Math.min(maxCol, c));

      // Skip hidden rows/cols and covered interior merge cells
      for (let guard = 0; guard < 60; guard++) {
        if (activeHiddenRows.has(r) && dr !== 0) {
          const nr = r + (dr > 0 ? 1 : -1);
          if (nr < 1 || nr > maxRow) break;
          r = nr;
          continue;
        }
        if (activeHiddenCols.has(c) && dc !== 0) {
          const nc = c + (dc > 0 ? 1 : -1);
          if (nc < 1 || nc > maxCol) break;
          c = nc;
          continue;
        }
        if (mergeCoveredSet.has(`${r}:${c}`)) {
          const covering = activeMerges.find(
            (m) => r >= m.start_row && r <= m.end_row && c >= m.start_col && c <= m.end_col
          );
          if (covering) {
            if (dc > 0) c = Math.min(maxCol, covering.end_col + 1);
            else if (dc < 0) c = covering.start_col;
            else if (dr > 0) r = Math.min(maxRow, covering.end_row + 1);
            else if (dr < 0) r = covering.start_row;
            if (!mergeCoveredSet.has(`${r}:${c}`)) break;
            continue;
          }
        }
        break;
      }
      return { row: Math.max(1, Math.min(maxRow, r)), col: Math.max(1, Math.min(maxCol, c)) };
    },
    [mergeOriginMap, mergeCoveredSet, activeMerges, maxRow, maxCol, activeHiddenRows, activeHiddenCols]
  );

  // Cross-sheet Formula Audit error list
  const allFormulaErrors = useMemo(() => {
    const errs: Array<{
      sheetIdx: number;
      sheetName: string;
      cellRef: string;
      formula: string;
      errorVal: string;
    }> = [];
    if (!workbook) return errs;
    workbook.sheets.forEach((sheet, idx) => {
      const sIdx = sheet.index ?? sheet.sheet_index ?? idx;
      const seen = new Set<string>();
      for (const cell of sheet.cells) {
        const refU = cell.cell_ref.toUpperCase();
        const k = editKey(sIdx, refU);
        const pend = pendingEdits[k];
        const formula = pend ? (pend.is_formula || pend.formula ? pend.formula ?? pend.value : null) : cell.formula;
        if (!formula) continue;
        seen.add(refU);
        const val = evalValues[k] ?? cell.value ?? "";
        if (val.startsWith("#")) {
          errs.push({ sheetIdx: sIdx, sheetName: sheet.name, cellRef: refU, formula: `=${formula}`, errorVal: val });
        }
      }
      for (const ed of Object.values(pendingEdits)) {
        const eIdx = ed.sheet_index ?? 0;
        if (eIdx !== sIdx) continue;
        const refU = ed.cell_ref.toUpperCase();
        if (seen.has(refU) || !(ed.is_formula || ed.formula)) continue;
        const k = editKey(sIdx, refU);
        const val = evalValues[k] ?? ed.value ?? "";
        if (val.startsWith("#")) {
          errs.push({
            sheetIdx: sIdx,
            sheetName: sheet.name,
            cellRef: refU,
            formula: `=${(ed.formula ?? ed.value).replace(/^=/, "")}`,
            errorVal: val,
          });
        }
      }
    });
    return errs;
  }, [workbook, pendingEdits, evalValues]);

  // Duplicate values set for Conditional Formatting "duplicates"
  const sheetDuplicateValues = useMemo(() => {
    const dupes = new Set<string>();
    if (condFmtMode !== "duplicates" || !currentSheet) return dupes;
    const counts = new Map<string, number>();
    for (let r = 1; r <= maxRow; r++) {
      for (let c = 1; c <= maxCol; c++) {
        const v = getCellUnformattedValue(activeSheetIdx, `${colToLetters(c)}${r}`).trim().toLowerCase();
        if (!v) continue;
        counts.set(v, (counts.get(v) ?? 0) + 1);
      }
    }
    counts.forEach((cnt, val) => {
      if (cnt > 1) dupes.add(val);
    });
    return dupes;
  }, [condFmtMode, currentSheet, maxRow, maxCol, activeSheetIdx, getCellUnformattedValue]);

  // Live selection statistics (SUM / AVG / COUNT / MIN / MAX)
  const selectionStats = useMemo(() => {
    const { minRow, maxRow: mr, minCol, maxCol: mc } = normalizeSelection(selection);
    let count = 0;
    let numCount = 0;
    let sum = 0;
    let min = Infinity;
    let max = -Infinity;
    for (let r = minRow; r <= mr; r++) {
      for (let c = minCol; c <= mc; c++) {
        const raw = getCellUnformattedValue(activeSheetIdx, `${colToLetters(c)}${r}`).trim();
        if (!raw) continue;
        count++;
        const cleaned = raw.replace(/,/g, "").replace(/^RM\s*/i, "").replace(/^\$\s*/, "");
        const n = Number(cleaned);
        if (cleaned !== "" && Number.isFinite(n)) {
          numCount++;
          sum += n;
          if (n < min) min = n;
          if (n > max) max = n;
        }
      }
    }
    return {
      cellCount: (mr - minRow + 1) * (mc - minCol + 1),
      count,
      numCount,
      sum,
      avg: numCount > 0 ? sum / numCount : 0,
      min: numCount > 0 ? min : 0,
      max: numCount > 0 ? max : 0,
    };
  }, [selection, activeSheetIdx, getCellUnformattedValue]);

  // Conditional formatting numeric ceiling on active sheet
  const sheetNumericStats = useMemo(() => {
    if (condFmtMode === "none" || !currentSheet) return { maxVal: 0, threshold80: 0 };
    const nums: number[] = [];
    for (let r = 1; r <= maxRow; r++) {
      for (let c = 1; c <= maxCol; c++) {
        const raw = getCellUnformattedValue(activeSheetIdx, `${colToLetters(c)}${r}`).trim();
        if (!raw) continue;
        const n = Number(raw.replace(/,/g, "").replace(/^RM\s*/i, ""));
        if (Number.isFinite(n)) nums.push(n);
      }
    }
    if (nums.length === 0) return { maxVal: 0, threshold80: 0 };
    const sorted = [...nums].sort((a, b) => a - b);
    const maxVal = sorted[sorted.length - 1];
    const threshold80 = sorted[Math.floor(sorted.length * 0.8)] ?? maxVal;
    return { maxVal, threshold80 };
  }, [condFmtMode, currentSheet, maxRow, maxCol, activeSheetIdx, getCellUnformattedValue]);

  // Quick Chart data derived from selected range or auto-detected numeric table
  const chartData = useMemo(() => {
    if (!showChartCard || !currentSheet) return [];
    const norm = normalizeSelection(selection);
    const multiCell = norm.maxRow > norm.minRow || norm.maxCol > norm.minCol;
    const rStart = multiCell ? norm.minRow : 1;
    const rEnd = multiCell ? norm.maxRow : Math.min(currentSheet.max_row || 25, 35);
    const cStart = multiCell ? norm.minCol : 1;
    const cEnd = multiCell ? norm.maxCol : Math.min(currentSheet.max_col || 8, 14);

    const rows: Array<{ label: string; value: number; secondary?: number }> = [];
    for (let r = rStart; r <= rEnd; r++) {
      let label = "";
      const nums: number[] = [];
      for (let c = cStart; c <= cEnd; c++) {
        const raw = getCellUnformattedValue(activeSheetIdx, `${colToLetters(c)}${r}`).trim();
        if (!raw) continue;
        const cleaned = raw.replace(/,/g, "").replace(/^RM\s*/i, "").replace(/^\$\s*/, "");
        const n = Number(cleaned);
        if (cleaned !== "" && Number.isFinite(n)) {
          nums.push(n);
        } else if (!label) {
          label = raw.slice(0, 22);
        }
      }
      if (nums.length > 0) {
        rows.push({
          label: label || `Row ${r}`,
          value: Math.round(nums[0] * 100) / 100,
          ...(nums.length > 1 ? { secondary: Math.round(nums[1] * 100) / 100 } : {}),
        });
      }
      if (rows.length >= 14) break;
    }
    return rows;
  }, [showChartCard, currentSheet, selection, activeSheetIdx, getCellUnformattedValue]);

  // GridCraft Command Dispatcher (inspired by storytold/gridcraft & craft-anything command ids)
  const runCommand = useCallback(
    async (id: string, params: Record<string, unknown> = {}) => {
      setOpenMenu(null);
      switch (id) {
        case "edit.undo": {
          if (undoStack.length === 0) return;
          const prev = undoStack[undoStack.length - 1];
          setUndoStack((s) => s.slice(0, -1));
          setRedoStack((s) => [...s, { ...pendingEdits }]);
          setPendingEdits(prev);
          return;
        }
        case "edit.redo": {
          if (redoStack.length === 0) return;
          const next = redoStack[redoStack.length - 1];
          setRedoStack((s) => s.slice(0, -1));
          setUndoStack((s) => [...s, { ...pendingEdits }]);
          setPendingEdits(next);
          return;
        }
        case "edit.copy":
        case "edit.cut": {
          const { minRow, maxRow: mr, minCol, maxCol: mc } = normalizeSelection(selection);
          const lines: string[] = [];
          const rawGrid: string[][] = [];
          const valGrid: string[][] = [];
          const styleGrid: XlsxCellStyle[][] = [];
          const clearEdits: XlsxCellEdit[] = [];
          for (let r = minRow; r <= mr; r++) {
            const cols: string[] = [];
            const valCols: string[] = [];
            const stCols: XlsxCellStyle[] = [];
            for (let c = minCol; c <= mc; c++) {
              const ref = `${colToLetters(c)}${r}`;
              cols.push(getCellRawInput(activeSheetIdx, ref));
              valCols.push(getCellUnformattedValue(activeSheetIdx, ref));
              stCols.push(getCellStyle(activeSheetIdx, ref));
              if (id === "edit.cut") {
                clearEdits.push({
                  sheet_index: activeSheetIdx,
                  cell_ref: ref,
                  value: "",
                  formula: null,
                  is_formula: false,
                });
              }
            }
            lines.push(cols.join("\t"));
            rawGrid.push(cols);
            valGrid.push(valCols);
            styleGrid.push(stCols);
          }
          const tsv = lines.join("\n");
          setClipboardText(tsv);
          setStructuredClipboard({ raw: rawGrid, values: valGrid, styles: styleGrid });
          try {
            await navigator.clipboard.writeText(tsv);
          } catch {
            // Fallback to in-app clipboard state
          }
          if (clearEdits.length > 0) applyEdits(clearEdits);
          onNotify(id === "edit.cut" ? `Cut ${selectionToRef(selection)}` : `Copied ${selectionToRef(selection)}`);
          return;
        }
        case "edit.pasteValues": {
          if (structuredClipboard && structuredClipboard.values.length > 0) {
            const edits: XlsxCellEdit[] = [];
            structuredClipboard.values.forEach((rowVals, ri) => {
              rowVals.forEach((val, ci) => {
                const r = selection.start.row + ri;
                const c = selection.start.col + ci;
                edits.push({
                  sheet_index: activeSheetIdx,
                  cell_ref: `${colToLetters(c)}${r}`,
                  value: val,
                  formula: null,
                  is_formula: false,
                });
              });
            });
            applyEdits(edits);
            onNotify(`Pasted ${edits.length} value(s) at ${activeCell}.`);
            return;
          }
          // Fallback to clipboard text without formula prefix
          let txt = clipboardText;
          try {
            const clip = await navigator.clipboard.readText();
            if (clip) txt = clip;
          } catch {
            // ignore
          }
          if (!txt) {
            onNotify("Clipboard is empty.", true);
            return;
          }
          const edits: XlsxCellEdit[] = [];
          txt.replace(/\r/g, "").split("\n").forEach((line, ri, arr) => {
            if (ri === arr.length - 1 && line === "") return;
            line.split("\t").forEach((val, ci) => {
              edits.push({
                sheet_index: activeSheetIdx,
                cell_ref: `${colToLetters(selection.start.col + ci)}${selection.start.row + ri}`,
                value: val.replace(/^=/, ""),
                formula: null,
                is_formula: false,
              });
            });
          });
          applyEdits(edits);
          onNotify(`Pasted ${edits.length} value(s) at ${activeCell}.`);
          return;
        }
        case "edit.pasteFormulas": {
          if (structuredClipboard && structuredClipboard.raw.length > 0) {
            const edits: XlsxCellEdit[] = [];
            structuredClipboard.raw.forEach((rowVals, ri) => {
              rowVals.forEach((val, ci) => {
                const r = selection.start.row + ri;
                const c = selection.start.col + ci;
                const isF = val.trimStart().startsWith("=");
                const bare = isF ? val.trimStart().slice(1) : val;
                edits.push({
                  sheet_index: activeSheetIdx,
                  cell_ref: `${colToLetters(c)}${r}`,
                  value: bare,
                  formula: isF ? bare : null,
                  is_formula: isF,
                });
              });
            });
            applyEdits(edits);
            onNotify(`Pasted ${edits.length} formula/raw cell(s) at ${activeCell}.`);
            return;
          }
          await runCommand("edit.paste");
          return;
        }
        case "edit.fillRight": {
          const { minRow, maxRow: mr, minCol, maxCol: mc } = normalizeSelection(selection);
          const targetMaxCol = mc > minCol ? mc : Math.min(maxCol, minCol + 3);
          const edits: XlsxCellEdit[] = [];
          for (let r = minRow; r <= mr; r++) {
            const srcRef = `${colToLetters(minCol)}${r}`;
            const raw = getCellRawInput(activeSheetIdx, srcRef);
            if (!raw) continue;
            const isF = raw.trimStart().startsWith("=");
            const bare = isF ? raw.trimStart().slice(1) : raw;
            for (let c = minCol + 1; c <= targetMaxCol; c++) {
              edits.push({
                sheet_index: activeSheetIdx,
                cell_ref: `${colToLetters(c)}${r}`,
                value: bare,
                formula: isF ? bare : null,
                is_formula: isF,
              });
            }
          }
          if (edits.length > 0) {
            applyEdits(edits);
            onNotify(`Filled right across ${edits.length} cell(s).`);
          } else {
            onNotify(`Leftmost column of selection is empty.`, true);
          }
          return;
        }
        case "format.formatPainter": {
          if (formatPainterStyle) {
            setFormatPainterStyle(null);
            onNotify("Format Painter turned off.");
          } else {
            setFormatPainterStyle({ ...activeCellStyle });
            onNotify(`Format Painter copied style from ${activeCell}. Click target cell(s) to apply.`);
          }
          return;
        }
        case "format.indentStep": {
          const delta = Number(params.delta ?? 1);
          const { minRow, maxRow: mr, minCol, maxCol: mc } = normalizeSelection(selection);
          setCellIndents((prev) => {
            const next = { ...prev };
            for (let r = minRow; r <= mr; r++) {
              for (let c = minCol; c <= mc; c++) {
                const k = editKey(activeSheetIdx, `${colToLetters(c)}${r}`);
                const cur = next[k] ?? 0;
                const val = Math.max(0, Math.min(8, cur + delta));
                if (val === 0) delete next[k];
                else next[k] = val;
              }
            }
            return next;
          });
          return;
        }
        case "formula.autoSumFn": {
          const fnName = String(params.fn ?? "SUM").toUpperCase();
          const { row, col } = selection.start;
          const colL = colToLetters(col);
          let startR = row - 1;
          while (startR >= 1) {
            const val = getCellUnformattedValue(activeSheetIdx, `${colL}${startR}`).trim();
            const cleaned = val.replace(/,/g, "").replace(/^RM\s*/i, "");
            if (cleaned !== "" && Number.isFinite(Number(cleaned))) {
              startR--;
            } else {
              break;
            }
          }
          const rangeStart = Math.min(row - 1, startR + 1);
          const snippet =
            row > 1 && rangeStart <= row - 1
              ? `=${fnName}(${colL}${rangeStart}:${colL}${row - 1})`
              : `=${fnName}(${colL}1:${colL}${Math.max(1, row)})`;
          setFormulaBarVal(snippet);
          commitCellValue(activeCell, snippet);
          onNotify(`Inserted ${snippet} in ${activeCell}.`);
          return;
        }
        case "formula.tracePrecedents": {
          const raw = getCellRawInput(activeSheetIdx, activeCell);
          if (!raw.trimStart().startsWith("=")) {
            setTracePrecedentsCells(new Set());
            onNotify(`Cell ${activeCell} does not contain a formula.`, true);
            return;
          }
          const found = new Set<string>();
          const rangeRe = /\$?([A-Z]+)\$?(\d+)\s*:\s*\$?([A-Z]+)\$?(\d+)/gi;
          let m: RegExpExecArray | null;
          while ((m = rangeRe.exec(raw)) !== null) {
            const a = parseCellRef(`${m[1]}${m[2]}`);
            const b = parseCellRef(`${m[3]}${m[4]}`);
            if (a && b) {
              for (let r = Math.min(a.row, b.row); r <= Math.max(a.row, b.row); r++) {
                for (let c = Math.min(a.col, b.col); c <= Math.max(a.col, b.col); c++) {
                  found.add(`${colToLetters(c)}${r}`);
                }
              }
            }
          }
          const cellRe = /(?<![A-Z0-9_!])\$?([A-Z]{1,3})\$?(\d+)(?!\s*\()/gi;
          while ((m = cellRe.exec(raw)) !== null) {
            found.add(`${m[1].toUpperCase()}${m[2]}`);
          }
          setTracePrecedentsCells(found);
          onNotify(`Highlighted ${found.size} precedent cell(s) for ${activeCell}.`);
          return;
        }
        case "formula.traceDependents": {
          const deps = new Set<string>();
          const target = activeCell.toUpperCase();
          const targetCoord = parseCellRef(target);
          for (let r = 1; r <= maxRow; r++) {
            for (let c = 1; c <= maxCol; c++) {
              const ref = `${colToLetters(c)}${r}`;
              if (ref === target) continue;
              const raw = getCellRawInput(activeSheetIdx, ref);
              if (!raw.trimStart().startsWith("=")) continue;
              const upper = raw.toUpperCase().replace(/\$/g, "");
              if (new RegExp(`(?<![A-Z0-9_])${target}(?![A-Z0-9_])`).test(upper)) {
                deps.add(ref);
                continue;
              }
              if (targetCoord) {
                const rangeRe = /([A-Z]+)(\d+):([A-Z]+)(\d+)/g;
                let rm: RegExpExecArray | null;
                while ((rm = rangeRe.exec(upper)) !== null) {
                  const a = parseCellRef(`${rm[1]}${rm[2]}`);
                  const b = parseCellRef(`${rm[3]}${rm[4]}`);
                  if (
                    a &&
                    b &&
                    targetCoord.row >= Math.min(a.row, b.row) &&
                    targetCoord.row <= Math.max(a.row, b.row) &&
                    targetCoord.col >= Math.min(a.col, b.col) &&
                    targetCoord.col <= Math.max(a.col, b.col)
                  ) {
                    deps.add(ref);
                    break;
                  }
                }
              }
            }
          }
          setTraceDependentsCells(deps);
          onNotify(`Highlighted ${deps.size} dependent formula cell(s) referencing ${activeCell}.`);
          return;
        }
        case "formula.clearTrace": {
          setTracePrecedentsCells(new Set());
          setTraceDependentsCells(new Set());
          onNotify("Cleared trace arrows.");
          return;
        }
        case "edit.paste": {
          // 1. Check clipboard for image/* items first (supports Ctrl+V / Ribbon Paste of screenshots & images!)
          try {
            if (navigator.clipboard && "read" in navigator.clipboard) {
              const clipItems = await navigator.clipboard.read();
              for (const item of clipItems) {
                const imgType = item.types.find((t) => t.startsWith("image/"));
                if (imgType) {
                  const blob = await item.getType(imgType);
                  await handleInsertImageBlob(blob, "Pasted Picture", "in_cell");
                  return;
                }
              }
            }
          } catch {
            // Fall through to text paste
          }
          let txt = clipboardText;
          try {
            const clip = await navigator.clipboard.readText();
            if (clip) txt = clip;
          } catch {
            // Use in-app clipboard fallback
          }
          if (!txt) {
            onNotify("Clipboard is empty.", true);
            return;
          }
          const rows = txt.replace(/\r/g, "").split("\n");
          const edits: XlsxCellEdit[] = [];
          rows.forEach((line, ri) => {
            if (ri === rows.length - 1 && line === "") return;
            line.split("\t").forEach((val, ci) => {
              const r = selection.start.row + ri;
              const c = selection.start.col + ci;
              const isF = val.trimStart().startsWith("=");
              const bare = isF ? val.trimStart().slice(1) : val;
              edits.push({
                sheet_index: activeSheetIdx,
                cell_ref: `${colToLetters(c)}${r}`,
                value: bare,
                formula: isF ? bare : null,
                is_formula: isF,
              });
            });
          });
          applyEdits(edits);
          onNotify(`Pasted ${edits.length} cell(s) at ${activeCell}.`);
          return;
        }
        case "edit.clearContents":
        case "edit.clearFormats":
        case "edit.clearAll": {
          const { minRow, maxRow: mr, minCol, maxCol: mc } = normalizeSelection(selection);
          const edits: XlsxCellEdit[] = [];
          for (let r = minRow; r <= mr; r++) {
            for (let c = minCol; c <= mc; c++) {
              const ref = `${colToLetters(c)}${r}`;
              const raw = getCellRawInput(activeSheetIdx, ref);
              const isF = raw.trimStart().startsWith("=");
              const bare = isF ? raw.trimStart().slice(1) : raw;
              edits.push({
                sheet_index: activeSheetIdx,
                cell_ref: ref,
                value: id === "edit.clearFormats" ? bare : "",
                formula: id === "edit.clearFormats" && isF ? bare : null,
                is_formula: id === "edit.clearFormats" ? isF : false,
                style_override:
                  id === "edit.clearContents"
                    ? undefined
                    : {
                        bold: false,
                        italic: false,
                        underline: false,
                        strike: false,
                        bg_color: "none",
                        font_color: "#0F172A",
                        border_preset: "none",
                        num_fmt: "General",
                      },
              });
            }
          }
          applyEdits(edits);
          return;
        }
        case "edit.fillDown": {
          const coords = selection.start;
          const raw = getCellRawInput(activeSheetIdx, activeCell);
          if (!raw) {
            onNotify(`Cell ${activeCell} is empty — enter a value or formula first.`, true);
            return;
          }
          const norm = normalizeSelection(selection);
          const endRow =
            norm.maxRow > coords.row
              ? norm.maxRow
              : Math.min(coords.row + 5, (currentSheet?.max_row ?? 20) + extraRows);
          if (endRow <= coords.row) return;
          const isFormula = raw.trimStart().startsWith("=");
          const generated = await gridcraftFillDown({
            sheet_index: activeSheetIdx,
            source_cell_ref: activeCell,
            source_value: raw,
            is_formula: isFormula,
            target_start_row: coords.row + 1,
            target_end_row: endRow,
            col: coords.col,
          });
          if (generated.length > 0) {
            applyEdits(generated);
            onNotify(`Filled ${generated.length} row(s) down from ${activeCell}.`);
          }
          return;
        }
        case "format.bold":
          applyStyleToSelection({ bold: !activeCellStyle.bold });
          return;
        case "format.italic":
          applyStyleToSelection({ italic: !activeCellStyle.italic });
          return;
        case "format.underline":
          applyStyleToSelection({ underline: !activeCellStyle.underline });
          return;
        case "format.strike":
          applyStyleToSelection({ strike: !activeCellStyle.strike });
          return;
        case "format.fontName":
          applyStyleToSelection({ font_name: String(params.fontName ?? "Calibri") });
          return;
        case "format.fontSize":
          applyStyleToSelection({ font_size: Number(params.fontSize ?? 11) });
          return;
        case "format.fontSizeStep": {
          const cur = activeCellStyle.font_size ?? 11;
          const delta = Number(params.delta ?? 1);
          applyStyleToSelection({ font_size: Math.max(8, Math.min(36, cur + delta)) });
          return;
        }
        case "format.fillColor":
          applyStyleToSelection({ bg_color: String(params.color ?? "none") });
          return;
        case "format.fontColor":
          applyStyleToSelection({ font_color: String(params.color ?? "#0F172A") });
          return;
        case "format.border":
          applyStyleToSelection({
            border_preset: (params.preset as XlsxCellStyleOverride["border_preset"]) ?? "thin",
          });
          return;
        case "format.hAlign":
          applyStyleToSelection({ h_align: String(params.align ?? "left") });
          return;
        case "format.vAlign":
          applyStyleToSelection({ v_align: String(params.align ?? "center") });
          return;
        case "format.wrapText":
          applyStyleToSelection({ wrap_text: !activeCellStyle.wrap_text });
          return;
        case "format.numFmt":
          applyStyleToSelection({ num_fmt: String(params.code ?? "General") });
          return;
        case "format.decimalStep": {
          const cur = activeCellStyle.num_fmt ?? "#,##0.00";
          const delta = Number(params.delta ?? 1);
          const next =
            delta > 0
              ? cur.includes(".00")
                ? "#,##0.000"
                : "#,##0.00"
              : cur.includes(".000")
                ? "#,##0.00"
                : "#,##0";
          applyStyleToSelection({ num_fmt: next });
          return;
        }
        case "format.mergeCenter": {
          const norm = normalizeSelection(selection);
          const refStr = selectionToRef(selection);
          const existingIdx = activeMerges.findIndex(
            (m) =>
              m.start_row === norm.minRow &&
              m.start_col === norm.minCol &&
              (refStr.includes(":")
                ? m.end_row === norm.maxRow && m.end_col === norm.maxCol
                : true)
          );
          if (existingIdx >= 0) {
            const target = activeMerges[existingIdx];
            const nextList = activeMerges.filter((_, i) => i !== existingIdx);
            setPendingMerges((p) => ({ ...p, [activeSheetIdx]: nextList }));
            const raw = getCellRawInput(activeSheetIdx, `${colToLetters(target.start_col)}${target.start_row}`);
            applyEdits([
              {
                sheet_index: activeSheetIdx,
                cell_ref: `${colToLetters(target.start_col)}${target.start_row}`,
                value: raw.startsWith("=") ? raw.slice(1) : raw,
                formula: raw.startsWith("=") ? raw.slice(1) : null,
                is_formula: raw.startsWith("="),
                merge_range: `-${target.ref_str}`,
              },
            ]);
            onNotify(`Unmerged ${target.ref_str}.`);
            return;
          }
          if (norm.minRow === norm.maxRow && norm.minCol === norm.maxCol) {
            onNotify("Select 2+ adjacent cells to Merge & Center.", true);
            return;
          }
          const newMerge: XlsxMergeRange = {
            ref_str: refStr,
            start_row: norm.minRow,
            start_col: norm.minCol,
            end_row: norm.maxRow,
            end_col: norm.maxCol,
          };
          setPendingMerges((p) => ({ ...p, [activeSheetIdx]: [...activeMerges, newMerge] }));
          const originRef = `${colToLetters(norm.minCol)}${norm.minRow}`;
          const raw = getCellRawInput(activeSheetIdx, originRef);
          applyEdits([
            {
              sheet_index: activeSheetIdx,
              cell_ref: originRef,
              value: raw.startsWith("=") ? raw.slice(1) : raw,
              formula: raw.startsWith("=") ? raw.slice(1) : null,
              is_formula: raw.startsWith("="),
              style_override: { h_align: "center", v_align: "center" },
              merge_range: refStr,
            },
          ]);
          onNotify(`Merged & centered ${refStr}.`);
          return;
        }
        case "format.asTable": {
          const { minRow, maxRow: mr, minCol, maxCol: mc } = normalizeSelection(selection);
          const edits: XlsxCellEdit[] = [];
          for (let r = minRow; r <= mr; r++) {
            for (let c = minCol; c <= mc; c++) {
              const ref = `${colToLetters(c)}${r}`;
              const raw = getCellRawInput(activeSheetIdx, ref);
              const isF = raw.trimStart().startsWith("=");
              const bare = isF ? raw.trimStart().slice(1) : raw;
              const isHeader = r === minRow;
              const isZebra = !isHeader && (r - minRow) % 2 === 0;
              edits.push({
                sheet_index: activeSheetIdx,
                cell_ref: ref,
                value: bare,
                formula: isF ? bare : null,
                is_formula: isF,
                style_override: isHeader
                  ? { bold: true, font_color: "#FFFFFF", bg_color: "#1E293B", border_preset: "thin" }
                  : {
                      bg_color: isZebra ? "#F8FAFC" : "#FFFFFF",
                      font_color: "#0F172A",
                      border_preset: "thin",
                    },
              });
            }
          }
          applyEdits(edits);
          onNotify(`Formatted ${selectionToRef(selection)} as styled table.`);
          return;
        }
        case "format.cellStyle": {
          const ov = params.override as XlsxCellStyleOverride | undefined;
          if (ov) applyStyleToSelection(ov);
          return;
        }
        case "formula.autoSum": {
          const { row, col } = selection.start;
          const colL = colToLetters(col);
          let startR = row - 1;
          while (startR >= 1) {
            const val = getCellUnformattedValue(activeSheetIdx, `${colL}${startR}`).trim();
            const cleaned = val.replace(/,/g, "").replace(/^RM\s*/i, "");
            if (cleaned !== "" && Number.isFinite(Number(cleaned))) {
              startR--;
            } else {
              break;
            }
          }
          const rangeStart = Math.min(row - 1, startR + 1);
          const snippet =
            row > 1 && rangeStart <= row - 1
              ? `=SUM(${colL}${rangeStart}:${colL}${row - 1})`
              : `=SUM(${colL}1:${colL}${Math.max(1, row)})`;
          setFormulaBarVal(snippet);
          commitCellValue(activeCell, snippet);
          onNotify(`Inserted ${snippet} in ${activeCell}.`);
          return;
        }
        case "formula.insert": {
          const snippet = String(params.snippet ?? "=SUM(A1:A10)");
          setFormulaBarVal(snippet);
          setEditingCell(activeCell);
          setCellDraft(snippet);
          return;
        }
        case "formula.recalc": {
          if (!workbook) return;
          const ev = await gridcraftEvaluateWorkbook(workbook, editList);
          setEvalValues(ev.values);
          setEvalMeta({ count: ev.evaluated_formulas, errors: ev.error_count });
          onNotify(`Recalculated ${ev.evaluated_formulas} formula(s) (${ev.error_count} error(s)).`);
          return;
        }
        case "data.sort": {
          if (!currentSheet) return;
          const asc = Boolean(params.asc ?? true);
          const coords = selection.start;
          const maxR = Math.min(currentSheet.max_row || 40, 120);
          const maxC = Math.min(currentSheet.max_col || 12, 26);
          const startRow = coords.row <= 2 ? 2 : coords.row;
          const rowData: Array<string[]> = [];
          for (let r = startRow; r <= maxR; r++) {
            const vals: string[] = [];
            let nonEmpty = false;
            for (let c = 1; c <= maxC; c++) {
              const v = getCellRawInput(activeSheetIdx, `${colToLetters(c)}${r}`);
              if (v.trim() !== "") nonEmpty = true;
              vals.push(v);
            }
            if (nonEmpty) rowData.push(vals);
          }
          rowData.sort((a, b) => {
            const av = (a[coords.col - 1] ?? "").replace(/,/g, "").replace(/^RM\s*/i, "");
            const bv = (b[coords.col - 1] ?? "").replace(/,/g, "").replace(/^RM\s*/i, "");
            const an = Number(av);
            const bn = Number(bv);
            const cmp =
              Number.isFinite(an) && Number.isFinite(bn) && av !== "" && bv !== ""
                ? an - bn
                : av.localeCompare(bv);
            return asc ? cmp : -cmp;
          });
          const edits: XlsxCellEdit[] = [];
          rowData.forEach((vals, ri) => {
            const r = startRow + ri;
            vals.forEach((v, ci) => {
              const ref = `${colToLetters(ci + 1)}${r}`;
              const isF = v.trimStart().startsWith("=");
              edits.push({
                sheet_index: activeSheetIdx,
                cell_ref: ref,
                value: isF ? v.trimStart().slice(1) : v,
                formula: isF ? v.trimStart().slice(1) : null,
                is_formula: isF,
              });
            });
          });
          applyEdits(edits);
          onNotify(`Sorted column ${colToLetters(coords.col)} ${asc ? "A → Z" : "Z → A"}.`);
          return;
        }
        case "data.trimSelection": {
          const { minRow, maxRow: mr, minCol, maxCol: mc } = normalizeSelection(selection);
          const edits: XlsxCellEdit[] = [];
          for (let r = minRow; r <= mr; r++) {
            for (let c = minCol; c <= mc; c++) {
              const ref = `${colToLetters(c)}${r}`;
              const raw = getCellRawInput(activeSheetIdx, ref);
              if (raw && !raw.startsWith("=") && raw !== raw.trim()) {
                edits.push({
                  sheet_index: activeSheetIdx,
                  cell_ref: ref,
                  value: raw.trim(),
                  formula: null,
                  is_formula: false,
                });
              }
            }
          }
          if (edits.length > 0) {
            applyEdits(edits);
            onNotify(`Trimmed whitespace in ${edits.length} cell(s).`);
          } else {
            onNotify("No extra whitespace found in selection.");
          }
          return;
        }
        case "sheet.addRow":
          setExtraRows((r) => r + 5);
          return;
        case "sheet.addCol":
          setExtraCols((c) => Math.min(32, c + 2));
          return;
        case "sheet.insertRowAbove":
        case "sheet.insertRowBelow": {
          const baseRow = Number(params.row ?? selection.start.row);
          const insertAt = id === "sheet.insertRowBelow" ? baseRow + 1 : baseRow;
          const edits: XlsxCellEdit[] = [];
          const scanMaxR = Math.min(maxRow, 120);
          const scanMaxC = Math.min(maxCol, 28);
          for (let r = scanMaxR; r >= insertAt; r--) {
            for (let c = 1; c <= scanMaxC; c++) {
              const raw = getCellRawInput(activeSheetIdx, `${colToLetters(c)}${r}`);
              const rawAbove = r === insertAt ? "" : getCellRawInput(activeSheetIdx, `${colToLetters(c)}${r - 1}`);
              if (raw !== rawAbove) {
                const isF = rawAbove.trimStart().startsWith("=");
                const bare = isF ? rawAbove.trimStart().slice(1) : rawAbove;
                edits.push({
                  sheet_index: activeSheetIdx,
                  cell_ref: `${colToLetters(c)}${r}`,
                  value: bare,
                  formula: isF ? bare : null,
                  is_formula: isF,
                });
              }
            }
          }
          setExtraRows((er) => er + 1);
          if (edits.length > 0) applyEdits(edits);
          onNotify(`Inserted row at Row ${insertAt}.`);
          return;
        }
        case "sheet.deleteRow": {
          const delRow = Number(params.row ?? selection.start.row);
          const edits: XlsxCellEdit[] = [];
          const scanMaxR = Math.min(maxRow, 120);
          const scanMaxC = Math.min(maxCol, 28);
          for (let r = delRow; r <= scanMaxR; r++) {
            for (let c = 1; c <= scanMaxC; c++) {
              const cur = getCellRawInput(activeSheetIdx, `${colToLetters(c)}${r}`);
              const below = r < scanMaxR ? getCellRawInput(activeSheetIdx, `${colToLetters(c)}${r + 1}`) : "";
              if (cur !== below) {
                const isF = below.trimStart().startsWith("=");
                const bare = isF ? below.trimStart().slice(1) : below;
                edits.push({
                  sheet_index: activeSheetIdx,
                  cell_ref: `${colToLetters(c)}${r}`,
                  value: bare,
                  formula: isF ? bare : null,
                  is_formula: isF,
                });
              }
            }
          }
          if (edits.length > 0) applyEdits(edits);
          onNotify(`Deleted Row ${delRow}.`);
          return;
        }
        case "sheet.insertColLeft":
        case "sheet.insertColRight": {
          const baseCol = Number(params.col ?? selection.start.col);
          const insertAt = id === "sheet.insertColRight" ? baseCol + 1 : baseCol;
          const edits: XlsxCellEdit[] = [];
          const scanMaxR = Math.min(maxRow, 100);
          const scanMaxC = Math.min(maxCol, 28);
          for (let r = 1; r <= scanMaxR; r++) {
            for (let c = scanMaxC; c >= insertAt; c--) {
              const cur = getCellRawInput(activeSheetIdx, `${colToLetters(c)}${r}`);
              const left = c === insertAt ? "" : getCellRawInput(activeSheetIdx, `${colToLetters(c - 1)}${r}`);
              if (cur !== left) {
                const isF = left.trimStart().startsWith("=");
                const bare = isF ? left.trimStart().slice(1) : left;
                edits.push({
                  sheet_index: activeSheetIdx,
                  cell_ref: `${colToLetters(c)}${r}`,
                  value: bare,
                  formula: isF ? bare : null,
                  is_formula: isF,
                });
              }
            }
          }
          setExtraCols((ec) => Math.min(32, ec + 1));
          if (edits.length > 0) applyEdits(edits);
          onNotify(`Inserted column at ${colToLetters(insertAt)}.`);
          return;
        }
        case "sheet.deleteCol": {
          const delCol = Number(params.col ?? selection.start.col);
          const edits: XlsxCellEdit[] = [];
          const scanMaxR = Math.min(maxRow, 100);
          const scanMaxC = Math.min(maxCol, 28);
          for (let r = 1; r <= scanMaxR; r++) {
            for (let c = delCol; c <= scanMaxC; c++) {
              const cur = getCellRawInput(activeSheetIdx, `${colToLetters(c)}${r}`);
              const right = c < scanMaxC ? getCellRawInput(activeSheetIdx, `${colToLetters(c + 1)}${r}`) : "";
              if (cur !== right) {
                const isF = right.trimStart().startsWith("=");
                const bare = isF ? right.trimStart().slice(1) : right;
                edits.push({
                  sheet_index: activeSheetIdx,
                  cell_ref: `${colToLetters(c)}${r}`,
                  value: bare,
                  formula: isF ? bare : null,
                  is_formula: isF,
                });
              }
            }
          }
          if (edits.length > 0) applyEdits(edits);
          onNotify(`Deleted Column ${colToLetters(delCol)}.`);
          return;
        }
        case "sheet.autoFitCol": {
          const targetCol = Number(params.col ?? selection.start.col);
          let maxChars = 6;
          for (let r = 1; r <= maxRow; r++) {
            const disp = getCellDisplay(activeSheetIdx, `${colToLetters(targetCol)}${r}`);
            if (disp.length > maxChars) maxChars = Math.min(54, disp.length);
          }
          const px = Math.max(54, Math.min(420, Math.round(maxChars * 7.6 + 18)));
          setColWidthOverrides((prev) => ({ ...prev, [targetCol]: px }));
          onNotify(`Auto-fit Column ${colToLetters(targetCol)} to ${px}px.`);
          return;
        }
        case "sheet.autoFitRow": {
          const targetRow = Number(params.row ?? selection.start.row);
          let maxLines = 1;
          for (let c = 1; c <= maxCol; c++) {
            const disp = getCellDisplay(activeSheetIdx, `${colToLetters(c)}${targetRow}`);
            const lines = disp.split("\n").length;
            const est = Math.max(lines, Math.ceil(disp.length / 26));
            if (est > maxLines) maxLines = Math.min(8, est);
          }
          const px = Math.max(23, Math.min(200, maxLines * 19 + 8));
          setRowHeightOverrides((prev) => ({ ...prev, [targetRow]: px }));
          onNotify(`Auto-fit Row ${targetRow} to ${px}px.`);
          return;
        }
        case "sheet.hideRow": {
          const r = Number(params.row ?? selection.start.row);
          setHiddenRows((prev) => ({
            ...prev,
            [activeSheetIdx]: Array.from(new Set([...(prev[activeSheetIdx] ?? []), r])),
          }));
          onNotify(`Hidden Row ${r}.`);
          return;
        }
        case "sheet.unhideRows": {
          setHiddenRows((prev) => ({ ...prev, [activeSheetIdx]: [] }));
          onNotify("Unhidden all rows on this sheet.");
          return;
        }
        case "sheet.hideCol": {
          const c = Number(params.col ?? selection.start.col);
          setHiddenCols((prev) => ({
            ...prev,
            [activeSheetIdx]: Array.from(new Set([...(prev[activeSheetIdx] ?? []), c])),
          }));
          onNotify(`Hidden Column ${colToLetters(c)}.`);
          return;
        }
        case "sheet.unhideCols": {
          setHiddenCols((prev) => ({ ...prev, [activeSheetIdx]: [] }));
          onNotify("Unhidden all columns on this sheet.");
          return;
        }
        case "sheet.duplicateSheet": {
          if (!workbook) return;
          const srcIdx = Number(params.sheetIdx ?? activeSheetIdx);
          const src = workbook.sheets[srcIdx];
          if (!src) return;
          const newIdx = workbook.sheets.length;
          const copySheet: XlsxSheetData = {
            ...src,
            index: newIdx,
            sheet_index: newIdx,
            name: `${src.name} (Copy)`,
            cells: src.cells.map((c) => ({ ...c })),
            merges: src.merges ? src.merges.map((m) => ({ ...m })) : [],
          };
          setWorkbook({ ...workbook, sheets: [...workbook.sheets, copySheet] });
          setActiveSheetIdx(newIdx);
          onNotify(`Duplicated sheet "${src.name}" as "${copySheet.name}".`);
          return;
        }
        case "sheet.toggleHideSheet": {
          if (!workbook) return;
          const idx = Number(params.sheetIdx ?? activeSheetIdx);
          const visibleCount = workbook.sheets.filter((s) => !s.hidden).length;
          const target = workbook.sheets[idx];
          if (!target) return;
          if (!target.hidden && visibleCount <= 1) {
            onNotify("Cannot hide the only visible worksheet.", true);
            return;
          }
          const nextSheets = workbook.sheets.map((s, i) =>
            i === idx ? { ...s, hidden: !s.hidden } : s
          );
          setWorkbook({ ...workbook, sheets: nextSheets });
          onNotify(`${target.hidden ? "Shown" : "Hidden"} worksheet "${target.name}".`);
          return;
        }
        case "data.removeDuplicates": {
          const norm = normalizeSelection(selection);
          const multi = norm.maxRow > norm.minRow;
          const rStart = multi ? norm.minRow : 2;
          const rEnd = multi ? norm.maxRow : Math.min(currentSheet?.max_row || 40, 120);
          const cStart = multi ? norm.minCol : 1;
          const cEnd = multi ? norm.maxCol : Math.min(currentSheet?.max_col || 10, 20);
          const seen = new Set<string>();
          const uniqueRows: string[][] = [];
          let removed = 0;
          for (let r = rStart; r <= rEnd; r++) {
            const vals: string[] = [];
            let hasAny = false;
            for (let c = cStart; c <= cEnd; c++) {
              const v = getCellRawInput(activeSheetIdx, `${colToLetters(c)}${r}`);
              if (v.trim() !== "") hasAny = true;
              vals.push(v);
            }
            if (!hasAny) continue;
            const sig = vals.map((x) => x.trim().toLowerCase()).join("\u001f");
            if (seen.has(sig)) {
              removed++;
            } else {
              seen.add(sig);
              uniqueRows.push(vals);
            }
          }
          if (removed === 0) {
            onNotify("No duplicate rows found in range.");
            return;
          }
          const edits: XlsxCellEdit[] = [];
          for (let r = rStart; r <= rEnd; r++) {
            const vals = uniqueRows[r - rStart];
            for (let c = cStart; c <= cEnd; c++) {
              const v = vals ? vals[c - cStart] ?? "" : "";
              const isF = v.trimStart().startsWith("=");
              edits.push({
                sheet_index: activeSheetIdx,
                cell_ref: `${colToLetters(c)}${r}`,
                value: isF ? v.trimStart().slice(1) : v,
                formula: isF ? v.trimStart().slice(1) : null,
                is_formula: isF,
              });
            }
          }
          applyEdits(edits);
          onNotify(`Removed ${removed} duplicate row(s).`);
          return;
        }
        case "data.textToColumns": {
          const delim = String(params.delimiter ?? ",");
          const { minRow, maxRow: mr, minCol } = normalizeSelection(selection);
          const edits: XlsxCellEdit[] = [];
          let splitCount = 0;
          for (let r = minRow; r <= mr; r++) {
            const raw = getCellDisplay(activeSheetIdx, `${colToLetters(minCol)}${r}`);
            if (!raw || !raw.includes(delim)) continue;
            const parts = raw.split(delim);
            splitCount++;
            parts.forEach((part, pi) => {
              const c = minCol + pi;
              if (c > 32) return;
              edits.push({
                sheet_index: activeSheetIdx,
                cell_ref: `${colToLetters(c)}${r}`,
                value: part.trim(),
                formula: null,
                is_formula: false,
              });
            });
          }
          if (edits.length > 0) {
            applyEdits(edits);
            onNotify(`Split ${splitCount} row(s) across columns using "${delim}".`);
          } else {
            onNotify(`Delimiter "${delim}" not found in selected column.`, true);
          }
          return;
        }
        case "data.filterByValue": {
          const val = getCellDisplay(activeSheetIdx, activeCell).trim();
          setColFilter(val);
          setShowFilterInput(true);
          onNotify(val ? `Filtered rows containing "${val}".` : "Cleared row filter.");
          return;
        }
        case "view.freezeTopRow":
          setFreezeRows(1);
          setFreezeCols(0);
          onNotify("Froze Top Row (Row 1).");
          return;
        case "view.freezeFirstCol":
          setFreezeRows(0);
          setFreezeCols(1);
          onNotify("Froze First Column (Col A).");
          return;
        case "view.freezeSelection":
          setFreezeRows(Math.max(0, selection.start.row - 1));
          setFreezeCols(Math.max(0, selection.start.col - 1));
          onNotify(`Froze panes above Row ${selection.start.row} and left of Col ${colToLetters(selection.start.col)}.`);
          return;
        case "view.unfreeze":
          setFreezeRows(0);
          setFreezeCols(0);
          onNotify("Unfroze all panes.");
          return;
        case "review.deleteNote": {
          const k = editKey(activeSheetIdx, activeCell);
          setCellNotes((prev) => {
            const cp = { ...prev };
            delete cp[k];
            return cp;
          });
          onNotify(`Deleted note on ${activeCell}.`);
          return;
        }
        case "review.toggleProtect": {
          setSheetProtected((p) => {
            const next = !p;
            onNotify(next ? "Worksheet protected (read-only lock active)." : "Worksheet unprotected.");
            return next;
          });
          return;
        }
        case "sheet.addWorksheet": {
          if (!selectedPath) return;
          setAddingSheet(true);
          try {
            const nextWb = await addXlsxSheet(selectedPath);
            setWorkbook(nextWb);
            setActiveSheetIdx(nextWb.sheets.length - 1);
            await refreshFiles();
            onNotify(`Added worksheet "${nextWb.sheets[nextWb.sheets.length - 1]?.name}".`);
          } catch (err) {
            onNotify(err instanceof Error ? err.message : String(err), true);
          } finally {
            setAddingSheet(false);
          }
          return;
        }
        case "view.toggleTheme":
          setCanvasTheme((t) => (t === "light" ? "dark" : "light"));
          return;
        case "file.save":
          await handleSave();
          return;
        case "file.openExcel": {
          if (!selectedPath) return;
          try {
            await openWorkspaceFile(selectedPath);
            onNotify(`Opened ${selectedPath} in Excel / LibreOffice.`);
          } catch (err) {
            onNotify(err instanceof Error ? err.message : String(err), true);
          }
          return;
        }
        case "file.syncDb": {
          if (!selectedPath) return;
          setSyncing(true);
          try {
            const res = await syncXlsxToDatabase(selectedPath);
            await loadWorkbook(selectedPath, activeSheetIdx);
            onNotify(res.message || `Synced ${selectedPath} to SQLite.`);
            onDatabaseSynced?.();
          } catch (err) {
            onNotify(err instanceof Error ? err.message : String(err), true);
          } finally {
            setSyncing(false);
          }
          return;
        }
        case "file.reload": {
          if (!selectedPath) return;
          await loadWorkbook(selectedPath, activeSheetIdx);
          onNotify(`Reloaded ${selectedPath} from disk.`);
          return;
        }
        case "review.jumpError": {
          if (allFormulaErrors.length > 0) {
            const first = allFormulaErrors[0];
            setActiveSheetIdx(first.sheetIdx);
            const coord = parseCellRef(first.cellRef);
            if (coord) {
              setSelection({ start: coord, end: coord });
            }
            setShowAuditDrawer(true);
            onNotify(`Jumped to ${first.sheetName}!${first.cellRef}: ${first.errorVal}`);
            return;
          }
          setShowAuditDrawer(true);
          onNotify("Zero formula errors found across workbook.");
          return;
        }
        default:
          return;
      }
    },
    [
      undoStack,
      redoStack,
      pendingEdits,
      selection,
      activeSheetIdx,
      activeCell,
      activeCellStyle,
      activeMerges,
      clipboardText,
      structuredClipboard,
      formatPainterStyle,
      allFormulaErrors,
      currentSheet,
      extraRows,
      workbook,
      editList,
      selectedPath,
      maxRow,
      maxCol,
      getCellRawInput,
      getCellUnformattedValue,
      getCellDisplay,
      getCellStyle,
      applyEdits,
      applyStyleToSelection,
      commitCellValue,
      handleSave,
      loadWorkbook,
      refreshFiles,
      onNotify,
      onDatabaseSynced,
    ]
  );

  // Keyboard navigation & shortcuts on grid container
  const handleGridKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (editingCell) return;
    const ctrl = e.ctrlKey || e.metaKey;
    if (ctrl && e.key.toLowerCase() === "s") {
      e.preventDefault();
      void runCommand("file.save");
      return;
    }
    if (ctrl && e.key.toLowerCase() === "z") {
      e.preventDefault();
      void runCommand("edit.undo");
      return;
    }
    if (ctrl && e.key.toLowerCase() === "y") {
      e.preventDefault();
      void runCommand("edit.redo");
      return;
    }
    if (ctrl && e.key.toLowerCase() === "c") {
      e.preventDefault();
      void runCommand("edit.copy");
      return;
    }
    if (ctrl && e.key.toLowerCase() === "x") {
      e.preventDefault();
      void runCommand("edit.cut");
      return;
    }
    if (ctrl && e.key.toLowerCase() === "v") {
      e.preventDefault();
      void runCommand("edit.paste");
      return;
    }
    if (ctrl && e.key.toLowerCase() === "b") {
      e.preventDefault();
      void runCommand("format.bold");
      return;
    }
    if (ctrl && e.key.toLowerCase() === "i") {
      e.preventDefault();
      void runCommand("format.italic");
      return;
    }
    if (ctrl && e.key.toLowerCase() === "u") {
      e.preventDefault();
      void runCommand("format.underline");
      return;
    }
    if (ctrl && e.key.toLowerCase() === "f") {
      e.preventDefault();
      setShowFindReplaceModal(true);
      return;
    }
    if (ctrl && e.key.toLowerCase() === "h") {
      e.preventDefault();
      setShowFindReplaceModal(true);
      return;
    }
    if (ctrl && e.key === "`") {
      e.preventDefault();
      setShowFormulas((v) => !v);
      return;
    }

    const move = (dr: number, dc: number, extend: boolean) => {
      e.preventDefault();
      if (extend) {
        setSelection((prev) => ({
          start: prev.start,
          end: {
            row: Math.max(1, Math.min(maxRow, prev.end.row + dr)),
            col: Math.max(1, Math.min(maxCol, prev.end.col + dc)),
          },
        }));
      } else {
        setSelection((prev) => {
          const next = moveCell(prev.start, dr, dc);
          return { start: next, end: next };
        });
      }
    };

    if (e.key === "ArrowUp") return move(-1, 0, e.shiftKey);
    if (e.key === "ArrowDown") return move(1, 0, e.shiftKey);
    if (e.key === "ArrowLeft") return move(0, -1, e.shiftKey);
    if (e.key === "ArrowRight") return move(0, 1, e.shiftKey);
    if (e.key === "Tab") return move(0, e.shiftKey ? -1 : 1, false);
    if (e.key === "Enter") return move(e.shiftKey ? -1 : 1, 0, false);
    if (e.key === "F2") {
      e.preventDefault();
      if (sheetProtected) {
        onNotify("Sheet is protected. Unprotect it in Review tab to edit.", true);
        return;
      }
      setEditingCell(activeCell);
      setCellDraft(getCellRawInput(activeSheetIdx, activeCell));
      return;
    }
    if (e.key === "Delete" || e.key === "Backspace") {
      e.preventDefault();
      if (selectedOverImageId) {
        deleteImageById(selectedOverImageId);
        return;
      }
      const inCellImg = inCellImageMap.get(activeCell.toUpperCase());
      if (inCellImg) {
        deleteImageById(inCellImg.id);
        return;
      }
      void runCommand("edit.clearContents");
      return;
    }
    if (!ctrl && !e.altKey && e.key.length === 1) {
      e.preventDefault();
      if (sheetProtected) {
        onNotify("Sheet is protected. Unprotect it in Review tab to edit.", true);
        return;
      }
      setEditingCell(activeCell);
      setCellDraft(e.key);
    }
  };

  // Find & Replace helpers (supports Match Case, Whole Cell, Find Next, Replace, Replace All)
  const cellMatchesFind = (val: string, q: string) => {
    const a = findMatchCase ? val : val.toLowerCase();
    const b = findMatchCase ? q : q.toLowerCase();
    return findWholeCell ? a.trim() === b.trim() : a.includes(b);
  };

  const handleFindJump = () => {
    const q = findQuery.trim();
    if (!q || !currentSheet) return;
    const startLinear = (selection.start.row - 1) * maxCol + selection.start.col;
    const total = maxRow * maxCol;
    for (let step = 1; step <= total; step++) {
      const idx = (startLinear + step - 1) % total;
      const r = Math.floor(idx / maxCol) + 1;
      const c = (idx % maxCol) + 1;
      const ref = `${colToLetters(c)}${r}`;
      const disp = getCellDisplay(activeSheetIdx, ref);
      const raw = getCellRawInput(activeSheetIdx, ref);
      if (cellMatchesFind(disp, q) || cellMatchesFind(raw, q)) {
        setSelection({ start: { row: r, col: c }, end: { row: r, col: c } });
        onNotify(`Found "${findQuery}" at ${ref}.`);
        return;
      }
    }
    onNotify(`No cell matching "${findQuery}" on this sheet.`, true);
  };

  const handleReplaceCurrent = () => {
    const q = findQuery;
    if (!q) return;
    const raw = getCellRawInput(activeSheetIdx, activeCell);
    if (!cellMatchesFind(raw, q)) {
      handleFindJump();
      return;
    }
    const nextVal = findWholeCell
      ? replaceQuery
      : raw.replace(new RegExp(q.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), findMatchCase ? "g" : "gi"), replaceQuery);
    commitCellValue(activeCell, nextVal);
    onNotify(`Replaced in ${activeCell}.`);
    handleFindJump();
  };

  const handleReplaceAll = () => {
    const q = findQuery;
    if (!q || !currentSheet) return;
    const escaped = q.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const re = new RegExp(escaped, findMatchCase ? "g" : "gi");
    const edits: XlsxCellEdit[] = [];
    for (let r = 1; r <= maxRow; r++) {
      for (let c = 1; c <= maxCol; c++) {
        const ref = `${colToLetters(c)}${r}`;
        const raw = getCellRawInput(activeSheetIdx, ref);
        if (!raw || !cellMatchesFind(raw, q)) continue;
        const nextVal = findWholeCell ? replaceQuery : raw.replace(re, replaceQuery);
        const isF = nextVal.trimStart().startsWith("=");
        edits.push({
          sheet_index: activeSheetIdx,
          cell_ref: ref,
          value: isF ? nextVal.trimStart().slice(1) : nextVal,
          formula: isF ? nextVal.trimStart().slice(1) : null,
          is_formula: isF,
        });
      }
    }
    if (edits.length > 0) {
      applyEdits(edits);
      onNotify(`Replaced ${edits.length} cell(s) matching "${q}".`);
    } else {
      onNotify(`No cells matched "${q}".`, true);
    }
  };

  // File import / create
  const handleImportXlsx = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    try {
      const b64 = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(String(reader.result ?? ""));
        reader.onerror = () => reject(new Error("Failed to read file."));
        reader.readAsDataURL(file);
      });
      const entry = await importXlsxFile("Templete", file.name, b64);
      onNotify(`Imported ${entry.rel_path} into GridCraft.`);
      await refreshFiles();
      await loadWorkbook(entry.rel_path);
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    }
  };

  const handleCreateOrDuplicate = async () => {
    if (!newName.trim()) {
      onNotify("Enter a workbook filename.", true);
      return;
    }
    try {
      const entry = await createXlsxFile(newFolder, newName.trim(), copyFrom);
      setShowNewDialog(false);
      setNewName("");
      setCopyFrom(null);
      await refreshFiles();
      await loadWorkbook(entry.rel_path);
      onNotify(`Created ${entry.rel_path}.`);
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    }
  };

  const filteredFiles = useMemo(() => {
    const q = search.trim().toLowerCase();
    return q
      ? files.filter(
          (f) => f.filename.toLowerCase().includes(q) || f.folder.toLowerCase().includes(q)
        )
      : files;
  }, [files, search]);

  const templateFiles = filteredFiles.filter((f) => f.folder.toLowerCase() === "templete");
  const filingFiles = filteredFiles.filter((f) => f.folder.toLowerCase() !== "templete");

  const visibleRowNumbers = useMemo(() => {
    const arr: number[] = [];
    const filter = colFilter.trim().toLowerCase();
    for (let r = 1; r <= maxRow; r++) {
      if (activeHiddenRows.has(r)) continue;
      if (!filter || r === 1) {
        arr.push(r);
        continue;
      }
      let match = false;
      for (let c = 1; c <= maxCol; c++) {
        if (getCellDisplay(activeSheetIdx, `${colToLetters(c)}${r}`).toLowerCase().includes(filter)) {
          match = true;
          break;
        }
      }
      if (match) arr.push(r);
    }
    return arr;
  }, [maxRow, maxCol, colFilter, activeSheetIdx, activeHiddenRows, getCellDisplay]);

  const visibleColIndices = useMemo(() => {
    const cols: number[] = [];
    for (let c = 1; c <= maxCol; c++) {
      if (!activeHiddenCols.has(c)) cols.push(c);
    }
    return cols;
  }, [maxCol, activeHiddenCols]);

  // Native layout zoom scaling (NO CSS transform: scale(...) so position: sticky headers & Freeze Panes stay 100% glued at 50%-200%!)
  const zoomScale = zoom / 100;
  const scaledRowHeaderW = Math.max(26, Math.round(42 * zoomScale));
  const scaledColHeaderH = Math.max(18, Math.round(24 * zoomScale));

  const frozenRowTopMap = useMemo(() => {
    const map = new Map<number, number>();
    if (freezeRows <= 0) return map;
    let top = showHeadings ? scaledColHeaderH : 0;
    for (const r of visibleRowNumbers) {
      if (r > freezeRows) break;
      map.set(r, top);
      top += Math.max(14, Math.round(getBaseRowHeightPx(r) * zoomScale));
    }
    return map;
  }, [freezeRows, showHeadings, scaledColHeaderH, visibleRowNumbers, getBaseRowHeightPx, zoomScale]);

  const frozenColLeftMap = useMemo(() => {
    const map = new Map<number, number>();
    if (freezeCols <= 0) return map;
    let left = showHeadings ? scaledRowHeaderW : 0;
    for (const c of visibleColIndices) {
      if (c > freezeCols) break;
      map.set(c, left);
      left += Math.max(24, Math.round(getBaseColWidthPx(c) * zoomScale));
    }
    return map;
  }, [freezeCols, showHeadings, scaledRowHeaderW, visibleColIndices, getBaseColWidthPx, zoomScale]);

  // Scaled coordinate maps for exact "over_cells" image overlay projection at any zoom (50%-200%)
  const { colLeftPxMap, colWidthPxMap } = useMemo(() => {
    const leftMap = new Map<number, number>();
    const widthMap = new Map<number, number>();
    let x = showHeadings ? scaledRowHeaderW : 0;
    for (const c of visibleColIndices) {
      const w = Math.max(24, Math.round(getBaseColWidthPx(c) * zoomScale));
      leftMap.set(c, x);
      widthMap.set(c, w);
      x += w;
    }
    return { colLeftPxMap: leftMap, colWidthPxMap: widthMap };
  }, [showHeadings, scaledRowHeaderW, visibleColIndices, getBaseColWidthPx, zoomScale]);

  const { rowTopPxMap, rowHeightPxMap } = useMemo(() => {
    const topMap = new Map<number, number>();
    const heightMap = new Map<number, number>();
    let y = showHeadings ? scaledColHeaderH : 0;
    for (const r of visibleRowNumbers) {
      const h = Math.max(14, Math.round(getBaseRowHeightPx(r) * zoomScale));
      topMap.set(r, y);
      heightMap.set(r, h);
      y += h;
    }
    return { rowTopPxMap: topMap, rowHeightPxMap: heightMap };
  }, [showHeadings, scaledColHeaderH, visibleRowNumbers, getBaseRowHeightPx, zoomScale]);

  const activeSheetImages = useMemo(
    () => sheetImages[activeSheetIdx] ?? [],
    [sheetImages, activeSheetIdx]
  );

  const inCellImageMap = useMemo(() => {
    const map = new Map<string, XlsxSheetImage>();
    for (const img of activeSheetImages) {
      if (img.placement === "in_cell") {
        map.set(img.cell_ref.toUpperCase(), img);
      }
    }
    return map;
  }, [activeSheetImages]);

  const overCellsImages = useMemo(
    () => activeSheetImages.filter((im) => im.placement === "over_cells"),
    [activeSheetImages]
  );

  const activeInCellImage = useMemo(
    () => inCellImageMap.get(activeCell.toUpperCase()) ?? null,
    [inCellImageMap, activeCell]
  );

  const convertBlobToRasterDataUrl = useCallback(
    async (blob: Blob): Promise<{ dataUrl: string; width: number; height: number }> => {
      const rawUrl = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(String(reader.result ?? ""));
        reader.onerror = () => reject(new Error("Failed to read image."));
        reader.readAsDataURL(blob);
      });
      const loadedImg = await new Promise<HTMLImageElement>((resolve, reject) => {
        const img = new window.Image();
        img.onload = () => resolve(img);
        img.onerror = () => reject(new Error("Unsupported image format."));
        img.src = rawUrl;
      });
      const w = loadedImg.naturalWidth || 240;
      const h = loadedImg.naturalHeight || 120;
      const isPngOrJpg = blob.type === "image/png" || blob.type === "image/jpeg";
      if (isPngOrJpg) {
        return { dataUrl: rawUrl, width: w, height: h };
      }
      const canvas = document.createElement("canvas");
      canvas.width = w;
      canvas.height = h;
      const ctx = canvas.getContext("2d");
      if (!ctx) return { dataUrl: rawUrl, width: w, height: h };
      ctx.drawImage(loadedImg, 0, 0, w, h);
      return { dataUrl: canvas.toDataURL("image/png"), width: w, height: h };
    },
    []
  );

  const handleInsertImageBlob = useCallback(
    async (blob: Blob, altText: string, placement: "in_cell" | "over_cells") => {
      try {
        const { dataUrl, width, height } = await convertBlobToRasterDataUrl(blob);
        const r = selection.start.row;
        const c = selection.start.col;
        const enclosing = activeMerges.find(
          (m) => r >= m.start_row && r <= m.end_row && c >= m.start_col && c <= m.end_col
        );
        const fromRow = enclosing ? enclosing.start_row : r;
        const fromCol = enclosing ? enclosing.start_col : c;
        const originRef = `${colToLetters(fromCol)}${fromRow}`;
        const toRow =
          placement === "in_cell"
            ? enclosing
              ? enclosing.end_row
              : fromRow
            : enclosing
              ? enclosing.end_row
              : Math.min(maxRow, fromRow + Math.max(2, Math.min(7, Math.round(height / 32))));
        const toCol =
          placement === "in_cell"
            ? enclosing
              ? enclosing.end_col
              : fromCol
            : enclosing
              ? enclosing.end_col
              : Math.min(maxCol, fromCol + Math.max(1, Math.min(5, Math.round(width / 110))));

        const newImg: XlsxSheetImage = {
          id: `${placement}_${activeSheetIdx}_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
          placement,
          cell_ref: originRef,
          from_row: fromRow,
          from_col: fromCol,
          to_row: toRow,
          to_col: toCol,
          alt_text: altText.trim() || "Picture",
          data_url: dataUrl,
          width_px: width,
          height_px: height,
        };

        setSheetImages((prev) => {
          const cur = prev[activeSheetIdx] ?? [];
          const filtered =
            placement === "in_cell"
              ? cur.filter(
                  (im) => !(im.placement === "in_cell" && im.cell_ref.toUpperCase() === originRef)
                )
              : cur;
          return { ...prev, [activeSheetIdx]: [...filtered, newImg] };
        });
        setImagesDirty(true);
        if (placement === "over_cells") {
          setSelectedOverImageId(newImg.id);
        } else {
          setSelectedOverImageId(null);
        }
        onNotify(
          placement === "in_cell"
            ? `Placed picture in cell ${originRef}. Click Save to persist into workbook.`
            : `Inserted picture over cells at ${originRef}. Click Save to persist.`
        );
      } catch (err) {
        onNotify(err instanceof Error ? err.message : String(err), true);
      }
    },
    [convertBlobToRasterDataUrl, selection.start, activeMerges, maxRow, maxCol, activeSheetIdx, onNotify]
  );

  const toggleImagePlacement = useCallback(
    (img: XlsxSheetImage) => {
      setHoveredImageToggle(null);
      if (img.placement === "over_cells") {
        // Place in Cell (top-left corner cell or its enclosing merge)
        const enclosing = activeMerges.find(
          (m) =>
            img.from_row >= m.start_row &&
            img.from_row <= m.end_row &&
            img.from_col >= m.start_col &&
            img.from_col <= m.end_col
        );
        const fr = enclosing ? enclosing.start_row : img.from_row;
        const fc = enclosing ? enclosing.start_col : img.from_col;
        const tr = enclosing ? enclosing.end_row : img.from_row;
        const tc = enclosing ? enclosing.end_col : img.from_col;
        const oref = `${colToLetters(fc)}${fr}`;
        setSheetImages((prev) => {
          const cur = prev[activeSheetIdx] ?? [];
          const next = cur
            .filter(
              (other) =>
                other.id === img.id ||
                !(other.placement === "in_cell" && other.cell_ref.toUpperCase() === oref)
            )
            .map((other) =>
              other.id === img.id
                ? {
                    ...other,
                    placement: "in_cell" as const,
                    cell_ref: oref,
                    from_row: fr,
                    from_col: fc,
                    to_row: tr,
                    to_col: tc,
                  }
                : other
            );
          return { ...prev, [activeSheetIdx]: next };
        });
        setSelectedOverImageId(null);
        setSelection({ start: { row: fr, col: fc }, end: { row: fr, col: fc } });
        setImagesDirty(true);
        onNotify(`Placed picture in cell ${oref}.`);
      } else {
        // Place over Cells (lift out of the cell into floating overlay)
        const spanR = Math.max(img.to_row, img.from_row + (img.to_row === img.from_row ? 2 : 0));
        const spanC = Math.max(img.to_col, img.from_col + (img.to_col === img.from_col ? 1 : 0));
        setSheetImages((prev) => {
          const cur = prev[activeSheetIdx] ?? [];
          const next = cur.map((other) =>
            other.id === img.id
              ? {
                  ...other,
                  placement: "over_cells" as const,
                  to_row: Math.min(maxRow, spanR),
                  to_col: Math.min(maxCol, spanC),
                }
              : other
          );
          return { ...prev, [activeSheetIdx]: next };
        });
        setSelectedOverImageId(img.id);
        setImagesDirty(true);
        onNotify("Placed picture over cells. Drag to move or click 'Place in Cell' to snap back.");
      }
    },
    [activeMerges, activeSheetIdx, maxRow, maxCol, onNotify]
  );

  const deleteImageById = useCallback(
    (imgId: string) => {
      setSheetImages((prev) => {
        const cur = prev[activeSheetIdx] ?? [];
        return { ...prev, [activeSheetIdx]: cur.filter((im) => im.id !== imgId) };
      });
      setSelectedOverImageId((cur) => (cur === imgId ? null : cur));
      setHoveredImageToggle(null);
      setImagesDirty(true);
      onNotify("Deleted picture from sheet. Click Save to persist.");
    },
    [activeSheetIdx, onNotify]
  );

  const handlePicFileChange = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    const cleanName = file.name.replace(/\.[^/.]+$/, "") || "Picture";
    await handleInsertImageBlob(file, cleanName, picInsertModeRef.current);
  };

  const handleGridPaste = (e: React.ClipboardEvent<HTMLDivElement>) => {
    if (editingCell) return;
    const items = e.clipboardData?.items;
    if (!items) return;
    for (let i = 0; i < items.length; i++) {
      if (items[i].type.startsWith("image/")) {
        const blob = items[i].getAsFile();
        if (blob) {
          e.preventDefault();
          void handleInsertImageBlob(blob, "Pasted Picture", "in_cell");
          return;
        }
      }
    }
  };

  const normSel = useMemo(() => normalizeSelection(selection), [selection]);
  const a4ColBreak = pageOrientation === "landscape" ? (paperSize === "Letter" ? 13 : 14) : paperSize === "Letter" ? 6 : 6;
  const a4RowBreak = pageOrientation === "landscape" ? (paperSize === "Letter" ? 33 : 35) : paperSize === "Letter" ? 42 : 44;

  // Theme tokens (Light Excel-Paper default matching Image 7, plus 1-click Dark GridCraft Canvas!)
  const chromeBg = isLight ? "bg-[#F3F3F3] text-[#1F2937]" : "bg-[#181E29] text-[#E2E8F0]";
  const chromeBorder = isLight ? "border-[#DADADA]" : "border-[#2D3748]";
  const cardBg = isLight
    ? "bg-white border-[#E0E0E0] shadow-[0_1px_2px_rgba(0,0,0,0.05)]"
    : "bg-[#222A3A] border-[#334155] shadow-sm";
  const btnGhost = isLight
    ? "text-[#374151] hover:bg-[#EAEAEA] active:bg-[#DFDFDF]"
    : "text-[#CBD5E1] hover:bg-[#2E384D] active:bg-[#374151]";
  const btnActive = isLight
    ? "bg-[#E2EFE8] text-[#107C41] ring-1 ring-[#107C41]/30"
    : "bg-emerald-500/20 text-emerald-300 ring-1 ring-emerald-500/40";
  const inputCls = isLight
    ? "border-[#D1D5DB] bg-white text-[#111827] placeholder:text-[#9CA3AF]"
    : "border-[#334155] bg-[#161B26] text-[#F1F5F9] placeholder:text-[#64748B]";

  return (
    <div
      className={`relative flex h-[calc(100vh-7.25rem)] min-h-[580px] overflow-hidden rounded-xl border shadow-sm ${chromeBg} ${chromeBorder}`}
    >
      {/* Collapsible Left Workspace File Drawer */}
      {drawerOpen && (
        <aside
          className={`flex w-64 shrink-0 flex-col border-r ${chromeBorder} ${
            isLight ? "bg-[#F8F9FA]" : "bg-[#151A24]"
          }`}
        >
          <div className={`border-b p-2.5 ${chromeBorder}`}>
            <div className="mb-2 flex items-center justify-between">
              <span className="text-[11px] font-bold uppercase tracking-wider text-[#107C41]">
                Workspace Workbooks
              </span>
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  onClick={() => void refreshFiles()}
                  className={`rounded p-1 ${btnGhost}`}
                  title="Refresh workbook list"
                >
                  <RefreshCw className="h-3.5 w-3.5" />
                </button>
                <button
                  type="button"
                  onClick={() => setDrawerOpen(false)}
                  className={`rounded p-1 ${btnGhost}`}
                  title="Collapse drawer for full-width sheet"
                >
                  <PanelLeftClose className="h-3.5 w-3.5" />
                </button>
              </div>
            </div>
            <div className="relative">
              <Search className="pointer-events-none absolute left-2.5 top-2 h-3.5 w-3.5 opacity-50" />
              <input
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Search .xlsx files..."
                className={`w-full rounded-md border py-1.5 pl-8 pr-2 text-xs focus:border-[#107C41] focus:outline-none ${inputCls}`}
              />
            </div>
            <div className="mt-2 grid grid-cols-3 gap-1">
              <button
                type="button"
                onClick={() => {
                  setCopyFrom(null);
                  setNewFolder("Templete");
                  setShowNewDialog(true);
                }}
                className={`flex items-center justify-center gap-1 rounded border py-1 text-[10px] font-semibold ${chromeBorder} ${btnGhost}`}
              >
                <FilePlus2 className="h-3 w-3" /> New
              </button>
              <button
                type="button"
                disabled={!selectedPath}
                onClick={() => {
                  if (!selectedPath) return;
                  setCopyFrom(selectedPath);
                  setNewFolder("Claims");
                  setNewName(`Copy_${selectedPath.split("/").pop() ?? "sheet.xlsx"}`);
                  setShowNewDialog(true);
                }}
                className={`flex items-center justify-center gap-1 rounded border py-1 text-[10px] font-semibold disabled:opacity-40 ${chromeBorder} ${btnGhost}`}
              >
                <Copy className="h-3 w-3" /> Clone
              </button>
              <button
                type="button"
                onClick={() => fileInputRef.current?.click()}
                className={`flex items-center justify-center gap-1 rounded border py-1 text-[10px] font-semibold ${chromeBorder} ${btnGhost}`}
              >
                <Upload className="h-3 w-3" /> Import
              </button>
              <input
                ref={fileInputRef}
                type="file"
                accept=".xlsx"
                className="hidden"
                onChange={(e) => void handleImportXlsx(e)}
              />
            </div>
          </div>

          <div className="scroll-region-y flex-1 space-y-3 p-2 text-xs">
            <div>
              <button
                type="button"
                onClick={() => setTemplatesOpen((v) => !v)}
                className="flex w-full items-center gap-1.5 px-1.5 py-1 text-[10px] font-bold uppercase tracking-wider opacity-65"
              >
                {templatesOpen ? <ChevronDown className="h-3 w-3" /> : <ChevronRight className="h-3 w-3" />}
                <LayoutTemplate className="h-3 w-3" /> Templates ({templateFiles.length})
              </button>
              {templatesOpen && (
                <div className="mt-1 space-y-0.5">
                  {templateFiles.map((f) => (
                    <button
                      key={f.rel_path}
                      type="button"
                      onClick={() => void loadWorkbook(f.rel_path)}
                      className={`flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left transition-colors ${
                        selectedPath === f.rel_path ? btnActive : btnGhost
                      }`}
                    >
                      <FileSpreadsheet className="h-3.5 w-3.5 shrink-0 text-[#107C41]" />
                      <span className="truncate font-medium">{f.filename}</span>
                    </button>
                  ))}
                </div>
              )}
            </div>

            <div>
              <button
                type="button"
                onClick={() => setFilingsOpen((v) => !v)}
                className="flex w-full items-center gap-1.5 px-1.5 py-1 text-[10px] font-bold uppercase tracking-wider opacity-65"
              >
                {filingsOpen ? <ChevronDown className="h-3 w-3" /> : <ChevronRight className="h-3 w-3" />}
                <FolderOpen className="h-3 w-3" /> Filings &amp; Claims ({filingFiles.length})
              </button>
              {filingsOpen && (
                <div className="mt-1 space-y-0.5">
                  {filingFiles.map((f) => (
                    <button
                      key={f.rel_path}
                      type="button"
                      onClick={() => void loadWorkbook(f.rel_path)}
                      className={`flex w-full flex-col rounded-md px-2 py-1.5 text-left transition-colors ${
                        selectedPath === f.rel_path ? btnActive : btnGhost
                      }`}
                    >
                      <span className="flex items-center gap-1.5 truncate font-medium">
                        <FileSpreadsheet className="h-3.5 w-3.5 shrink-0 text-sky-600" />
                        <span className="truncate">{f.filename}</span>
                      </span>
                      <span className="pl-5 text-[10px] opacity-60">{f.folder}</span>
                    </button>
                  ))}
                  {filingFiles.length === 0 && (
                    <p className="px-2 py-2 text-[11px] opacity-60">No generated workbooks yet.</p>
                  )}
                </div>
              )}
            </div>
          </div>
        </aside>
      )}

      {/* Main Excel/GridCraft Studio Area */}
      <section className="flex min-w-0 flex-1 flex-col overflow-hidden">
        {/* 1. Top Title Bar & Quick Access Toolbar (QAT) — Exact Image 7 Feel */}
        <div className={`flex h-9 shrink-0 items-center justify-between gap-2 px-2.5 text-xs border-b ${chromeBorder}`}>
          {/* Left QAT Cluster */}
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => setDrawerOpen((o) => !o)}
              className={`rounded p-1.5 ${btnGhost}`}
              title={drawerOpen ? "Hide Workbooks Drawer" : "Browse Workbooks & Templates"}
            >
              {drawerOpen ? <PanelLeftClose className="h-3.5 w-3.5" /> : <PanelLeftOpen className="h-3.5 w-3.5" />}
            </button>

            {/* AutoSave Toggle Pill */}
            <button
              type="button"
              onClick={() => setAutoSave((v) => !v)}
              className="ml-0.5 flex items-center gap-1.5 rounded px-1.5 py-0.5 text-[11px] font-medium"
              title="AutoSave pending workbook edits after 1.5s"
            >
              <span className="opacity-80">AutoSave</span>
              <span
                className={`relative inline-flex h-4 w-7 items-center rounded-full border transition-colors ${
                  autoSave
                    ? "border-[#107C41] bg-[#107C41]"
                    : isLight
                      ? "border-[#9CA3AF] bg-[#E5E7EB]"
                      : "border-[#475569] bg-[#334155]"
                }`}
              >
                <span
                  className={`inline-block h-2.5 w-2.5 rounded-full bg-white shadow transition-transform ${
                    autoSave ? "translate-x-3.5" : "translate-x-0.5"
                  }`}
                />
              </span>
            </button>

            <div className={`mx-0.5 h-4 w-px ${isLight ? "bg-[#D4D4D4]" : "bg-[#334155]"}`} />

            <button
              type="button"
              onClick={() => setDrawerOpen(true)}
              className={`rounded p-1 ${btnGhost}`}
              title="Workbook Explorer"
            >
              <Home className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              disabled={!selectedPath || unsavedCount === 0 || saving}
              onClick={() => void runCommand("file.save")}
              className={`relative rounded p-1 disabled:opacity-35 ${
                unsavedCount > 0 ? "text-[#107C41] hover:bg-[#E2EFE8]" : btnGhost
              }`}
              title="Save Workbook (Ctrl+S)"
            >
              {saving ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Save className="h-3.5 w-3.5" />}
              {unsavedCount > 0 && (
                <span className="absolute right-0.5 top-0.5 h-1.5 w-1.5 rounded-full bg-[#107C41]" />
              )}
            </button>
            <button
              type="button"
              disabled={undoStack.length === 0}
              onClick={() => void runCommand("edit.undo")}
              className={`rounded p-1 disabled:opacity-35 ${btnGhost}`}
              title="Undo (Ctrl+Z)"
            >
              <Undo2 className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              disabled={redoStack.length === 0}
              onClick={() => void runCommand("edit.redo")}
              className={`rounded p-1 disabled:opacity-35 ${btnGhost}`}
              title="Redo (Ctrl+Y)"
            >
              <Redo2 className="h-3.5 w-3.5" />
            </button>
          </div>

          {/* Center Workbook Filename */}
          <div className="flex min-w-0 items-center gap-2 truncate">
            <span className="truncate text-[13px] font-semibold tracking-tight">
              {workbook?.filename?.replace(/\.xlsx$/i, "") ?? "GridCraft Spreadsheet Studio"}
            </span>
            {unsavedCount > 0 && (
              <span className="rounded-full bg-amber-500/15 px-2 py-0.5 text-[10px] font-semibold text-amber-600">
                {unsavedCount} unsaved
              </span>
            )}
          </div>

          {/* Right Quick Actions + Canvas Theme Toggle + Powered by GridCraft Attribution */}
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => void runCommand("view.toggleTheme")}
              className={`inline-flex items-center gap-1 rounded-md border px-2 py-1 text-[11px] font-medium ${chromeBorder} ${btnGhost}`}
              title={isLight ? "Switch to Dark GridCraft Canvas" : "Switch to Light Excel-Paper Mode"}
            >
              {isLight ? <Moon className="h-3.5 w-3.5" /> : <Sun className="h-3.5 w-3.5 text-amber-400" />}
              <span className="hidden xl:inline">{isLight ? "Dark" : "Light"}</span>
            </button>

            <button
              type="button"
              disabled={!selectedPath}
              onClick={() => void runCommand("file.openExcel")}
              className={`inline-flex items-center gap-1 rounded-md border px-2 py-1 text-[11px] font-medium disabled:opacity-40 ${chromeBorder} ${btnGhost}`}
              title="Open directly in Microsoft Excel / LibreOffice"
            >
              <ExternalLink className="h-3 w-3" />
              <span className="hidden lg:inline">Open in Excel</span>
            </button>

            <button
              type="button"
              disabled={!selectedPath || syncing}
              onClick={() => void runCommand("file.syncDb")}
              className="inline-flex items-center gap-1 rounded-md border border-[#107C41]/35 bg-[#107C41]/10 px-2 py-1 text-[11px] font-semibold text-[#107C41] hover:bg-[#107C41]/20 disabled:opacity-40"
              title="Reload from disk and sync to SQLite database"
            >
              {syncing ? <Loader2 className="h-3 w-3 animate-spin" /> : <Database className="h-3 w-3" />}
              <span className="hidden lg:inline">Sync DB</span>
            </button>

            {/* Required Compact Powered by GridCraft Attribution Badge + Hover Card */}
            <div
              className="relative"
              onMouseEnter={() => setAttrHover(true)}
              onMouseLeave={() => setAttrHover(false)}
            >
              <button
                type="button"
                onClick={() => void openExternalUrl("https://getartcraft.com/apps/gridcraft")}
                className="inline-flex items-center gap-1 rounded-full border border-[#107C41]/35 bg-[#107C41]/10 px-2 py-0.5 text-[10px] font-semibold text-[#107C41] hover:bg-[#107C41]/20"
                aria-label="Powered by GridCraft (open-source attribution)"
              >
                <Info className="h-3 w-3" />
                <span>Powered by GridCraft</span>
              </button>

              {attrHover && (
                <div
                  className={`absolute right-0 top-full z-50 mt-1 w-80 rounded-xl border p-3.5 text-xs shadow-2xl ${
                    isLight ? "border-[#D4D4D4] bg-white text-[#111827]" : "border-[#334155] bg-[#1E2536] text-[#F1F5F9]"
                  }`}
                >
                  <p className="font-semibold">GridCraft Attribution &amp; Open Architecture</p>
                  <p className="mt-1 text-[11px] leading-relaxed opacity-80">
                    Inspired by the open-source pure-Rust spreadsheet architecture of{" "}
                    <span className="font-semibold text-[#107C41]">GridCraft by ArtCraft</span>{" "}
                    (<code className="text-[10px]">storytold/gridcraft</code>,{" "}
                    <span className="font-medium">{meta.license}</span>).
                  </p>
                  <div className="mt-2.5 flex flex-col gap-1.5">
                    <button
                      type="button"
                      onClick={() => void openExternalUrl("https://getartcraft.com/apps/gridcraft")}
                      className={`flex items-center justify-between rounded-lg border px-2.5 py-1.5 text-[11px] font-medium text-[#107C41] ${chromeBorder} ${btnGhost}`}
                    >
                      <span>https://getartcraft.com/apps/gridcraft</span>
                      <ExternalLink className="h-3 w-3" />
                    </button>
                    <button
                      type="button"
                      onClick={() => void openExternalUrl("https://craft.wiki/apps/gridcraft/overview/")}
                      className={`flex items-center justify-between rounded-lg border px-2.5 py-1.5 text-[11px] font-medium text-sky-600 ${chromeBorder} ${btnGhost}`}
                    >
                      <span>https://craft.wiki/apps/gridcraft/overview/</span>
                      <ExternalLink className="h-3 w-3" />
                    </button>
                  </div>
                </div>
              )}
            </div>
          </div>
        </div>

        {/* 2. Full 9-Tab Excel/GridCraft Ribbon Strip */}
        <div className="shrink-0">
          <div className="flex items-center gap-0.5 overflow-x-auto px-3 pt-1">
            {RIBBON_TABS.map((t) => {
              const active = ribbonTab === t.id;
              return (
                <button
                  key={t.id}
                  type="button"
                  onClick={() => {
                    setRibbonTab(t.id);
                    setOpenMenu(null);
                  }}
                  className={`relative shrink-0 px-2.5 py-1.5 text-xs transition-colors ${
                    active
                      ? "font-semibold text-[#107C41]"
                      : isLight
                        ? "text-[#4B5563] hover:text-[#111827]"
                        : "text-[#94A3B8] hover:text-white"
                  }`}
                >
                  {t.label}
                  {active && (
                    <span className="absolute bottom-0 left-2 right-2 h-[2.5px] rounded-full bg-[#107C41]" />
                  )}
                </button>
              );
            })}
          </div>

          {/* Elevated White Ribbon Toolbar Card (exact Image 7 style) */}
          <div className={`mx-2 mb-1.5 mt-0.5 rounded-lg border px-2.5 py-1.5 ${cardBg}`}>
            {/* HOME TAB */}
            {ribbonTab === "home" && (
              <div className="flex flex-wrap items-center gap-2 text-[11px]">
                {/* Clipboard Group (Paste / Paste Special / Cut / Copy / Format Painter) */}
                <div className="flex items-center gap-1 pr-2 border-r border-[#E5E7EB]/80">
                  <div className="relative flex items-center">
                    <button
                      type="button"
                      onClick={() => void runCommand("edit.paste")}
                      className={`flex flex-col items-center rounded-l px-1.5 py-1 ${btnGhost}`}
                      title="Paste (Ctrl+V)"
                    >
                      <Clipboard className="h-4 w-4 text-amber-600" />
                      <span className="mt-0.5 text-[10px]">Paste</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => setOpenMenu((m) => (m === "paste" ? null : "paste"))}
                      className={`self-stretch rounded-r px-0.5 ${btnGhost}`}
                      title="Paste Options"
                    >
                      <ChevronDown className="h-3 w-3" />
                    </button>
                    {openMenu === "paste" && (
                      <div className={`absolute left-0 top-full z-40 mt-1 w-40 rounded-lg border p-1 shadow-xl ${cardBg}`}>
                        <button
                          type="button"
                          onClick={() => void runCommand("edit.paste")}
                          className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}
                        >
                          Paste (Default)
                        </button>
                        <button
                          type="button"
                          onClick={() => void runCommand("edit.pasteValues")}
                          className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}
                        >
                          Paste Values Only
                        </button>
                        <button
                          type="button"
                          onClick={() => void runCommand("edit.pasteFormulas")}
                          className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}
                        >
                          Paste Formulas
                        </button>
                      </div>
                    )}
                  </div>
                  <div className="flex flex-col gap-0.5">
                    <button
                      type="button"
                      onClick={() => void runCommand("edit.cut")}
                      className={`rounded p-1 ${btnGhost}`}
                      title="Cut (Ctrl+X)"
                    >
                      <Scissors className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => void runCommand("edit.copy")}
                      className={`rounded p-1 ${btnGhost}`}
                      title="Copy (Ctrl+C)"
                    >
                      <Copy className="h-3.5 w-3.5" />
                    </button>
                  </div>
                  <button
                    type="button"
                    onClick={() => void runCommand("format.formatPainter")}
                    className={`flex flex-col items-center rounded px-1.5 py-1 ${
                      formatPainterStyle ? btnActive : btnGhost
                    }`}
                    title="Format Painter: copy style from active cell to next clicked cell"
                  >
                    <Paintbrush className="h-3.5 w-3.5 text-amber-500" />
                    <span className="mt-0.5 text-[9px] leading-tight">Painter</span>
                  </button>
                </div>

                {/* Font Group */}
                <div className="flex flex-col gap-1 pr-2 border-r border-[#E5E7EB]/80">
                  <div className="flex items-center gap-1">
                    <select
                      aria-label="Font family"
                      value={activeCellStyle.font_name ?? "Calibri"}
                      onChange={(e) => void runCommand("format.fontName", { fontName: e.target.value })}
                      className={`h-6 w-24 rounded border px-1.5 text-[11px] ${inputCls}`}
                    >
                      {FONT_FAMILIES.map((f) => (
                        <option key={f} value={f}>{f}</option>
                      ))}
                    </select>
                    <select
                      aria-label="Font size"
                      value={Math.round(activeCellStyle.font_size ?? 11)}
                      onChange={(e) => void runCommand("format.fontSize", { fontSize: Number(e.target.value) })}
                      className={`h-6 w-12 rounded border px-1 text-[11px] ${inputCls}`}
                    >
                      {FONT_SIZES.map((sz) => (
                        <option key={sz} value={sz}>{sz}</option>
                      ))}
                    </select>
                    <button
                      type="button"
                      onClick={() => void runCommand("format.fontSizeStep", { delta: 1 })}
                      className={`rounded px-1 py-0.5 text-[11px] font-bold ${btnGhost}`}
                      title="Increase Font Size"
                    >
                      A+
                    </button>
                    <button
                      type="button"
                      onClick={() => void runCommand("format.fontSizeStep", { delta: -1 })}
                      className={`rounded px-1 py-0.5 text-[10px] font-bold ${btnGhost}`}
                      title="Decrease Font Size"
                    >
                      A-
                    </button>
                  </div>
                  <div className="flex items-center gap-0.5">
                    <button
                      type="button"
                      onClick={() => void runCommand("format.bold")}
                      className={`rounded p-1 ${activeCellStyle.bold ? btnActive : btnGhost}`}
                      title="Bold (Ctrl+B)"
                    >
                      <Bold className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => void runCommand("format.italic")}
                      className={`rounded p-1 ${activeCellStyle.italic ? btnActive : btnGhost}`}
                      title="Italic (Ctrl+I)"
                    >
                      <Italic className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => void runCommand("format.underline")}
                      className={`rounded p-1 ${activeCellStyle.underline ? btnActive : btnGhost}`}
                      title="Underline (Ctrl+U)"
                    >
                      <Underline className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => void runCommand("format.strike")}
                      className={`rounded p-1 ${activeCellStyle.strike ? btnActive : btnGhost}`}
                      title="Strikethrough"
                    >
                      <Strikethrough className="h-3.5 w-3.5" />
                    </button>

                    {/* Borders Popover */}
                    <div className="relative">
                      <button
                        type="button"
                        onClick={() => setOpenMenu((m) => (m === "borders" ? null : "borders"))}
                        className={`flex items-center rounded p-1 ${btnGhost}`}
                        title="Cell Borders"
                      >
                        <Grid3X3 className="h-3.5 w-3.5" />
                        <ChevronDown className="h-2.5 w-2.5" />
                      </button>
                      {openMenu === "borders" && (
                        <div className={`absolute left-0 top-full z-40 mt-1 w-40 rounded-lg border p-1 shadow-xl ${cardBg}`}>
                          {(
                            [
                              ["All Thin Borders", "thin"],
                              ["Medium Box", "medium"],
                              ["Accounting Total (Double)", "double_bottom"],
                              ["No Borders", "none"],
                            ] as const
                          ).map(([lbl, preset]) => (
                            <button
                              key={preset}
                              type="button"
                              onClick={() => void runCommand("format.border", { preset })}
                              className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}
                            >
                              {lbl}
                            </button>
                          ))}
                        </div>
                      )}
                    </div>

                    {/* Fill Color Popover */}
                    <div className="relative">
                      <button
                        type="button"
                        onClick={() => setOpenMenu((m) => (m === "fill" ? null : "fill"))}
                        className={`flex items-center rounded p-1 ${btnGhost}`}
                        title="Fill Color"
                      >
                        <PaintBucket className="h-3.5 w-3.5" />
                        <span
                          className="ml-0.5 h-2.5 w-2.5 rounded-sm border border-black/20"
                          style={{ backgroundColor: activeCellStyle.bg_color ?? "#FEF08A" }}
                        />
                      </button>
                      {openMenu === "fill" && (
                        <div className={`absolute left-0 top-full z-40 mt-1 w-44 rounded-lg border p-2 shadow-xl ${cardBg}`}>
                          <p className="mb-1.5 text-[10px] font-semibold opacity-70">Fill Color</p>
                          <div className="grid grid-cols-5 gap-1.5">
                            {FILL_SWATCHES.map((sw) => (
                              <button
                                key={sw.value}
                                type="button"
                                title={sw.label}
                                onClick={() => void runCommand("format.fillColor", { color: sw.value })}
                                className="h-5 w-5 rounded border border-black/20 transition hover:scale-110"
                                style={{
                                  backgroundColor: sw.value === "none" ? "#FFFFFF" : sw.value,
                                  backgroundImage:
                                    sw.value === "none"
                                      ? "linear-gradient(135deg, transparent 45%, #EF4444 45%, #EF4444 55%, transparent 55%)"
                                      : undefined,
                                }}
                              />
                            ))}
                          </div>
                        </div>
                      )}
                    </div>

                    {/* Font Color Popover */}
                    <div className="relative">
                      <button
                        type="button"
                        onClick={() => setOpenMenu((m) => (m === "fontColor" ? null : "fontColor"))}
                        className={`flex items-center rounded p-1 ${btnGhost}`}
                        title="Font Color"
                      >
                        <Type className="h-3.5 w-3.5" />
                        <span
                          className="ml-0.5 h-2.5 w-2.5 rounded-sm border border-black/20"
                          style={{ backgroundColor: activeCellStyle.font_color ?? "#DC2626" }}
                        />
                      </button>
                      {openMenu === "fontColor" && (
                        <div className={`absolute left-0 top-full z-40 mt-1 w-40 rounded-lg border p-2 shadow-xl ${cardBg}`}>
                          <p className="mb-1.5 text-[10px] font-semibold opacity-70">Font Color</p>
                          <div className="grid grid-cols-4 gap-1.5">
                            {FONT_SWATCHES.map((sw) => (
                              <button
                                key={sw.value}
                                type="button"
                                title={sw.label}
                                onClick={() => void runCommand("format.fontColor", { color: sw.value })}
                                className="h-5 w-5 rounded border border-black/20 transition hover:scale-110"
                                style={{ backgroundColor: sw.value }}
                              />
                            ))}
                          </div>
                        </div>
                      )}
                    </div>
                  </div>
                </div>

                {/* Alignment Group */}
                <div className="flex flex-col gap-1 pr-2 border-r border-[#E5E7EB]/80">
                  <div className="flex items-center gap-0.5">
                    <button
                      type="button"
                      onClick={() => void runCommand("format.vAlign", { align: "top" })}
                      className={`rounded p-1 ${activeCellStyle.v_align === "top" ? btnActive : btnGhost}`}
                      title="Top Align"
                    >
                      <AlignVerticalJustifyStart className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => void runCommand("format.vAlign", { align: "center" })}
                      className={`rounded p-1 ${activeCellStyle.v_align === "center" ? btnActive : btnGhost}`}
                      title="Middle Align"
                    >
                      <AlignVerticalJustifyCenter className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => void runCommand("format.vAlign", { align: "bottom" })}
                      className={`rounded p-1 ${activeCellStyle.v_align === "bottom" ? btnActive : btnGhost}`}
                      title="Bottom Align"
                    >
                      <AlignVerticalJustifyEnd className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => void runCommand("format.wrapText")}
                      className={`ml-1 inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] ${
                        activeCellStyle.wrap_text ? btnActive : btnGhost
                      }`}
                      title="Wrap Text"
                    >
                      <WrapText className="h-3.5 w-3.5" />
                      <span>Wrap Text</span>
                    </button>
                  </div>
                  <div className="flex items-center gap-0.5">
                    <button
                      type="button"
                      onClick={() => void runCommand("format.hAlign", { align: "left" })}
                      className={`rounded p-1 ${activeCellStyle.h_align === "left" ? btnActive : btnGhost}`}
                      title="Align Left"
                    >
                      <AlignLeft className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => void runCommand("format.hAlign", { align: "center" })}
                      className={`rounded p-1 ${activeCellStyle.h_align === "center" ? btnActive : btnGhost}`}
                      title="Align Center"
                    >
                      <AlignCenter className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => void runCommand("format.hAlign", { align: "right" })}
                      className={`rounded p-1 ${activeCellStyle.h_align === "right" ? btnActive : btnGhost}`}
                      title="Align Right"
                    >
                      <AlignRight className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => void runCommand("format.indentStep", { delta: -1 })}
                      className={`rounded p-1 ${btnGhost}`}
                      title="Decrease Indent"
                    >
                      <IndentDecrease className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => void runCommand("format.indentStep", { delta: 1 })}
                      className={`rounded p-1 ${btnGhost}`}
                      title="Increase Indent"
                    >
                      <IndentIncrease className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => void runCommand("format.mergeCenter")}
                      className={`ml-1 inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] ${btnGhost}`}
                      title="Merge & Center selected range (or unmerge active merged cell)"
                    >
                      <Combine className="h-3.5 w-3.5 text-sky-600" />
                      <span>Merge &amp; Center</span>
                    </button>
                  </div>
                </div>

                {/* Number Format Group */}
                <div className="flex flex-col gap-1 pr-2 border-r border-[#E5E7EB]/80">
                  <select
                    aria-label="Number format"
                    value={
                      NUM_FORMAT_OPTIONS.some((o) => o.code === activeCellStyle.num_fmt)
                        ? activeCellStyle.num_fmt ?? "General"
                        : "General"
                    }
                    onChange={(e) => void runCommand("format.numFmt", { code: e.target.value })}
                    className={`h-6 w-32 rounded border px-1.5 text-[11px] ${inputCls}`}
                  >
                    {NUM_FORMAT_OPTIONS.map((o) => (
                      <option key={o.code} value={o.code}>{o.label}</option>
                    ))}
                  </select>
                  <div className="flex items-center gap-0.5">
                    <button
                      type="button"
                      onClick={() => void runCommand("format.numFmt", { code: '"RM "#,##0.00' })}
                      className={`rounded px-1.5 py-0.5 font-semibold ${btnGhost}`}
                      title="Malaysian Ringgit (RM #,##0.00)"
                    >
                      RM
                    </button>
                    <button
                      type="button"
                      onClick={() => void runCommand("format.numFmt", { code: "0%" })}
                      className={`rounded px-1.5 py-0.5 font-semibold ${btnGhost}`}
                      title="Percent Style"
                    >
                      %
                    </button>
                    <button
                      type="button"
                      onClick={() => void runCommand("format.numFmt", { code: "#,##0.00" })}
                      className={`rounded px-1.5 py-0.5 font-semibold ${btnGhost}`}
                      title="Comma Style"
                    >
                      ,
                    </button>
                    <button
                      type="button"
                      onClick={() => void runCommand("format.decimalStep", { delta: 1 })}
                      className={`rounded px-1 py-0.5 font-mono text-[10px] ${btnGhost}`}
                      title="Increase Decimal"
                    >
                      .00
                    </button>
                    <button
                      type="button"
                      onClick={() => void runCommand("format.decimalStep", { delta: -1 })}
                      className={`rounded px-1 py-0.5 font-mono text-[10px] ${btnGhost}`}
                      title="Decrease Decimal"
                    >
                      .0
                    </button>
                  </div>
                </div>

                {/* Styles Group (Conditional Formatting / Format as Table / Cell Styles) */}
                <div className="flex items-center gap-1 pr-2 border-r border-[#E5E7EB]/80">
                  <div className="relative">
                    <button
                      type="button"
                      onClick={() => setOpenMenu((m) => (m === "condFmt" ? null : "condFmt"))}
                      className={`flex flex-col items-center rounded px-1.5 py-1 ${
                        condFmtMode !== "none" ? btnActive : btnGhost
                      }`}
                    >
                      <Sparkles className="h-4 w-4 text-amber-500" />
                      <span className="text-[9px] leading-tight">Conditional</span>
                    </button>
                    {openMenu === "condFmt" && (
                      <div className={`absolute left-0 top-full z-40 mt-1 w-44 rounded-lg border p-1 shadow-xl ${cardBg}`}>
                        {(
                          [
                            ["Highlight > 0 (Green)", "gt_zero"],
                            ["Highlight Negative (Red)", "negative"],
                            ["Top 20% Values", "top_values"],
                            ["Inline Data Bars", "data_bars"],
                            ["Duplicate Values", "duplicates"],
                            ["Text Contains...", "text_contains"],
                            ["Clear Rules", "none"],
                          ] as Array<[string, CondFormatMode]>
                        ).map(([lbl, mode]) => (
                          <button
                            key={mode}
                            type="button"
                            onClick={() => {
                              if (mode === "text_contains") {
                                const q = window.prompt("Highlight cells containing text:", condTextQuery || "RM");
                                if (q !== null) {
                                  setCondTextQuery(q);
                                  setCondFmtMode("text_contains");
                                }
                              } else {
                                setCondFmtMode(mode);
                              }
                              setOpenMenu(null);
                            }}
                            className={`block w-full rounded px-2 py-1 text-left text-[11px] ${
                              condFmtMode === mode ? btnActive : btnGhost
                            }`}
                          >
                            {lbl}
                          </button>
                        ))}
                      </div>
                    )}
                  </div>

                  <button
                    type="button"
                    onClick={() => void runCommand("format.asTable")}
                    className={`flex flex-col items-center rounded px-1.5 py-1 ${btnGhost}`}
                    title="Format selected range as styled table"
                  >
                    <Table2 className="h-4 w-4 text-sky-600" />
                    <span className="text-[9px] leading-tight">As Table</span>
                  </button>

                  <div className="relative">
                    <button
                      type="button"
                      onClick={() => setOpenMenu((m) => (m === "cellStyles" ? null : "cellStyles"))}
                      className={`flex flex-col items-center rounded px-1.5 py-1 ${btnGhost}`}
                    >
                      <Palette className="h-4 w-4 text-emerald-600" />
                      <span className="text-[9px] leading-tight">Cell Styles</span>
                    </button>
                    {openMenu === "cellStyles" && (
                      <div className={`absolute left-0 top-full z-40 mt-1 w-44 rounded-lg border p-1 shadow-xl ${cardBg}`}>
                        {CELL_STYLE_PRESETS.map((p) => (
                          <button
                            key={p.label}
                            type="button"
                            onClick={() => void runCommand("format.cellStyle", { override: p.override })}
                            className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}
                          >
                            {p.label}
                          </button>
                        ))}
                      </div>
                    )}
                  </div>
                </div>

                {/* Cells Group (Insert / Delete / Auto-Fit Format) */}
                <div className="flex items-center gap-1 pr-2 border-r border-[#E5E7EB]/80">
                  <div className="relative">
                    <button
                      type="button"
                      onClick={() => setOpenMenu((m) => (m === "insertCells" ? null : "insertCells"))}
                      className={`flex flex-col items-center rounded px-1.5 py-1 ${btnGhost}`}
                    >
                      <Plus className="h-4 w-4 text-[#107C41]" />
                      <span className="text-[9px] leading-tight">Insert ▾</span>
                    </button>
                    {openMenu === "insertCells" && (
                      <div className={`absolute left-0 top-full z-40 mt-1 w-40 rounded-lg border p-1 shadow-xl ${cardBg}`}>
                        <button type="button" onClick={() => void runCommand("sheet.insertRowAbove")} className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}>Insert Row Above</button>
                        <button type="button" onClick={() => void runCommand("sheet.insertRowBelow")} className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}>Insert Row Below</button>
                        <button type="button" onClick={() => void runCommand("sheet.insertColLeft")} className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}>Insert Column Left</button>
                        <button type="button" onClick={() => void runCommand("sheet.insertColRight")} className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}>Insert Column Right</button>
                        <button type="button" onClick={() => void runCommand("sheet.addWorksheet")} className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}>Insert Sheet</button>
                      </div>
                    )}
                  </div>
                  <div className="relative">
                    <button
                      type="button"
                      onClick={() => setOpenMenu((m) => (m === "deleteCells" ? null : "deleteCells"))}
                      className={`flex flex-col items-center rounded px-1.5 py-1 ${btnGhost}`}
                    >
                      <Trash2 className="h-4 w-4 text-rose-500" />
                      <span className="text-[9px] leading-tight">Delete ▾</span>
                    </button>
                    {openMenu === "deleteCells" && (
                      <div className={`absolute left-0 top-full z-40 mt-1 w-36 rounded-lg border p-1 shadow-xl ${cardBg}`}>
                        <button type="button" onClick={() => void runCommand("sheet.deleteRow")} className={`block w-full rounded px-2 py-1 text-left text-[11px] text-rose-600 ${btnGhost}`}>Delete Row</button>
                        <button type="button" onClick={() => void runCommand("sheet.deleteCol")} className={`block w-full rounded px-2 py-1 text-left text-[11px] text-rose-600 ${btnGhost}`}>Delete Column</button>
                      </div>
                    )}
                  </div>
                  <div className="relative">
                    <button
                      type="button"
                      onClick={() => setOpenMenu((m) => (m === "formatCells" ? null : "formatCells"))}
                      className={`flex flex-col items-center rounded px-1.5 py-1 ${btnGhost}`}
                    >
                      <Columns3 className="h-4 w-4 text-sky-600" />
                      <span className="text-[9px] leading-tight">Format ▾</span>
                    </button>
                    {openMenu === "formatCells" && (
                      <div className={`absolute right-0 top-full z-40 mt-1 w-44 rounded-lg border p-1 shadow-xl ${cardBg}`}>
                        <button type="button" onClick={() => void runCommand("sheet.autoFitCol")} className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}>Auto-Fit Column Width</button>
                        <button type="button" onClick={() => void runCommand("sheet.autoFitRow")} className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}>Auto-Fit Row Height</button>
                        <button type="button" onClick={() => void runCommand("sheet.hideRow")} className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}>Hide Row</button>
                        <button type="button" onClick={() => void runCommand("sheet.unhideRows")} className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}>Unhide All Rows</button>
                        <button type="button" onClick={() => void runCommand("sheet.hideCol")} className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}>Hide Column</button>
                        <button type="button" onClick={() => void runCommand("sheet.unhideCols")} className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}>Unhide All Columns</button>
                        <button type="button" onClick={() => { setShowFormatDialog(true); setOpenMenu(null); }} className={`block w-full rounded px-2 py-1 text-left text-[11px] font-semibold text-[#107C41] ${btnGhost}`}>Format Cells Dialog...</button>
                      </div>
                    )}
                  </div>
                </div>

                {/* Editing Group (AutoSum Dropdown / Fill Down & Right / Clear / Sort & Filter / Find & Replace) */}
                <div className="flex items-center gap-1">
                  <div className="flex flex-col gap-0.5">
                    <div className="relative flex items-center">
                      <button
                        type="button"
                        onClick={() => void runCommand("formula.autoSumFn", { fn: "SUM" })}
                        className={`inline-flex items-center gap-1 rounded-l px-1.5 py-0.5 font-semibold text-[#107C41] ${btnGhost}`}
                        title="AutoSum column above active cell"
                      >
                        <Sigma className="h-3.5 w-3.5" /> AutoSum
                      </button>
                      <button
                        type="button"
                        onClick={() => setOpenMenu((m) => (m === "autoSum" ? null : "autoSum"))}
                        className={`rounded-r px-0.5 py-0.5 ${btnGhost}`}
                        title="More AutoSum functions"
                      >
                        <ChevronDown className="h-3 w-3" />
                      </button>
                      {openMenu === "autoSum" && (
                        <div className={`absolute right-0 top-full z-40 mt-1 w-32 rounded-lg border p-1 shadow-xl ${cardBg}`}>
                          {(["SUM", "AVERAGE", "COUNT", "MAX", "MIN"] as const).map((fn) => (
                            <button
                              key={fn}
                              type="button"
                              onClick={() => void runCommand("formula.autoSumFn", { fn })}
                              className={`block w-full rounded px-2 py-1 text-left text-[11px] font-medium ${btnGhost}`}
                            >
                              {fn}
                            </button>
                          ))}
                        </div>
                      )}
                    </div>
                    <div className="flex items-center gap-0.5">
                      <div className="relative">
                        <button
                          type="button"
                          onClick={() => setOpenMenu((m) => (m === "fillDir" ? null : "fillDir"))}
                          className={`rounded px-1.5 py-0.5 text-[10px] ${btnGhost}`}
                        >
                          Fill ▾
                        </button>
                        {openMenu === "fillDir" && (
                          <div className={`absolute right-0 top-full z-40 mt-1 w-28 rounded-lg border p-1 shadow-xl ${cardBg}`}>
                            <button type="button" onClick={() => void runCommand("edit.fillDown")} className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}>Fill Down</button>
                            <button type="button" onClick={() => void runCommand("edit.fillRight")} className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}>Fill Right</button>
                          </div>
                        )}
                      </div>
                      <div className="relative">
                        <button
                          type="button"
                          onClick={() => setOpenMenu((m) => (m === "clear" ? null : "clear"))}
                          className={`rounded px-1.5 py-0.5 text-[10px] ${btnGhost}`}
                        >
                          Clear ▾
                        </button>
                        {openMenu === "clear" && (
                          <div className={`absolute right-0 top-full z-40 mt-1 w-36 rounded-lg border p-1 shadow-xl ${cardBg}`}>
                            <button
                              type="button"
                              onClick={() => void runCommand("edit.clearContents")}
                              className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}
                            >
                              Clear Contents
                            </button>
                            <button
                              type="button"
                              onClick={() => void runCommand("edit.clearFormats")}
                              className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}
                            >
                              Clear Formats
                            </button>
                            <button
                              type="button"
                              onClick={() => void runCommand("edit.clearAll")}
                              className={`block w-full rounded px-2 py-1 text-left text-[11px] text-rose-600 ${btnGhost}`}
                            >
                              Clear All
                            </button>
                          </div>
                        )}
                      </div>
                    </div>
                  </div>

                  <div className="relative">
                    <button
                      type="button"
                      onClick={() => setOpenMenu((m) => (m === "sortFilter" ? null : "sortFilter"))}
                      className={`flex flex-col items-center rounded px-1.5 py-1 ${btnGhost}`}
                    >
                      <ArrowDownAZ className="h-4 w-4 text-sky-600" />
                      <span className="text-[9px] leading-tight">Sort &amp; Filter</span>
                    </button>
                    {openMenu === "sortFilter" && (
                      <div className={`absolute right-0 top-full z-40 mt-1 w-36 rounded-lg border p-1 shadow-xl ${cardBg}`}>
                        <button
                          type="button"
                          onClick={() => void runCommand("data.sort", { asc: true })}
                          className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}
                        >
                          Sort A → Z
                        </button>
                        <button
                          type="button"
                          onClick={() => void runCommand("data.sort", { asc: false })}
                          className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}
                        >
                          Sort Z → A
                        </button>
                        <button
                          type="button"
                          onClick={() => {
                            setShowFilterInput((v) => !v);
                            setOpenMenu(null);
                          }}
                          className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}
                        >
                          Toggle AutoFilter
                        </button>
                      </div>
                    )}
                  </div>

                  <button
                    type="button"
                    onClick={() => setShowFindReplaceModal(true)}
                    className={`flex flex-col items-center rounded px-1.5 py-1 ${
                      showFindReplaceModal || showFindBar ? btnActive : btnGhost
                    }`}
                    title="Find & Replace (Ctrl+F / Ctrl+H)"
                  >
                    <Replace className="h-4 w-4" />
                    <span className="text-[9px] leading-tight">Find &amp; Rep</span>
                  </button>
                </div>
              </div>
            )}

            {/* INSERT TAB */}
            {ribbonTab === "insert" && (
              <div className="flex flex-wrap items-center gap-2 text-xs">
                <button
                  type="button"
                  onClick={() => void runCommand("sheet.insertRowBelow")}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 ${chromeBorder} ${btnGhost}`}
                >
                  <Rows3 className="h-3.5 w-3.5 text-[#107C41]" /> Insert Row
                </button>
                <button
                  type="button"
                  onClick={() => void runCommand("sheet.insertColRight")}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 ${chromeBorder} ${btnGhost}`}
                >
                  <Columns3 className="h-3.5 w-3.5 text-sky-600" /> Insert Column
                </button>
                <button
                  type="button"
                  disabled={!selectedPath || addingSheet}
                  onClick={() => void runCommand("sheet.addWorksheet")}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 disabled:opacity-40 ${chromeBorder} ${btnGhost}`}
                >
                  <FileSpreadsheet className="h-3.5 w-3.5 text-[#107C41]" /> Blank Worksheet
                </button>
                <div className={`h-5 w-px ${isLight ? "bg-[#E5E7EB]" : "bg-[#334155]"}`} />
                <button
                  type="button"
                  disabled={!selectedPath}
                  onClick={() => {
                    picInsertModeRef.current = "in_cell";
                    picFileInputRef.current?.click();
                  }}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 font-medium disabled:opacity-40 ${chromeBorder} ${btnGhost}`}
                >
                  <ImagePlus className="h-3.5 w-3.5 text-[#107C41]" /> Picture (In Cell)
                </button>
                <button
                  type="button"
                  disabled={!selectedPath}
                  onClick={() => {
                    picInsertModeRef.current = "over_cells";
                    picFileInputRef.current?.click();
                  }}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 font-medium disabled:opacity-40 ${chromeBorder} ${btnGhost}`}
                >
                  <ImageIcon className="h-3.5 w-3.5 text-sky-600" /> Picture (Over Cells)
                </button>
                <input
                  ref={picFileInputRef}
                  type="file"
                  accept="image/*"
                  className="hidden"
                  onChange={(e) => void handlePicFileChange(e)}
                />
                <div className={`h-5 w-px ${isLight ? "bg-[#E5E7EB]" : "bg-[#334155]"}`} />
                <button
                  type="button"
                  onClick={() => {
                    setChartType("bar");
                    setShowChartCard(true);
                  }}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 font-medium ${chromeBorder} ${
                    showChartCard && chartType === "bar" ? btnActive : btnGhost
                  }`}
                >
                  <BarChart3 className="h-3.5 w-3.5 text-sky-600" /> Bar Chart
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setChartType("line");
                    setShowChartCard(true);
                  }}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 font-medium ${chromeBorder} ${
                    showChartCard && chartType === "line" ? btnActive : btnGhost
                  }`}
                >
                  <BarChart3 className="h-3.5 w-3.5 text-emerald-600" /> Line Chart
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setChartType("pie");
                    setShowChartCard(true);
                  }}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 font-medium ${chromeBorder} ${
                    showChartCard && chartType === "pie" ? btnActive : btnGhost
                  }`}
                >
                  <PieChartIcon className="h-3.5 w-3.5 text-amber-500" /> Pie Chart
                </button>
                <div className={`h-5 w-px ${isLight ? "bg-[#E5E7EB]" : "bg-[#334155]"}`} />
                <button
                  type="button"
                  onClick={() => {
                    const k = editKey(activeSheetIdx, activeCell);
                    setNoteModalCell(activeCell);
                    setNoteDraft(cellNotes[k] ?? "");
                  }}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 ${chromeBorder} ${btnGhost}`}
                >
                  <MessageSquarePlus className="h-3.5 w-3.5 text-amber-600" /> Cell Note
                </button>
                <button
                  type="button"
                  onClick={() => {
                    const k = editKey(activeSheetIdx, activeCell);
                    setHyperlinkUrl(cellLinks[k] ?? "https://");
                    setHyperlinkLabel(getCellDisplay(activeSheetIdx, activeCell));
                    setShowHyperlinkModal(true);
                  }}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 ${chromeBorder} ${btnGhost}`}
                >
                  <Link2 className="h-3.5 w-3.5 text-sky-600" /> Hyperlink
                </button>
                <button
                  type="button"
                  onClick={() => setShowFxModal(true)}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 font-semibold text-[#107C41] ${chromeBorder} ${btnGhost}`}
                >
                  <span className="font-serif italic">fx</span> Function Picker
                </button>
              </div>
            )}

            {/* DRAW TAB */}
            {ribbonTab === "draw" && (
              <div className="flex flex-wrap items-center gap-2 text-xs">
                <button
                  type="button"
                  onClick={() => setDrawMode((m) => (m === "highlight" ? "off" : "highlight"))}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 font-semibold ${chromeBorder} ${
                    drawMode === "highlight" ? btnActive : btnGhost
                  }`}
                >
                  <Highlighter className="h-3.5 w-3.5 text-amber-500" />
                  {drawMode === "highlight" ? "Highlighter Active (Click Cells)" : "Highlight Marker"}
                </button>
                <div className="flex items-center gap-1">
                  {HIGHLIGHTER_COLORS.map((hc) => (
                    <button
                      key={hc.label}
                      type="button"
                      title={hc.label}
                      onClick={() => {
                        setHighlighterColor(hc.value);
                        setDrawMode("highlight");
                      }}
                      className={`h-6 w-6 rounded-full border-2 ${
                        highlighterColor === hc.value ? "border-[#107C41] scale-110" : "border-black/20"
                      }`}
                      style={{ backgroundColor: hc.value }}
                    />
                  ))}
                </div>
                <button
                  type="button"
                  onClick={() => setDrawMode((m) => (m === "eraser" ? "off" : "eraser"))}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 ${chromeBorder} ${
                    drawMode === "eraser" ? btnActive : btnGhost
                  }`}
                >
                  <Eraser className="h-3.5 w-3.5" /> Eraser
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setHighlights({});
                    setDrawMode("off");
                    onNotify("Cleared all draw highlights.");
                  }}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 text-rose-600 ${chromeBorder} ${btnGhost}`}
                >
                  <Trash2 className="h-3.5 w-3.5" /> Clear Highlights ({Object.keys(highlights).length})
                </button>
              </div>
            )}

            {/* PAGE LAYOUT TAB */}
            {ribbonTab === "page_layout" && (
              <div className="flex flex-wrap items-center gap-2 text-xs">
                <button
                  type="button"
                  onClick={() => {
                    setPageOrientation("portrait");
                    setShowPageBreaks(true);
                  }}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 ${chromeBorder} ${
                    pageOrientation === "portrait" ? btnActive : btnGhost
                  }`}
                >
                  <FileText className="h-3.5 w-3.5" /> Portrait
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setPageOrientation("landscape");
                    setShowPageBreaks(true);
                  }}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 ${chromeBorder} ${
                    pageOrientation === "landscape" ? btnActive : btnGhost
                  }`}
                >
                  <LayoutGrid className="h-3.5 w-3.5" /> Landscape
                </button>
                <div className={`h-5 w-px ${isLight ? "bg-[#E5E7EB]" : "bg-[#334155]"}`} />
                <button
                  type="button"
                  onClick={() => setPaperSize((s) => (s === "A4" ? "Letter" : "A4"))}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 ${chromeBorder} ${btnGhost}`}
                >
                  Size: <strong>{paperSize}</strong>
                </button>
                <div className="relative">
                  <button
                    type="button"
                    onClick={() => setOpenMenu((m) => (m === "margins" ? null : "margins"))}
                    className={`inline-flex items-center gap-1 rounded border px-2.5 py-1.5 ${chromeBorder} ${btnGhost}`}
                  >
                    Margins: <strong className="capitalize">{pageMargins}</strong> <ChevronDown className="h-3 w-3" />
                  </button>
                  {openMenu === "margins" && (
                    <div className={`absolute left-0 top-full z-40 mt-1 w-36 rounded-lg border p-1 shadow-xl ${cardBg}`}>
                      {(["normal", "narrow", "wide"] as const).map((mg) => (
                        <button
                          key={mg}
                          type="button"
                          onClick={() => {
                            setPageMargins(mg);
                            setOpenMenu(null);
                            onNotify(`Page margins set to ${mg}.`);
                          }}
                          className={`block w-full rounded px-2 py-1 text-left text-[11px] capitalize ${
                            pageMargins === mg ? btnActive : btnGhost
                          }`}
                        >
                          {mg} Margins
                        </button>
                      ))}
                    </div>
                  )}
                </div>
                <button
                  type="button"
                  onClick={() => setShowPageBreaks((v) => !v)}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 ${chromeBorder} ${
                    showPageBreaks ? btnActive : btnGhost
                  }`}
                >
                  <Printer className="h-3.5 w-3.5" />
                  {showPageBreaks ? "Page Guides On" : "Page Guides"}
                </button>
                <div className={`h-5 w-px ${isLight ? "bg-[#E5E7EB]" : "bg-[#334155]"}`} />
                <label className="inline-flex cursor-pointer items-center gap-1.5 px-1">
                  <input
                    type="checkbox"
                    checked={showGridlines}
                    onChange={(e) => setShowGridlines(e.target.checked)}
                    className="accent-[#107C41]"
                  />
                  Gridlines
                </label>
                <label className="inline-flex cursor-pointer items-center gap-1.5 px-1">
                  <input
                    type="checkbox"
                    checked={showHeadings}
                    onChange={(e) => setShowHeadings(e.target.checked)}
                    className="accent-[#107C41]"
                  />
                  Headings
                </label>
                {currentSheet?.page_setup && (
                  <span className="ml-auto rounded-full bg-[#107C41]/10 px-2.5 py-0.5 text-[11px] font-medium text-[#107C41]">
                    XML: {currentSheet.page_setup.paper_size === 9 ? "A4" : `Paper #${currentSheet.page_setup.paper_size ?? "Auto"}`} •{" "}
                    {(currentSheet.page_setup.orientation ?? "portrait").toUpperCase()}
                    {currentSheet.page_setup.fit_to_page
                      ? ` • Fit ${currentSheet.page_setup.fit_to_width ?? 1}×${currentSheet.page_setup.fit_to_height ?? 1}`
                      : ""}
                  </span>
                )}
              </div>
            )}

            {/* FORMULAS TAB */}
            {ribbonTab === "formulas" && (
              <div className="flex flex-wrap items-center gap-1.5 text-xs">
                <button
                  type="button"
                  onClick={() => setShowFxModal(true)}
                  className="inline-flex items-center gap-1 rounded bg-[#107C41] px-2.5 py-1.5 font-semibold text-white hover:bg-[#0D6535]"
                >
                  <span className="font-serif italic">fx</span> Insert Function ({EXCEL_FUNCTIONS_CATALOG.length})
                </button>
                <button
                  type="button"
                  onClick={() => void runCommand("formula.autoSumFn", { fn: "SUM" })}
                  className={`inline-flex items-center gap-1 rounded border px-2 py-1 font-semibold text-[#107C41] ${chromeBorder} ${btnGhost}`}
                >
                  <Sigma className="h-3.5 w-3.5" /> AutoSum
                </button>
                <div className={`h-5 w-px ${isLight ? "bg-[#E5E7EB]" : "bg-[#334155]"}`} />
                <button
                  type="button"
                  onClick={() => void runCommand("formula.tracePrecedents")}
                  className={`inline-flex items-center gap-1 rounded border px-2 py-1 ${chromeBorder} ${
                    tracePrecedentsCells.size > 0 ? btnActive : btnGhost
                  }`}
                >
                  <GitBranch className="h-3.5 w-3.5 text-sky-600" /> Trace Precedents
                </button>
                <button
                  type="button"
                  onClick={() => void runCommand("formula.traceDependents")}
                  className={`inline-flex items-center gap-1 rounded border px-2 py-1 ${chromeBorder} ${
                    traceDependentsCells.size > 0 ? btnActive : btnGhost
                  }`}
                >
                  <GitBranch className="h-3.5 w-3.5 rotate-180 text-purple-600" /> Trace Dependents
                </button>
                {(tracePrecedentsCells.size > 0 || traceDependentsCells.size > 0) && (
                  <button
                    type="button"
                    onClick={() => void runCommand("formula.clearTrace")}
                    className={`rounded border px-2 py-1 text-rose-600 ${chromeBorder} ${btnGhost}`}
                  >
                    Remove Arrows
                  </button>
                )}
                <div className={`h-5 w-px ${isLight ? "bg-[#E5E7EB]" : "bg-[#334155]"}`} />
                <button
                  type="button"
                  onClick={() => setShowFormulas((v) => !v)}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1 font-semibold ${chromeBorder} ${
                    showFormulas ? btnActive : btnGhost
                  }`}
                >
                  <Calculator className="h-3.5 w-3.5" />
                  {showFormulas ? "Showing Formulas" : "Show Formulas"}
                </button>
                <button
                  type="button"
                  onClick={() => void runCommand("formula.recalc")}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1 ${chromeBorder} ${btnGhost}`}
                >
                  <RefreshCw className="h-3.5 w-3.5 text-[#107C41]" /> Recalculate Now
                </button>
                <span className="ml-auto text-[11px] opacity-70">
                  {evalMeta.count} formula(s) • {allFormulaErrors.length} error(s)
                </span>
              </div>
            )}

            {/* DATA TAB */}
            {ribbonTab === "data" && (
              <div className="flex flex-wrap items-center gap-1.5 text-xs">
                <button
                  type="button"
                  onClick={() => void runCommand("data.sort", { asc: true })}
                  className={`inline-flex items-center gap-1 rounded border px-2 py-1.5 ${chromeBorder} ${btnGhost}`}
                >
                  <ArrowDownAZ className="h-3.5 w-3.5 text-sky-600" /> Sort A → Z
                </button>
                <button
                  type="button"
                  onClick={() => void runCommand("data.sort", { asc: false })}
                  className={`inline-flex items-center gap-1 rounded border px-2 py-1.5 ${chromeBorder} ${btnGhost}`}
                >
                  <ArrowUpZA className="h-3.5 w-3.5 text-sky-600" /> Sort Z → A
                </button>
                <button
                  type="button"
                  onClick={() => void runCommand("data.removeDuplicates")}
                  className={`inline-flex items-center gap-1 rounded border px-2 py-1.5 ${chromeBorder} ${btnGhost}`}
                >
                  <CopyPlus className="h-3.5 w-3.5 text-amber-600" /> Remove Duplicates
                </button>
                <button
                  type="button"
                  onClick={() => setShowTextToColsModal(true)}
                  className={`inline-flex items-center gap-1 rounded border px-2 py-1.5 ${chromeBorder} ${btnGhost}`}
                >
                  <SplitSquareHorizontal className="h-3.5 w-3.5 text-sky-600" /> Text to Columns
                </button>
                <button
                  type="button"
                  onClick={() => setShowValidationModal(true)}
                  className={`inline-flex items-center gap-1 rounded border px-2 py-1.5 ${chromeBorder} ${btnGhost}`}
                >
                  <ShieldCheck className="h-3.5 w-3.5 text-emerald-600" /> Data Validation
                </button>
                <button
                  type="button"
                  onClick={() => void runCommand("data.trimSelection")}
                  className={`inline-flex items-center gap-1 rounded border px-2 py-1.5 ${chromeBorder} ${btnGhost}`}
                >
                  <Sparkles className="h-3.5 w-3.5 text-amber-500" /> Trim
                </button>
                <div className="flex items-center gap-1">
                  <Filter className="h-3.5 w-3.5 opacity-60" />
                  <input
                    value={colFilter}
                    onChange={(e) => setColFilter(e.target.value)}
                    placeholder="Filter rows..."
                    className={`w-28 rounded border px-2 py-1 text-xs focus:border-[#107C41] focus:outline-none ${inputCls}`}
                  />
                  {colFilter && (
                    <button type="button" onClick={() => setColFilter("")} className={`rounded p-1 ${btnGhost}`}>
                      <X className="h-3.5 w-3.5" />
                    </button>
                  )}
                </div>
                <button
                  type="button"
                  disabled={!selectedPath || syncing}
                  onClick={() => void runCommand("file.syncDb")}
                  className="ml-auto inline-flex items-center gap-1 rounded border border-[#107C41]/35 bg-[#107C41]/10 px-2.5 py-1.5 font-semibold text-[#107C41] hover:bg-[#107C41]/20 disabled:opacity-40"
                >
                  <Database className="h-3.5 w-3.5" /> Sync DB
                </button>
              </div>
            )}

            {/* REVIEW TAB */}
            {ribbonTab === "review" && (
              <div className="flex flex-wrap items-center gap-2 text-xs">
                <button
                  type="button"
                  onClick={() => setShowAuditDrawer((v) => !v)}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 font-semibold ${chromeBorder} ${
                    allFormulaErrors.length > 0
                      ? "border-rose-400 bg-rose-50 text-rose-700"
                      : showAuditDrawer
                        ? btnActive
                        : btnGhost
                  }`}
                >
                  <AlertTriangle className="h-3.5 w-3.5" />
                  Formula Audit ({allFormulaErrors.length} error{allFormulaErrors.length === 1 ? "" : "s"})
                </button>
                <button
                  type="button"
                  onClick={() => {
                    const k = editKey(activeSheetIdx, activeCell);
                    setNoteModalCell(activeCell);
                    setNoteDraft(cellNotes[k] ?? "");
                  }}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 ${chromeBorder} ${btnGhost}`}
                >
                  <MessageSquarePlus className="h-3.5 w-3.5 text-amber-600" />
                  New / Edit Note ({activeCell})
                </button>
                <button
                  type="button"
                  onClick={() => setShowAllNotes((v) => !v)}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 ${chromeBorder} ${
                    showAllNotes ? btnActive : btnGhost
                  }`}
                >
                  <Eye className="h-3.5 w-3.5" /> {showAllNotes ? "Hide All Notes" : "Show All Notes"}
                </button>
                <button
                  type="button"
                  onClick={() => void runCommand("review.deleteNote")}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 text-rose-600 ${chromeBorder} ${btnGhost}`}
                >
                  <Trash2 className="h-3.5 w-3.5" /> Delete Note
                </button>
                <div className={`h-5 w-px ${isLight ? "bg-[#E5E7EB]" : "bg-[#334155]"}`} />
                <button
                  type="button"
                  onClick={() => void runCommand("review.toggleProtect")}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 font-semibold ${chromeBorder} ${
                    sheetProtected ? "border-amber-500 bg-amber-50 text-amber-800" : btnGhost
                  }`}
                >
                  {sheetProtected ? <Lock className="h-3.5 w-3.5" /> : <Unlock className="h-3.5 w-3.5" />}
                  {sheetProtected ? "Sheet Protected (Click to Unlock)" : "Protect Sheet"}
                </button>
                <span className="ml-auto text-[11px] opacity-70">
                  Notes: {Object.keys(cellNotes).length} • Pending: {unsavedCount}
                </span>
              </div>
            )}

            {/* VIEW TAB */}
            {ribbonTab === "view" && (
              <div className="flex flex-wrap items-center gap-2 text-xs">
                <button
                  type="button"
                  onClick={() => {
                    setViewMode("normal");
                    setShowPageBreaks(false);
                  }}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 ${chromeBorder} ${
                    viewMode === "normal" ? btnActive : btnGhost
                  }`}
                >
                  <Grid3X3 className="h-3.5 w-3.5" /> Normal
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setViewMode("page_break");
                    setShowPageBreaks(true);
                  }}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 ${chromeBorder} ${
                    viewMode === "page_break" ? btnActive : btnGhost
                  }`}
                >
                  <LayoutGrid className="h-3.5 w-3.5" /> Page Break Preview
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setViewMode("page_layout");
                    setShowPageBreaks(true);
                  }}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 ${chromeBorder} ${
                    viewMode === "page_layout" ? btnActive : btnGhost
                  }`}
                >
                  <FileText className="h-3.5 w-3.5" /> Page Layout
                </button>
                <div className={`h-5 w-px ${isLight ? "bg-[#E5E7EB]" : "bg-[#334155]"}`} />
                <div className="relative">
                  <button
                    type="button"
                    onClick={() => setOpenMenu((m) => (m === "freezePanes" ? null : "freezePanes"))}
                    className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 font-medium ${chromeBorder} ${
                      freezeRows > 0 || freezeCols > 0 ? btnActive : btnGhost
                    }`}
                  >
                    <Snowflake className="h-3.5 w-3.5 text-sky-500" />
                    Freeze Panes{freezeRows > 0 || freezeCols > 0 ? ` (${freezeRows}R,${freezeCols}C)` : ""} ▾
                  </button>
                  {openMenu === "freezePanes" && (
                    <div className={`absolute left-0 top-full z-40 mt-1 w-48 rounded-lg border p-1 shadow-xl ${cardBg}`}>
                      <button type="button" onClick={() => void runCommand("view.freezeSelection")} className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}>Freeze at Selection ({activeCell})</button>
                      <button type="button" onClick={() => void runCommand("view.freezeTopRow")} className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}>Freeze Top Row</button>
                      <button type="button" onClick={() => void runCommand("view.freezeFirstCol")} className={`block w-full rounded px-2 py-1 text-left text-[11px] ${btnGhost}`}>Freeze First Column</button>
                      <button type="button" onClick={() => void runCommand("view.unfreeze")} className={`block w-full rounded px-2 py-1 text-left text-[11px] text-rose-600 ${btnGhost}`}>Unfreeze Panes</button>
                    </div>
                  )}
                </div>
                <div className={`h-5 w-px ${isLight ? "bg-[#E5E7EB]" : "bg-[#334155]"}`} />
                <button
                  type="button"
                  onClick={() => void runCommand("view.toggleTheme")}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 font-semibold ${chromeBorder} ${btnActive}`}
                >
                  {isLight ? <Moon className="h-3.5 w-3.5" /> : <Sun className="h-3.5 w-3.5" />}
                  {isLight ? "Dark Canvas" : "Light Paper"}
                </button>
                <div className={`h-5 w-px ${isLight ? "bg-[#E5E7EB]" : "bg-[#334155]"}`} />
                <label className="inline-flex cursor-pointer items-center gap-1">
                  <input
                    type="checkbox"
                    checked={showGridlines}
                    onChange={(e) => setShowGridlines(e.target.checked)}
                    className="accent-[#107C41]"
                  />
                  Gridlines
                </label>
                <label className="inline-flex cursor-pointer items-center gap-1">
                  <input
                    type="checkbox"
                    checked={showHeadings}
                    onChange={(e) => setShowHeadings(e.target.checked)}
                    className="accent-[#107C41]"
                  />
                  Headings
                </label>
                <label className="inline-flex cursor-pointer items-center gap-1">
                  <input
                    type="checkbox"
                    checked={showFormulaBar}
                    onChange={(e) => setShowFormulaBar(e.target.checked)}
                    className="accent-[#107C41]"
                  />
                  Formula Bar
                </label>
                <div className="ml-auto flex items-center gap-1">
                  {[50, 75, 100, 120, 150, 200].map((z) => (
                    <button
                      key={z}
                      type="button"
                      onClick={() => setZoom(z)}
                      className={`rounded px-1.5 py-0.5 text-[11px] ${zoom === z ? btnActive : btnGhost}`}
                    >
                      {z}%
                    </button>
                  ))}
                </div>
              </div>
            )}

            {/* AUTOMATE TAB */}
            {ribbonTab === "automate" && (
              <div className="flex flex-wrap items-center gap-2 text-xs">
                <button
                  type="button"
                  disabled={!selectedPath || unsavedCount === 0 || saving}
                  onClick={() => void runCommand("file.save")}
                  className="inline-flex items-center gap-1.5 rounded bg-[#107C41] px-3 py-1.5 font-semibold text-white hover:bg-[#0D6535] disabled:opacity-40"
                >
                  <Save className="h-3.5 w-3.5" /> Save .xlsx to Disk
                </button>
                <button
                  type="button"
                  disabled={!selectedPath || syncing}
                  onClick={() => void runCommand("file.syncDb")}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 font-semibold text-[#107C41] ${chromeBorder} ${btnGhost}`}
                >
                  <Database className="h-3.5 w-3.5" /> Sync DB
                </button>
                <button
                  type="button"
                  disabled={!selectedPath}
                  onClick={() => void runCommand("file.reload")}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 ${chromeBorder} ${btnGhost}`}
                >
                  <RefreshCw className="h-3.5 w-3.5" /> Reload from Disk
                </button>
                <button
                  type="button"
                  disabled={!selectedPath}
                  onClick={() => {
                    onNotify(
                      "Opening workbook in Excel for instant A4 Print / Export PDF, or use Business Filings → Export PDF for 1-click auto-hide A4 PDF export."
                    );
                    void runCommand("file.openExcel");
                  }}
                  className={`inline-flex items-center gap-1.5 rounded border px-2.5 py-1.5 ${chromeBorder} ${btnGhost}`}
                >
                  <Printer className="h-3.5 w-3.5 text-sky-600" /> Export A4 PDF
                </button>
              </div>
            )}

            {/* Inline Quick Find / Filter Strip when toggled */}
            {(showFindBar || showFilterInput) && (
              <div className={`mt-1.5 flex flex-wrap items-center gap-2 border-t pt-1.5 text-xs ${chromeBorder}`}>
                {showFindBar && (
                  <div className="flex items-center gap-1.5">
                    <Search className="h-3.5 w-3.5 opacity-60" />
                    <input
                      value={findQuery}
                      onChange={(e) => setFindQuery(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") handleFindJump();
                      }}
                      placeholder="Find value in sheet..."
                      className={`rounded border px-2 py-0.5 text-xs focus:border-[#107C41] focus:outline-none ${inputCls}`}
                    />
                    <button
                      type="button"
                      onClick={handleFindJump}
                      className="rounded bg-[#107C41] px-2 py-0.5 text-[11px] font-semibold text-white"
                    >
                      Find Next
                    </button>
                    <button
                      type="button"
                      onClick={() => setShowFindBar(false)}
                      className={`rounded p-0.5 ${btnGhost}`}
                    >
                      <X className="h-3.5 w-3.5" />
                    </button>
                  </div>
                )}
                {showFilterInput && (
                  <div className="flex items-center gap-1.5">
                    <Filter className="h-3.5 w-3.5 opacity-60" />
                    <input
                      value={colFilter}
                      onChange={(e) => setColFilter(e.target.value)}
                      placeholder="Filter rows..."
                      className={`rounded border px-2 py-0.5 text-xs focus:border-[#107C41] focus:outline-none ${inputCls}`}
                    />
                    <button
                      type="button"
                      onClick={() => {
                        setColFilter("");
                        setShowFilterInput(false);
                      }}
                      className={`rounded p-0.5 ${btnGhost}`}
                    >
                      <X className="h-3.5 w-3.5" />
                    </button>
                  </div>
                )}
              </div>
            )}
          </div>
        </div>

        {/* 3. Formula Bar (Name Box + × Cancel + ✓ Commit + fx Modal Trigger + Excel Tab/Enter/Blur Formula Input) */}
        {showFormulaBar && (
          <div className={`flex h-8 shrink-0 items-center gap-1.5 border-b px-2 py-1 ${chromeBorder}`}>
            <input
              spellCheck={false}
              value={nameBoxVal}
              onChange={(e) => setNameBoxVal(e.target.value.toUpperCase())}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  const first = nameBoxVal.split(":")[0];
                  const coord = parseCellRef(first);
                  if (coord) {
                    const second = nameBoxVal.split(":")[1];
                    const endCoord = second ? parseCellRef(second) ?? coord : coord;
                    setSelection({ start: coord, end: endCoord });
                    gridContainerRef.current?.focus();
                  }
                }
              }}
              aria-label="Cell name box"
              className={`h-6 w-20 rounded border px-2 text-center font-mono text-xs font-semibold focus:border-[#107C41] focus:outline-none ${inputCls}`}
            />

            <div className="flex items-center gap-0.5">
              <button
                type="button"
                onClick={() => {
                  formulaBarDirtyRef.current = false;
                  setFormulaBarVal(getCellRawInput(activeSheetIdx, activeCell));
                  setEditingCell(null);
                  gridContainerRef.current?.focus();
                }}
                className={`rounded p-1 text-rose-500 ${btnGhost}`}
                title="Cancel edit (Esc)"
              >
                <X className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                onClick={() => {
                  formulaBarDirtyRef.current = false;
                  commitCellValue(activeCell, formulaBarVal);
                  setEditingCell(null);
                  gridContainerRef.current?.focus();
                }}
                className={`rounded p-1 text-[#107C41] ${btnGhost}`}
                title="Commit edit (Enter)"
              >
                <Check className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                onClick={() => setShowFxModal(true)}
                className={`rounded px-1.5 py-0.5 font-serif text-sm italic font-semibold ${btnGhost}`}
                title="Insert Function (fx)"
              >
                fx
              </button>
            </div>

            {activeInCellImage && !formulaBarDirtyRef.current ? (
              <div
                className={`flex h-6 min-w-0 flex-1 items-center justify-between gap-2 rounded border px-2 text-xs ${inputCls}`}
              >
                <div className="flex min-w-0 items-center gap-1.5">
                  <span className="inline-flex items-center gap-1 rounded bg-[#107C41]/12 px-1.5 py-0.5 text-[10px] font-semibold text-[#107C41]">
                    <ImageIcon className="h-3 w-3" />
                    Picture
                  </span>
                  <span className="truncate font-medium">{activeInCellImage.alt_text || "Picture"}</span>
                  <span className="text-[10px] opacity-55">
                    ({activeInCellImage.width_px}×{activeInCellImage.height_px}px)
                  </span>
                </div>
                <div className="flex shrink-0 items-center gap-1">
                  <button
                    type="button"
                    onClick={() => toggleImagePlacement(activeInCellImage)}
                    className={`rounded border px-1.5 py-0.5 text-[10px] font-medium ${chromeBorder} ${btnGhost}`}
                  >
                    Place over Cells
                  </button>
                  <button
                    type="button"
                    onClick={() => deleteImageById(activeInCellImage.id)}
                    className={`rounded border px-1.5 py-0.5 text-[10px] font-medium text-rose-600 ${chromeBorder} ${btnGhost}`}
                  >
                    Remove
                  </button>
                </div>
              </div>
            ) : (
              <input
                ref={formulaBarInputRef}
                spellCheck={false}
                autoComplete="off"
                autoCorrect="off"
                value={formulaBarVal}
                onFocus={() => {
                  formulaBarFocusedRef.current = true;
                }}
                onBlur={() => {
                  formulaBarFocusedRef.current = false;
                  if (formulaBarDirtyRef.current) {
                    formulaBarDirtyRef.current = false;
                    commitCellValue(activeCellRef.current, formulaBarVal);
                  }
                }}
                onChange={(e) => {
                  formulaBarDirtyRef.current = true;
                  setFormulaBarVal(e.target.value);
                }}
                onKeyDown={(e) => {
                  if (e.key === "Tab") {
                    e.preventDefault();
                    formulaBarDirtyRef.current = false;
                    commitCellValue(activeCell, formulaBarVal);
                    setEditingCell(null);
                    const next = moveCell(selection.start, 0, e.shiftKey ? -1 : 1);
                    setSelection({ start: next, end: next });
                    gridContainerRef.current?.focus();
                  } else if (e.key === "Enter") {
                    e.preventDefault();
                    formulaBarDirtyRef.current = false;
                    commitCellValue(activeCell, formulaBarVal);
                    setEditingCell(null);
                    const next = moveCell(selection.start, e.shiftKey ? -1 : 1, 0);
                    setSelection({ start: next, end: next });
                    gridContainerRef.current?.focus();
                  } else if (e.key === "Escape") {
                    e.preventDefault();
                    formulaBarDirtyRef.current = false;
                    setFormulaBarVal(getCellRawInput(activeSheetIdx, activeCell));
                    setEditingCell(null);
                    gridContainerRef.current?.focus();
                  }
                }}
                placeholder="Enter value or formula (e.g. =SUM(E10:E34)) — Tab or Enter to commit & move"
                className={`h-6 min-w-0 flex-1 rounded border px-2.5 font-mono text-xs focus:border-[#107C41] focus:outline-none ${inputCls}`}
              />
            )}
          </div>
        )}

        {/* 4. Spreadsheet Grid Canvas (Native Zoom Scaling — NO CSS transform so sticky headers & Freeze Panes stay 100% glued!) */}
        <div
          ref={gridContainerRef}
          tabIndex={0}
          onKeyDown={handleGridKeyDown}
          onPaste={handleGridPaste}
          onContextMenu={(e) => {
            e.preventDefault();
          }}
          onClick={() => {
            if (openMenu) setOpenMenu(null);
            if (contextMenu) setContextMenu(null);
            if (selectedOverImageId) setSelectedOverImageId(null);
          }}
          className={`scroll-region-y relative flex-1 overflow-auto outline-none ${
            viewMode === "page_layout"
              ? isLight
                ? "bg-[#E2E4E8] p-6"
                : "bg-[#0F131C] p-6"
              : isLight
                ? "bg-white"
                : "bg-[#141923]"
          }`}
        >
          {loading ? (
            <div className="flex h-full items-center justify-center gap-2 text-xs opacity-70">
              <Loader2 className="h-4 w-4 animate-spin text-[#107C41]" />
              Loading workbook styles, merges &amp; formulas into GridCraft...
            </div>
          ) : !workbook || !currentSheet ? (
            <div className="flex h-full flex-col items-center justify-center gap-3 p-8 text-center">
              <div className="flex h-14 w-14 items-center justify-center rounded-2xl bg-[#107C41]/10 text-[#107C41]">
                <FileSpreadsheet className="h-7 w-7" />
              </div>
              <div>
                <h3 className="text-sm font-semibold">GridCraft Spreadsheet Studio</h3>
                <p className="mt-1 max-w-md text-xs opacity-70">
                  Open any template (including <strong>Claim_Form_Template.xlsx</strong>) or generated
                  filing from the workspace drawer to view styled merged cells, evaluate Rust formulas,
                  or edit directly in Excel.
                </p>
              </div>
              <div className="flex flex-wrap items-center justify-center gap-2 text-xs">
                <button
                  type="button"
                  onClick={() => setDrawerOpen(true)}
                  className="inline-flex items-center gap-1.5 rounded-lg bg-[#107C41] px-3.5 py-1.5 font-semibold text-white hover:bg-[#0D6535]"
                >
                  <FolderOpen className="h-3.5 w-3.5" /> Browse Workbooks
                </button>
                <button
                  type="button"
                  onClick={() => void openExternalUrl("https://getartcraft.com/apps/gridcraft")}
                  className={`inline-flex items-center gap-1 rounded-lg border px-3 py-1.5 font-medium text-[#107C41] ${chromeBorder} ${btnGhost}`}
                >
                  GridCraft Official <ExternalLink className="h-3 w-3" />
                </button>
                <button
                  type="button"
                  onClick={() => void openExternalUrl("https://craft.wiki/apps/gridcraft/overview/")}
                  className={`inline-flex items-center gap-1 rounded-lg border px-3 py-1.5 font-medium ${chromeBorder} ${btnGhost}`}
                >
                  GridCraft Wiki <ExternalLink className="h-3 w-3" />
                </button>
              </div>
            </div>
          ) : (
            <div
              className={`relative inline-block min-w-full ${
                viewMode === "page_layout"
                  ? isLight
                    ? "bg-white shadow-xl ring-1 ring-black/10"
                    : "bg-[#161B26] shadow-xl ring-1 ring-white/10"
                  : ""
              }`}
            >
              <table
                className="border-collapse select-none"
                style={{
                  tableLayout: "fixed",
                  fontFamily: '"Calibri", "Segoe UI", system-ui, sans-serif',
                }}
              >
                <colgroup>
                  {showHeadings && <col style={{ width: scaledRowHeaderW }} />}
                  {visibleColIndices.map((colIdx) => {
                    const scaledW = Math.max(24, Math.round(getBaseColWidthPx(colIdx) * zoomScale));
                    return <col key={colIdx} style={{ width: scaledW }} />;
                  })}
                </colgroup>

                {showHeadings && (
                  <thead className="sticky top-0 z-20">
                    <tr style={{ height: scaledColHeaderH }}>
                      <th
                        onClick={() =>
                          setSelection({
                            start: { row: 1, col: 1 },
                            end: { row: maxRow, col: maxCol },
                          })
                        }
                        onContextMenu={(e) => {
                          e.preventDefault();
                          e.stopPropagation();
                        }}
                        style={{
                          position: "sticky",
                          top: 0,
                          left: 0,
                          zIndex: 30,
                          height: scaledColHeaderH,
                          fontSize: `${Math.max(8, Math.round(10 * zoomScale))}px`,
                        }}
                        className={`cursor-pointer border font-medium ${
                          isLight
                            ? "border-[#D4D4D4] bg-[#F3F3F3] text-[#6B7280]"
                            : "border-[#2D3748] bg-[#1E2534] text-[#94A3B8]"
                        }`}
                        title="Select All"
                      >
                        ◢
                      </th>
                      {visibleColIndices.map((colIdx) => {
                        const letter = colToLetters(colIdx);
                        const inSel = colIdx >= normSel.minCol && colIdx <= normSel.maxCol;
                        const isPageBreakRight =
                          (showPageBreaks || viewMode === "page_break") && colIdx === a4ColBreak;
                        const frozenLeft = frozenColLeftMap.get(colIdx);
                        const isFrozenColEdge = freezeCols > 0 && colIdx === freezeCols;
                        return (
                          <th
                            key={letter}
                            onClick={() =>
                              setSelection({
                                start: { row: 1, col: colIdx },
                                end: { row: maxRow, col: colIdx },
                              })
                            }
                            onContextMenu={(e) => {
                              e.preventDefault();
                              e.stopPropagation();
                              if (!(colIdx >= normSel.minCol && colIdx <= normSel.maxCol && normSel.minRow === 1 && normSel.maxRow === maxRow)) {
                                setSelection({
                                  start: { row: 1, col: colIdx },
                                  end: { row: maxRow, col: colIdx },
                                });
                              }
                              setContextMenu({ kind: "col", x: e.clientX, y: e.clientY, col: colIdx });
                            }}
                            className={`relative cursor-pointer border font-medium transition-colors ${
                              inSel
                                ? isLight
                                  ? "border-[#D4D4D4] border-b-2 border-b-[#107C41] bg-[#E2EFE8] font-semibold text-[#107C41]"
                                  : "border-[#2D3748] border-b-2 border-b-emerald-400 bg-emerald-950/60 font-semibold text-emerald-300"
                                : isLight
                                  ? "border-[#D4D4D4] bg-[#F3F3F3] text-[#4B5563] hover:bg-[#E6E6E6]"
                                  : "border-[#2D3748] bg-[#1E2534] text-[#94A3B8] hover:bg-[#2A3347]"
                            }`}
                            style={{
                              position: "sticky",
                              top: 0,
                              left: frozenLeft !== undefined ? frozenLeft : undefined,
                              zIndex: frozenLeft !== undefined ? 26 : 20,
                              height: scaledColHeaderH,
                              fontSize: `${Math.max(8, Math.round(11 * zoomScale))}px`,
                              borderRight: isPageBreakRight
                                ? "2px dashed #2563EB"
                                : isFrozenColEdge
                                  ? "2px solid #107C41"
                                  : undefined,
                            }}
                          >
                            {letter}
                            {/* Drag-to-resize column width handle (double-click to Auto-Fit) */}
                            <div
                              onMouseDown={(e) => {
                                e.stopPropagation();
                                resizeDragRef.current = {
                                  kind: "col",
                                  idx: colIdx,
                                  startX: e.clientX,
                                  startPx: getBaseColWidthPx(colIdx),
                                };
                              }}
                              onDoubleClick={(e) => {
                                e.stopPropagation();
                                void runCommand("sheet.autoFitCol", { col: colIdx });
                              }}
                              className="absolute right-0 top-0 h-full w-1.5 cursor-col-resize hover:bg-[#107C41]/40"
                            />
                          </th>
                        );
                      })}
                    </tr>
                  </thead>
                )}

                <tbody>
                  {visibleRowNumbers.map((r) => {
                    const rowPx = Math.max(14, Math.round(getBaseRowHeightPx(r) * zoomScale));
                    const rowInSel = r >= normSel.minRow && r <= normSel.maxRow;
                    const isPageBreakBottom =
                      (showPageBreaks || viewMode === "page_break") && r === a4RowBreak;
                    const frozenTop = frozenRowTopMap.get(r);
                    const isFrozenRowEdge = freezeRows > 0 && r === freezeRows;

                    return (
                      <tr key={r} style={{ height: rowPx }}>
                        {showHeadings && (
                          <td
                            onClick={() =>
                              setSelection({
                                start: { row: r, col: 1 },
                                end: { row: r, col: maxCol },
                              })
                            }
                            onContextMenu={(e) => {
                              e.preventDefault();
                              e.stopPropagation();
                              if (!(r >= normSel.minRow && r <= normSel.maxRow && normSel.minCol === 1 && normSel.maxCol === maxCol)) {
                                setSelection({
                                  start: { row: r, col: 1 },
                                  end: { row: r, col: maxCol },
                                });
                              }
                              setContextMenu({ kind: "row", x: e.clientX, y: e.clientY, row: r });
                            }}
                            style={{
                              position: "sticky",
                              left: 0,
                              top: frozenTop !== undefined ? frozenTop : undefined,
                              zIndex: frozenTop !== undefined ? 22 : 10,
                              fontSize: `${Math.max(8, Math.round(11 * zoomScale))}px`,
                              borderBottom: isFrozenRowEdge ? "2px solid #107C41" : undefined,
                            }}
                            className={`relative cursor-pointer border text-center transition-colors ${
                              rowInSel
                                ? isLight
                                  ? "border-[#D4D4D4] border-r-2 border-r-[#107C41] bg-[#E2EFE8] font-semibold text-[#107C41]"
                                  : "border-[#2D3748] border-r-2 border-r-emerald-400 bg-emerald-950/60 font-semibold text-emerald-300"
                                : isLight
                                  ? "border-[#D4D4D4] bg-[#F3F3F3] text-[#6B7280] hover:bg-[#E6E6E6]"
                                  : "border-[#2D3748] bg-[#1E2534] text-[#94A3B8] hover:bg-[#2A3347]"
                            }`}
                          >
                            {r}
                            {/* Drag-to-resize row height handle (double-click to Auto-Fit) */}
                            <div
                              onMouseDown={(e) => {
                                e.stopPropagation();
                                resizeDragRef.current = {
                                  kind: "row",
                                  idx: r,
                                  startY: e.clientY,
                                  startPx: getBaseRowHeightPx(r),
                                };
                              }}
                              onDoubleClick={(e) => {
                                e.stopPropagation();
                                void runCommand("sheet.autoFitRow", { row: r });
                              }}
                              className="absolute bottom-0 left-0 h-1.5 w-full cursor-row-resize hover:bg-[#107C41]/40"
                            />
                          </td>
                        )}

                        {visibleColIndices.map((colIdx) => {
                          if (mergeCoveredSet.has(`${r}:${colIdx}`)) {
                            return null;
                          }
                          const mergeInfo = mergeOriginMap.get(`${r}:${colIdx}`);
                          const ref = `${colToLetters(colIdx)}${r}`;
                          const key = editKey(activeSheetIdx, ref);
                          const isOriginActive =
                            selection.start.row === r && selection.start.col === colIdx;
                          const isInRange =
                            r >= normSel.minRow &&
                            r <= normSel.maxRow &&
                            colIdx >= normSel.minCol &&
                            colIdx <= normSel.maxCol;
                          const isEditing = editingCell === ref;
                          const isModified = !!pendingEdits[key];
                          const displayVal = getCellDisplay(activeSheetIdx, ref);
                          const rawUnfmt = getCellUnformattedValue(activeSheetIdx, ref);
                          const numVal = Number(
                            rawUnfmt.trim().replace(/,/g, "").replace(/^RM\s*/i, "").replace(/^\$\s*/, "")
                          );
                          const isNumeric = rawUnfmt.trim() !== "" && Number.isFinite(numVal);
                          const isError = displayVal.startsWith("#");
                          const style = getCellStyle(activeSheetIdx, ref);
                          const noteText = cellNotes[key];
                          const hlColor = highlights[key];
                          const linkUrl = cellLinks[key];
                          const valRule = validationRules[key];
                          const indentLevel = cellIndents[key] ?? 0;
                          const isTracePrecedent = tracePrecedentsCells.has(ref);
                          const isTraceDependent = traceDependentsCells.has(ref);

                          // Conditional formatting visual overlay
                          let condBg: string | undefined;
                          let condColor: string | undefined;
                          let dataBarPct: number | null = null;
                          if (condFmtMode !== "none") {
                            if (condFmtMode === "gt_zero" && isNumeric && numVal > 0) {
                              condBg = "#DCFCE7";
                              condColor = "#166534";
                            } else if (condFmtMode === "negative" && isNumeric && numVal < 0) {
                              condBg = "#FEE2E2";
                              condColor = "#991B1B";
                            } else if (
                              condFmtMode === "top_values" &&
                              isNumeric &&
                              sheetNumericStats.threshold80 > 0 &&
                              numVal >= sheetNumericStats.threshold80
                            ) {
                              condBg = "#FEF08A";
                              condColor = "#854D0E";
                            } else if (
                              condFmtMode === "data_bars" &&
                              isNumeric &&
                              sheetNumericStats.maxVal > 0 &&
                              numVal > 0
                            ) {
                              dataBarPct = Math.min(
                                100,
                                Math.round((numVal / sheetNumericStats.maxVal) * 100)
                              );
                            } else if (
                              condFmtMode === "duplicates" &&
                              rawUnfmt.trim() !== "" &&
                              sheetDuplicateValues.has(rawUnfmt.trim().toLowerCase())
                            ) {
                              condBg = "#FCE7F3";
                              condColor = "#9D174D";
                            } else if (
                              condFmtMode === "text_contains" &&
                              condTextQuery.trim() !== "" &&
                              displayVal.toLowerCase().includes(condTextQuery.trim().toLowerCase())
                            ) {
                              condBg = "#DBEAFE";
                              condColor = "#1E40AF";
                            }
                          }

                          const frozenLeft = frozenColLeftMap.get(colIdx);
                          const isFrozenCell = frozenTop !== undefined || frozenLeft !== undefined;
                          const isFrozenColEdge = freezeCols > 0 && colIdx === freezeCols;

                          // Resolve adaptive background & foreground for Light vs Dark canvas
                          const resolvedBg =
                            hlColor ??
                            condBg ??
                            style.bg_color ??
                            (isModified
                              ? isLight
                                ? "#FFFBEB"
                                : "rgba(245, 158, 11, 0.14)"
                              : isFrozenCell
                                ? isLight
                                  ? "#FFFFFF"
                                  : "#141923"
                                : undefined);

                          let resolvedFg = condColor ?? style.font_color ?? undefined;
                          if (linkUrl) resolvedFg = "#2563EB";
                          if (!isLight && !resolvedBg && (!resolvedFg || isDarkHex(resolvedFg))) {
                            resolvedFg = "#E2E8F0";
                          }
                          if (isError) resolvedFg = "#DC2626";

                          const textAlign =
                            style.h_align === "center" || style.h_align === "centerContinuous"
                              ? "center"
                              : style.h_align === "right"
                                ? "right"
                                : style.h_align === "left"
                                  ? "left"
                                  : isNumeric
                                    ? "right"
                                    : "left";

                          const verticalAlign =
                            style.v_align === "top"
                              ? "top"
                              : style.v_align === "bottom"
                                ? "bottom"
                                : "middle";

                          const defaultBorder = showGridlines
                            ? isLight
                              ? "1px solid #D4D4D4"
                              : "1px solid #263042"
                            : "1px solid transparent";

                          const isBreakRight =
                            (showPageBreaks || viewMode === "page_break") &&
                            colIdx + (mergeInfo ? mergeInfo.colSpan - 1 : 0) === a4ColBreak;

                          const baseFontSizePx = style.font_size
                            ? Math.max(9, Math.min(28, Math.round(style.font_size * 1.18)))
                            : 12;
                          const scaledFontSizePx = Math.max(7, Math.round(baseFontSizePx * zoomScale));
                          const padY = Math.max(1, Math.round(2 * zoomScale));
                          const padX = Math.max(2, Math.round(6 * zoomScale));
                          const indentPx = Math.round(indentLevel * 12 * zoomScale);

                          const cellCss: React.CSSProperties = {
                            backgroundColor: resolvedBg,
                            color: resolvedFg,
                            fontFamily: style.font_name || undefined,
                            fontSize: `${scaledFontSizePx}px`,
                            fontWeight: style.bold || isError ? 700 : 400,
                            fontStyle: style.italic ? "italic" : "normal",
                            textDecoration:
                              [
                                style.underline || linkUrl ? "underline" : "",
                                style.strike ? "line-through" : "",
                              ]
                                .filter(Boolean)
                                .join(" ") || undefined,
                            textAlign,
                            verticalAlign,
                            borderTop: borderEdgeToCss(style.borders?.top) ?? defaultBorder,
                            borderRight: isBreakRight
                              ? "2px dashed #2563EB"
                              : isFrozenColEdge
                                ? "2px solid #107C41"
                                : borderEdgeToCss(style.borders?.right) ?? defaultBorder,
                            borderBottom: isPageBreakBottom
                              ? "2px dashed #2563EB"
                              : isFrozenRowEdge
                                ? "2px solid #107C41"
                                : borderEdgeToCss(style.borders?.bottom) ?? defaultBorder,
                            borderLeft: borderEdgeToCss(style.borders?.left) ?? defaultBorder,
                            padding: `${padY}px ${padX}px ${padY}px ${padX + indentPx}px`,
                            lineHeight: style.wrap_text ? 1.25 : 1.2,
                            position: isFrozenCell ? "sticky" : "relative",
                            top: frozenTop !== undefined ? frozenTop : undefined,
                            left: frozenLeft !== undefined ? frozenLeft : undefined,
                            zIndex:
                              frozenTop !== undefined && frozenLeft !== undefined
                                ? 18
                                : frozenTop !== undefined
                                  ? 15
                                  : frozenLeft !== undefined
                                    ? 14
                                    : undefined,
                          };

                          return (
                            <td
                              key={ref}
                              rowSpan={mergeInfo?.rowSpan}
                              colSpan={mergeInfo?.colSpan}
                              style={cellCss}
                              onContextMenu={(e) => {
                                e.preventDefault();
                                e.stopPropagation();
                                if (!isInRange) {
                                  setSelection({
                                    start: { row: r, col: colIdx },
                                    end: { row: r, col: colIdx },
                                  });
                                }
                                setContextMenu({
                                  kind: "cell",
                                  x: e.clientX,
                                  y: e.clientY,
                                  row: r,
                                  col: colIdx,
                                  ref,
                                });
                              }}
                              onMouseDown={(e) => {
                                if (e.button !== 0) return;
                                // Formula Bar point-mode: if typing a `=` formula in Formula Bar, insert clicked cell ref!
                                if (formulaBarFocusedRef.current && formulaBarVal.trimStart().startsWith("=")) {
                                  e.preventDefault();
                                  const inp = formulaBarInputRef.current;
                                  const start = inp?.selectionStart ?? formulaBarVal.length;
                                  const end = inp?.selectionEnd ?? formulaBarVal.length;
                                  const nextFormula =
                                    formulaBarVal.slice(0, start) + ref + formulaBarVal.slice(end);
                                  formulaBarDirtyRef.current = true;
                                  setFormulaBarVal(nextFormula);
                                  window.setTimeout(() => {
                                    inp?.focus();
                                    inp?.setSelectionRange(start + ref.length, start + ref.length);
                                  }, 0);
                                  return;
                                }
                                // Commit any pending Formula Bar text before changing selection
                                if (formulaBarDirtyRef.current) {
                                  formulaBarDirtyRef.current = false;
                                  commitCellValue(activeCellRef.current, formulaBarVal);
                                }
                                // Format Painter application on click
                                if (formatPainterStyle) {
                                  const raw = getCellRawInput(activeSheetIdx, ref);
                                  const isF = raw.trimStart().startsWith("=");
                                  applyEdits([
                                    {
                                      sheet_index: activeSheetIdx,
                                      cell_ref: ref,
                                      value: isF ? raw.trimStart().slice(1) : raw,
                                      formula: isF ? raw.trimStart().slice(1) : null,
                                      is_formula: isF,
                                      style_override: {
                                        font_name: formatPainterStyle.font_name ?? undefined,
                                        font_size: formatPainterStyle.font_size ?? undefined,
                                        bold: formatPainterStyle.bold ?? false,
                                        italic: formatPainterStyle.italic ?? false,
                                        underline: formatPainterStyle.underline ?? false,
                                        strike: formatPainterStyle.strike ?? false,
                                        font_color: formatPainterStyle.font_color ?? undefined,
                                        bg_color: formatPainterStyle.bg_color ?? "none",
                                        h_align: formatPainterStyle.h_align ?? undefined,
                                        v_align: formatPainterStyle.v_align ?? undefined,
                                        wrap_text: formatPainterStyle.wrap_text ?? false,
                                        num_fmt: formatPainterStyle.num_fmt ?? undefined,
                                      },
                                    },
                                  ]);
                                  setFormatPainterStyle(null);
                                  onNotify(`Applied Format Painter style to ${ref}.`);
                                }
                                if (drawMode === "highlight") {
                                  setHighlights((h) => ({ ...h, [key]: highlighterColor }));
                                  return;
                                }
                                if (drawMode === "eraser") {
                                  setHighlights((h) => {
                                    const cp = { ...h };
                                    delete cp[key];
                                    return cp;
                                  });
                                  return;
                                }
                                if (e.shiftKey) {
                                  setSelection((prev) => ({
                                    start: prev.start,
                                    end: { row: r, col: colIdx },
                                  }));
                                } else {
                                  setSelection({
                                    start: { row: r, col: colIdx },
                                    end: { row: r, col: colIdx },
                                  });
                                  setIsDraggingSel(true);
                                }
                                gridContainerRef.current?.focus();
                              }}
                              onMouseEnter={() => {
                                if (isDraggingSel) {
                                  setSelection((prev) => ({
                                    start: prev.start,
                                    end: { row: r, col: colIdx },
                                  }));
                                }
                              }}
                              onDoubleClick={() => {
                                if (sheetProtected) {
                                  onNotify("Sheet is protected. Unprotect in Review tab to edit.", true);
                                  return;
                                }
                                setSelection({
                                  start: { row: r, col: colIdx },
                                  end: { row: r, col: colIdx },
                                });
                                setEditingCell(ref);
                                setCellDraft(getCellRawInput(activeSheetIdx, ref));
                              }}
                              className={`overflow-hidden ${
                                formatPainterStyle
                                  ? "cursor-copy"
                                  : drawMode === "highlight"
                                    ? "cursor-crosshair"
                                    : "cursor-cell"
                              }`}
                            >
                              {/* Inline Data Bar Conditional Formatting */}
                              {dataBarPct !== null && (
                                <div
                                  className="pointer-events-none absolute inset-y-0.5 left-0.5 rounded-sm bg-sky-500/25"
                                  style={{ width: `${dataBarPct}%` }}
                                />
                              )}

                              {/* Trace Precedents / Dependents Outline */}
                              {isTracePrecedent && (
                                <div className="pointer-events-none absolute inset-0 z-10 ring-2 ring-inset ring-sky-500 bg-sky-500/10" />
                              )}
                              {isTraceDependent && (
                                <div className="pointer-events-none absolute inset-0 z-10 ring-2 ring-inset ring-purple-500 bg-purple-500/10" />
                              )}

                              {/* Selection Range Highlight Overlay */}
                              {isInRange && !isOriginActive && (
                                <div className="pointer-events-none absolute inset-0 bg-[#107C41]/12" />
                              )}

                              {/* Active Cell Excel-Green Outline & Bottom-Right Fill Handle */}
                              {isOriginActive && !isEditing && (
                                <>
                                  <div className="pointer-events-none absolute inset-0 z-10 ring-2 ring-inset ring-[#107C41]" />
                                  <div
                                    onMouseDown={(e) => {
                                      e.stopPropagation();
                                      void runCommand("edit.fillDown");
                                    }}
                                    title="Click fill handle to Fill Down"
                                    className="absolute bottom-0 right-0 z-20 h-[7px] w-[7px] cursor-crosshair border border-white bg-[#107C41]"
                                  />
                                </>
                              )}

                              {/* Review Note Corner Triangle Indicator + Optional Inline Note Popout */}
                              {noteText && (
                                <div
                                  title={`Note: ${noteText}`}
                                  className="absolute right-0 top-0 z-10 h-0 w-0 border-l-[6px] border-t-[6px] border-l-transparent border-t-rose-500"
                                />
                              )}
                              {showAllNotes && noteText && (
                                <div className="pointer-events-none absolute right-1 top-1 z-20 max-w-[140px] truncate rounded bg-amber-100 px-1 py-0.5 text-[9px] font-medium text-amber-900 shadow">
                                  {noteText}
                                </div>
                              )}

                              {/* List Data Validation Inline Dropdown on Active Cell */}
                              {isOriginActive && !isEditing && valRule?.type === "list" && valRule.options && (
                                <select
                                  aria-label={`Select value for ${ref}`}
                                  value={displayVal}
                                  onClick={(e) => e.stopPropagation()}
                                  onChange={(e) => commitCellValue(ref, e.target.value)}
                                  className="absolute right-0.5 top-1/2 z-20 h-4 w-4 -translate-y-1/2 cursor-pointer rounded border border-[#107C41]/40 bg-white text-[10px] opacity-85 hover:opacity-100"
                                >
                                  <option value="">--</option>
                                  {valRule.options.map((opt) => (
                                    <option key={opt} value={opt}>
                                      {opt}
                                    </option>
                                  ))}
                                </select>
                              )}

                              {isEditing ? (
                                <input
                                  autoFocus
                                  spellCheck={false}
                                  autoComplete="off"
                                  value={cellDraft}
                                  onChange={(e) => setCellDraft(e.target.value)}
                                  onBlur={() => {
                                    commitCellValue(ref, cellDraft);
                                    setEditingCell(null);
                                  }}
                                  onKeyDown={(e) => {
                                    e.stopPropagation();
                                    if (e.key === "Enter") {
                                      e.preventDefault();
                                      commitCellValue(ref, cellDraft);
                                      setEditingCell(null);
                                      const next = moveCell({ row: r, col: colIdx }, e.shiftKey ? -1 : 1, 0);
                                      setSelection({ start: next, end: next });
                                      gridContainerRef.current?.focus();
                                    } else if (e.key === "Tab") {
                                      e.preventDefault();
                                      commitCellValue(ref, cellDraft);
                                      setEditingCell(null);
                                      const next = moveCell({ row: r, col: colIdx }, 0, e.shiftKey ? -1 : 1);
                                      setSelection({ start: next, end: next });
                                      gridContainerRef.current?.focus();
                                    } else if (e.key === "Escape") {
                                      setEditingCell(null);
                                      gridContainerRef.current?.focus();
                                    }
                                  }}
                                  className="relative z-20 w-full bg-white/95 px-0.5 font-mono text-xs text-[#111827] ring-2 ring-[#107C41] focus:outline-none"
                                />
                              ) : inCellImageMap.has(ref) ? (
                                (() => {
                                  const cellImg = inCellImageMap.get(ref)!;
                                  const spanRows = mergeInfo?.rowSpan ?? 1;
                                  let cellTotalH = 0;
                                  for (let rr = r; rr < r + spanRows; rr++) {
                                    cellTotalH += Math.max(14, Math.round(getBaseRowHeightPx(rr) * zoomScale));
                                  }
                                  return (
                                    <div
                                      className="relative flex w-full items-center justify-center"
                                      style={{ height: Math.max(16, cellTotalH - padY * 2 - 2) }}
                                    >
                                      <img
                                        src={cellImg.data_url}
                                        alt={cellImg.alt_text || "Picture"}
                                        draggable={false}
                                        className="pointer-events-none max-h-full max-w-full object-contain select-none"
                                      />
                                      {/* SS4 Excel 365 Floating "Place over Cells" Button on Selected In-Cell Image */}
                                      {isOriginActive && (
                                        <div
                                          className="absolute right-0.5 top-0.5 z-30"
                                          onMouseEnter={() => setHoveredImageToggle(cellImg.id)}
                                          onMouseLeave={() => setHoveredImageToggle(null)}
                                          onMouseDown={(e) => e.stopPropagation()}
                                        >
                                          <button
                                            type="button"
                                            aria-label="Place over Cells"
                                            onClick={(e) => {
                                              e.stopPropagation();
                                              toggleImagePlacement(cellImg);
                                            }}
                                            className="flex h-6 w-6 items-center justify-center rounded border border-[#CBD5E1] bg-white/95 text-[#1F2937] shadow-sm transition-colors hover:border-[#107C41] hover:bg-[#F0FDF4] hover:text-[#107C41]"
                                          >
                                            <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4">
                                              <rect x="1.5" y="4.5" width="9" height="9" rx="1" />
                                              <circle cx="4.5" cy="7.5" r="1" fill="currentColor" stroke="none" />
                                              <path d="M2.5 12L5 9.5L7 11.2L8.5 10L9.8 12" />
                                              <path d="M9.5 2H14V6.5" strokeLinecap="round" strokeLinejoin="round" />
                                              <path d="M14 2L9 7" strokeLinecap="round" />
                                            </svg>
                                          </button>
                                          {hoveredImageToggle === cellImg.id && (
                                            <div
                                              className={`pointer-events-none absolute left-full top-0 z-50 ml-1.5 w-52 rounded-md border px-2.5 py-2 text-left shadow-xl ${
                                                isLight
                                                  ? "border-[#D4D4D4] bg-white text-[#1F2937]"
                                                  : "border-[#334155] bg-[#1E2536] text-[#F1F5F9]"
                                              }`}
                                            >
                                              <p className="text-[11px] font-bold leading-tight">Place over Cells</p>
                                              <p className="mt-0.5 text-[10px] leading-snug opacity-75">
                                                Take the picture out of the cell
                                              </p>
                                            </div>
                                          )}
                                        </div>
                                      )}
                                    </div>
                                  );
                                })()
                              ) : linkUrl ? (
                                <button
                                  type="button"
                                  onClick={(e) => {
                                    if (e.ctrlKey || e.metaKey) {
                                      e.stopPropagation();
                                      void openExternalUrl(linkUrl);
                                    }
                                  }}
                                  title={`${linkUrl} (Ctrl+Click to open)`}
                                  className={`relative z-0 block w-full text-left text-sky-600 underline ${
                                    style.wrap_text ? "whitespace-pre-wrap break-words" : "truncate"
                                  }`}
                                >
                                  {displayVal || linkUrl}
                                </button>
                              ) : (
                                <div
                                  className={`relative z-0 ${
                                    style.wrap_text ? "whitespace-pre-wrap break-words" : "truncate"
                                  }`}
                                  title={
                                    noteText
                                      ? `${displayVal}\nNote: ${noteText}`
                                      : displayVal || undefined
                                  }
                                >
                                  {displayVal}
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

              {/* Floating "Over Cells" DrawingML Images Overlay (Zoom-Scaled + Drag/Resize + SS3 "Place in Cell" Toggle!) */}
              {overCellsImages.length > 0 && (
                <div className="pointer-events-none absolute inset-0 z-20">
                  {overCellsImages.map((img) => {
                    const left = colLeftPxMap.get(img.from_col) ?? (showHeadings ? scaledRowHeaderW : 0);
                    const top = rowTopPxMap.get(img.from_row) ?? (showHeadings ? scaledColHeaderH : 0);
                    let width = 0;
                    for (let c = img.from_col; c <= img.to_col; c++) {
                      width += colWidthPxMap.get(c) ?? Math.round(72 * zoomScale);
                    }
                    let height = 0;
                    for (let r = img.from_row; r <= img.to_row; r++) {
                      height += rowHeightPxMap.get(r) ?? Math.round(23 * zoomScale);
                    }
                    width = Math.max(36, width);
                    height = Math.max(28, height);
                    const isSelected = selectedOverImageId === img.id;

                    return (
                      <div
                        key={img.id}
                        style={{ left, top, width, height }}
                        onClick={(e) => {
                          e.stopPropagation();
                          setSelectedOverImageId(img.id);
                        }}
                        onMouseDown={(e) => {
                          if (e.button !== 0) return;
                          e.stopPropagation();
                          setSelectedOverImageId(img.id);
                          overImgDragRef.current = {
                            mode: "move",
                            imageId: img.id,
                            startX: e.clientX,
                            startY: e.clientY,
                            origFromRow: img.from_row,
                            origFromCol: img.from_col,
                            origToRow: img.to_row,
                            origToCol: img.to_col,
                          };
                        }}
                        onContextMenu={(e) => {
                          e.preventDefault();
                          e.stopPropagation();
                          setSelectedOverImageId(img.id);
                          setContextMenu({
                            kind: "image",
                            x: e.clientX,
                            y: e.clientY,
                            imageId: img.id,
                          });
                        }}
                        className={`pointer-events-auto absolute flex cursor-move items-center justify-center p-1 transition-shadow ${
                          isSelected
                            ? "ring-2 ring-[#107C41] bg-white/10 shadow-md"
                            : "hover:ring-1 hover:ring-[#107C41]/55"
                        }`}
                      >
                        <img
                          src={img.data_url}
                          alt={img.alt_text || "Picture"}
                          draggable={false}
                          className="pointer-events-none max-h-full max-w-full object-contain select-none"
                        />

                        {/* Corner Resize Handles when Selected */}
                        {isSelected && (
                          <>
                            <span className="pointer-events-none absolute -left-1 -top-1 h-2.5 w-2.5 rounded-full border border-[#107C41] bg-white" />
                            <span className="pointer-events-none absolute -right-1 -top-1 h-2.5 w-2.5 rounded-full border border-[#107C41] bg-white" />
                            <span className="pointer-events-none absolute -bottom-1 -left-1 h-2.5 w-2.5 rounded-full border border-[#107C41] bg-white" />
                            <div
                              onMouseDown={(e) => {
                                e.stopPropagation();
                                overImgDragRef.current = {
                                  mode: "resize",
                                  imageId: img.id,
                                  startX: e.clientX,
                                  startY: e.clientY,
                                  origFromRow: img.from_row,
                                  origFromCol: img.from_col,
                                  origToRow: img.to_row,
                                  origToCol: img.to_col,
                                };
                              }}
                              className="absolute -bottom-1.5 -right-1.5 h-3 w-3 cursor-nwse-resize rounded-full border-2 border-[#107C41] bg-white shadow"
                            />

                            {/* SS3 Excel 365 Floating "Place in Cell" Toggle Button + Custom Hover Card (NO native title!) */}
                            <div
                              className="absolute -right-8 top-0 z-30"
                              onMouseEnter={() => setHoveredImageToggle(img.id)}
                              onMouseLeave={() => setHoveredImageToggle(null)}
                              onMouseDown={(e) => e.stopPropagation()}
                            >
                              <button
                                type="button"
                                aria-label="Place in Cell"
                                onClick={(e) => {
                                  e.stopPropagation();
                                  toggleImagePlacement(img);
                                }}
                                className="flex h-6 w-6 items-center justify-center rounded border border-[#CBD5E1] bg-white text-[#1F2937] shadow-md transition-colors hover:border-[#107C41] hover:bg-[#F0FDF4] hover:text-[#107C41]"
                              >
                                <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4">
                                  <rect x="2" y="2" width="12" height="12" rx="1" />
                                  <path d="M2 6H14M6 2V14" opacity="0.45" />
                                  <path d="M12.5 3.5L7.5 8.5M7.5 8.5H11M7.5 8.5V5" strokeLinecap="round" strokeLinejoin="round" />
                                </svg>
                              </button>
                              {hoveredImageToggle === img.id && (
                                <div
                                  className={`pointer-events-none absolute left-full top-0 z-50 ml-1.5 w-56 rounded-md border px-2.5 py-2 text-left shadow-xl ${
                                    isLight
                                      ? "border-[#D4D4D4] bg-white text-[#1F2937]"
                                      : "border-[#334155] bg-[#1E2536] text-[#F1F5F9]"
                                  }`}
                                >
                                  <p className="text-[11px] font-bold leading-tight">Place in Cell</p>
                                  <p className="mt-0.5 text-[10px] leading-snug opacity-75">
                                    Place the picture inside the top left corner cell
                                  </p>
                                </div>
                              )}
                            </div>
                          </>
                        )}
                      </div>
                    );
                  })}
                </div>
              )}

              {/* Embedded Quick Chart Floating Card (Bar / Line / Pie!) */}
              {showChartCard && (
                <div
                  className={`fixed bottom-16 right-8 z-30 w-[440px] max-w-[90vw] rounded-lg border p-3.5 shadow-xl ${
                    isLight ? "border-[#D4D4D4] bg-white text-[#111827]" : "border-[#334155] bg-[#1E2536] text-[#F1F5F9]"
                  }`}
                >
                  <div className="mb-2 flex items-center justify-between">
                    <div>
                      <p className="text-xs font-semibold">
                        {currentSheet.name} — Quick Chart ({selectionToRef(selection)})
                      </p>
                      <p className="text-[10px] opacity-60">
                        Select numeric columns to chart live sheet data
                      </p>
                    </div>
                    <div className="flex items-center gap-1">
                      {(["bar", "line", "pie"] as const).map((ct) => (
                        <button
                          key={ct}
                          type="button"
                          onClick={() => setChartType(ct)}
                          className={`rounded border px-2 py-0.5 text-[10px] font-medium capitalize ${chromeBorder} ${
                            chartType === ct ? btnActive : btnGhost
                          }`}
                        >
                          {ct}
                        </button>
                      ))}
                      <button
                        type="button"
                        onClick={() => setShowChartCard(false)}
                        className={`rounded p-1 ${btnGhost}`}
                      >
                        <X className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </div>
                  {chartData.length === 0 ? (
                    <div className="flex h-44 items-center justify-center text-xs opacity-60">
                      No numeric data detected in current selection or sheet.
                    </div>
                  ) : (
                    <div className="h-52 w-full">
                      <ResponsiveContainer width="100%" height="100%">
                        {chartType === "bar" ? (
                          <BarChart data={chartData} layout="vertical" margin={{ left: 8, right: 12, top: 4, bottom: 4 }}>
                            <CartesianGrid strokeDasharray="3 3" stroke={isLight ? "#E5E7EB" : "#334155"} />
                            <XAxis type="number" tick={{ fontSize: 10 }} />
                            <YAxis dataKey="label" type="category" width={92} tick={{ fontSize: 10 }} />
                            <Tooltip />
                            <Legend wrapperStyle={{ fontSize: 10 }} />
                            <Bar dataKey="value" name="Series 1" fill="#1F6E8C" radius={[0, 2, 2, 0]} />
                            {chartData.some((d) => d.secondary !== undefined) && (
                              <Bar dataKey="secondary" name="Series 2" fill="#D96B27" radius={[0, 2, 2, 0]} />
                            )}
                          </BarChart>
                        ) : chartType === "line" ? (
                          <LineChart data={chartData} margin={{ left: 4, right: 12, top: 8, bottom: 4 }}>
                            <CartesianGrid strokeDasharray="3 3" stroke={isLight ? "#E5E7EB" : "#334155"} />
                            <XAxis dataKey="label" tick={{ fontSize: 10 }} />
                            <YAxis tick={{ fontSize: 10 }} />
                            <Tooltip />
                            <Legend wrapperStyle={{ fontSize: 10 }} />
                            <Line type="monotone" dataKey="value" name="Series 1" stroke="#107C41" strokeWidth={2} />
                            {chartData.some((d) => d.secondary !== undefined) && (
                              <Line type="monotone" dataKey="secondary" name="Series 2" stroke="#D96B27" strokeWidth={2} />
                            )}
                          </LineChart>
                        ) : (
                          <PieChart>
                            <Pie
                              data={chartData.filter((d) => d.value > 0)}
                              dataKey="value"
                              nameKey="label"
                              cx="50%"
                              cy="50%"
                              outerRadius={72}
                              label={(entry) => String(entry.name).slice(0, 12)}
                            >
                              {chartData
                                .filter((d) => d.value > 0)
                                .map((_, i) => (
                                  <RechartsCell key={i} fill={PIE_COLORS[i % PIE_COLORS.length]} />
                                ))}
                            </Pie>
                            <Tooltip />
                          </PieChart>
                        )}
                      </ResponsiveContainer>
                    </div>
                  )}
                </div>
              )}

              {/* Formula Audit Slide-Over Drawer (Clickable Jump-to-Cell Across All Sheets) */}
              {showAuditDrawer && (
                <div
                  className={`fixed bottom-14 right-6 z-30 w-96 max-w-[92vw] rounded-xl border p-3.5 shadow-2xl ${cardBg}`}
                >
                  <div className="mb-2 flex items-center justify-between">
                    <div className="flex items-center gap-1.5">
                      <AlertTriangle
                        className={`h-4 w-4 ${allFormulaErrors.length > 0 ? "text-rose-500" : "text-[#107C41]"}`}
                      />
                      <span className="text-xs font-bold">
                        Formula Audit ({evalMeta.count} formulas • {allFormulaErrors.length} error
                        {allFormulaErrors.length === 1 ? "" : "s"})
                      </span>
                    </div>
                    <button
                      type="button"
                      onClick={() => setShowAuditDrawer(false)}
                      className={`rounded p-1 ${btnGhost}`}
                    >
                      <X className="h-3.5 w-3.5" />
                    </button>
                  </div>
                  {allFormulaErrors.length === 0 ? (
                    <div className="rounded-lg border border-emerald-500/30 bg-emerald-500/10 p-3 text-xs text-emerald-700 dark:text-emerald-300">
                      All {evalMeta.count} formulas across {workbook.sheets.length} sheet(s) evaluated cleanly with 0 errors.
                    </div>
                  ) : (
                    <div className="max-h-56 space-y-1.5 overflow-y-auto text-xs">
                      {allFormulaErrors.map((err, i) => (
                        <button
                          key={`${err.sheetIdx}-${err.cellRef}-${i}`}
                          type="button"
                          onClick={() => {
                            setActiveSheetIdx(err.sheetIdx);
                            const coord = parseCellRef(err.cellRef);
                            if (coord) setSelection({ start: coord, end: coord });
                            onNotify(`Jumped to ${err.sheetName}!${err.cellRef}`);
                          }}
                          className={`flex w-full items-start justify-between gap-2 rounded-lg border p-2 text-left ${chromeBorder} ${btnGhost}`}
                        >
                          <div className="min-w-0">
                            <p className="font-mono font-semibold text-rose-600">
                              {err.sheetName}!{err.cellRef} → {err.errorVal}
                            </p>
                            <p className="truncate font-mono text-[10px] opacity-75">{err.formula}</p>
                          </div>
                          <span className="shrink-0 rounded bg-rose-500/15 px-1.5 py-0.5 text-[10px] font-semibold text-rose-600">
                            Jump
                          </span>
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              )}
            </div>
          )}
        </div>

        {/* 5. Bottom Sheet Tab Strip (Right-Click Excel Context Menu + Green Active Underline + "+" Add Sheet) */}
        <div className={`flex h-8 shrink-0 items-center justify-between border-t px-2 ${chromeBorder}`}>
          <div className="flex min-w-0 items-center gap-0.5">
            <button
              type="button"
              onClick={() => sheetTabsRef.current?.scrollBy({ left: -120, behavior: "smooth" })}
              className={`rounded p-1 ${btnGhost}`}
              title="Scroll sheets left"
            >
              <ChevronLeft className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => sheetTabsRef.current?.scrollBy({ left: 120, behavior: "smooth" })}
              className={`rounded p-1 ${btnGhost}`}
              title="Scroll sheets right"
            >
              <ChevronRight className="h-3.5 w-3.5" />
            </button>

            <div ref={sheetTabsRef} className="ml-1 flex items-center gap-1 overflow-x-auto">
              {workbook?.sheets.map((s) => {
                const sIdx = s.index ?? s.sheet_index;
                const isSelected = sIdx === activeSheetIdx;
                return (
                  <button
                    key={`${s.name}-${sIdx}`}
                    type="button"
                    onClick={() => {
                      if (formulaBarDirtyRef.current) {
                        formulaBarDirtyRef.current = false;
                        commitCellValue(activeCellRef.current, formulaBarVal);
                      }
                      setActiveSheetIdx(sIdx);
                      setEditingCell(null);
                      setSelection({ start: { row: 1, col: 1 }, end: { row: 1, col: 1 } });
                    }}
                    onContextMenu={(e) => {
                      e.preventDefault();
                      e.stopPropagation();
                      setContextMenu({
                        kind: "sheet",
                        x: e.clientX,
                        y: e.clientY,
                        sheetIdx: sIdx,
                        sheetName: s.name,
                      });
                    }}
                    className={`relative flex shrink-0 items-center gap-1 rounded-t px-3 py-1 text-xs transition-colors ${
                      isSelected
                        ? isLight
                          ? "bg-white font-semibold text-[#107C41] shadow-sm"
                          : "bg-[#222A3A] font-semibold text-emerald-400"
                        : isLight
                          ? "text-[#4B5563] hover:bg-[#E5E7EB]"
                          : "text-[#94A3B8] hover:bg-[#222A3A]"
                    }`}
                  >
                    {s.hidden && <EyeOff className="h-3 w-3 opacity-60" />}
                    <span className={s.hidden ? "italic opacity-75" : ""}>{s.name}</span>
                    {isSelected && (
                      <span className="absolute bottom-0 left-1 right-1 h-[2.5px] rounded-full bg-[#107C41]" />
                    )}
                  </button>
                );
              })}

              <button
                type="button"
                disabled={!selectedPath || addingSheet}
                onClick={() => void runCommand("sheet.addWorksheet")}
                className={`ml-1 rounded-full p-1 disabled:opacity-35 ${btnGhost}`}
                title="Add Blank Worksheet"
              >
                {addingSheet ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Plus className="h-3.5 w-3.5" />}
              </button>
            </div>
          </div>

          <div className="hidden items-center gap-2 text-[10px] opacity-65 md:flex">
            {currentSheet && (
              <span>
                {currentSheet.merges?.length ?? 0} merges • {currentSheet.cells.length} styled cells
                {sheetProtected ? " • Protected" : ""}
              </span>
            )}
          </div>
        </div>

        {/* 6. Bottom Excel Status Bar (Ready + Live SUM/AVG/COUNT + View Mode Icons + Zoom Slider 50%-200%) */}
        <div
          className={`flex h-7 shrink-0 items-center justify-between border-t px-3 text-[11px] ${chromeBorder} ${
            isLight ? "bg-[#F3F3F3] text-[#4B5563]" : "bg-[#141923] text-[#94A3B8]"
          }`}
        >
          <div className="flex items-center gap-3">
            <span className="font-medium">
              {saving
                ? "Saving..."
                : sheetProtected
                  ? "Protected"
                  : formatPainterStyle
                    ? "Format Painter (Click Cell)"
                    : editingCell
                      ? "Edit"
                      : drawMode !== "off"
                        ? `Draw: ${drawMode}`
                        : "Ready"}
            </span>
            {allFormulaErrors.length > 0 && (
              <button
                type="button"
                onClick={() => void runCommand("review.jumpError")}
                className="inline-flex items-center gap-1 font-semibold text-rose-600 hover:underline"
              >
                <AlertTriangle className="h-3 w-3" /> {allFormulaErrors.length} error(s)
              </button>
            )}
          </div>

          <div className="flex items-center gap-4">
            {/* Live Selection Summary */}
            {selectionStats.count > 0 && (
              <div className="hidden items-center gap-3 font-mono text-[11px] sm:flex">
                {selectionStats.numCount > 0 && (
                  <span>
                    Average:{" "}
                    <strong>
                      {selectionStats.avg.toLocaleString("en-MY", {
                        minimumFractionDigits: 2,
                        maximumFractionDigits: 2,
                      })}
                    </strong>
                  </span>
                )}
                <span>
                  Count: <strong>{selectionStats.count}</strong>
                </span>
                {selectionStats.numCount > 0 && (
                  <span>
                    Sum:{" "}
                    <strong>
                      {selectionStats.sum.toLocaleString("en-MY", {
                        minimumFractionDigits: 2,
                        maximumFractionDigits: 2,
                      })}
                    </strong>
                  </span>
                )}
              </div>
            )}

            {/* View Mode Icons */}
            <div className="flex items-center gap-0.5">
              <button
                type="button"
                onClick={() => {
                  setViewMode("normal");
                  setShowPageBreaks(false);
                }}
                className={`rounded p-1 ${viewMode === "normal" ? btnActive : btnGhost}`}
                title="Normal View"
              >
                <Grid3X3 className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                onClick={() => {
                  setViewMode("page_layout");
                  setShowPageBreaks(true);
                }}
                className={`rounded p-1 ${viewMode === "page_layout" ? btnActive : btnGhost}`}
                title="Page Layout View"
              >
                <FileText className="h-3.5 w-3.5" />
              </button>
              <button
                type="button"
                onClick={() => {
                  setViewMode("page_break");
                  setShowPageBreaks(true);
                }}
                className={`rounded p-1 ${viewMode === "page_break" ? btnActive : btnGhost}`}
                title="Page Break Preview"
              >
                <Eye className="h-3.5 w-3.5" />
              </button>
            </div>

            {/* Interactive Zoom Slider (50% - 200%, default 100%) */}
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                onClick={() => setZoom((z) => Math.max(50, z - 10))}
                className={`rounded p-0.5 ${btnGhost}`}
                title="Zoom Out"
              >
                <Minus className="h-3 w-3" />
              </button>
              <input
                type="range"
                min={50}
                max={200}
                step={5}
                value={zoom}
                onChange={(e) => setZoom(Number(e.target.value))}
                aria-label="Zoom slider"
                className="h-1 w-20 cursor-pointer accent-[#107C41]"
              />
              <button
                type="button"
                onClick={() => setZoom((z) => Math.min(200, z + 10))}
                className={`rounded p-0.5 ${btnGhost}`}
                title="Zoom In"
              >
                <Plus className="h-3 w-3" />
              </button>
              <button
                type="button"
                onClick={() => setZoom(100)}
                className="w-9 text-right font-mono text-[11px] hover:text-[#107C41]"
                title="Reset Zoom to 100%"
              >
                {zoom}%
              </button>
            </div>
          </div>
        </div>
      </section>

      {/* Floating Excel-Style Right-Click Context Menu (Viewport-Clamped!) */}
      {contextMenu && (
        <div
          onClick={(e) => e.stopPropagation()}
          onContextMenu={(e) => e.preventDefault()}
          style={{
            position: "fixed",
            left: Math.max(8, Math.min(contextMenu.x, window.innerWidth - 236)),
            top: Math.max(8, Math.min(contextMenu.y, window.innerHeight - (contextMenu.kind === "cell" ? 450 : 280))),
            zIndex: 60,
          }}
          className={`w-56 rounded-xl border py-1.5 text-xs shadow-2xl ${cardBg}`}
        >
          {contextMenu.kind === "cell" && (
            <>
              <div className="px-2.5 pb-1 text-[10px] font-bold uppercase tracking-wider opacity-55">
                Cell {contextMenu.ref}
              </div>
              {inCellImageMap.has(contextMenu.ref.toUpperCase()) && (
                <>
                  <button
                    type="button"
                    onClick={() => {
                      const img = inCellImageMap.get(contextMenu.ref.toUpperCase());
                      setContextMenu(null);
                      if (img) toggleImagePlacement(img);
                    }}
                    className={`flex w-full items-center gap-2 px-3 py-1.5 text-left font-semibold text-[#107C41] ${btnGhost}`}
                  >
                    <ImageIcon className="h-3.5 w-3.5" />
                    <span>Place over Cells</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      const img = inCellImageMap.get(contextMenu.ref.toUpperCase());
                      setContextMenu(null);
                      if (img) deleteImageById(img.id);
                    }}
                    className={`flex w-full items-center gap-2 px-3 py-1.5 text-left text-rose-600 ${btnGhost}`}
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                    <span>Delete Picture</span>
                  </button>
                  <div className={`my-1 border-t ${chromeBorder}`} />
                </>
              )}
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("edit.cut"); }} className={`flex w-full items-center justify-between px-3 py-1.5 text-left ${btnGhost}`}>
                <span>Cut</span><span className="text-[10px] opacity-55">Ctrl+X</span>
              </button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("edit.copy"); }} className={`flex w-full items-center justify-between px-3 py-1.5 text-left ${btnGhost}`}>
                <span>Copy</span><span className="text-[10px] opacity-55">Ctrl+C</span>
              </button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("edit.paste"); }} className={`flex w-full items-center justify-between px-3 py-1.5 text-left ${btnGhost}`}>
                <span>Paste</span><span className="text-[10px] opacity-55">Ctrl+V</span>
              </button>
              <div className="flex gap-1 px-2.5 py-1">
                <button type="button" onClick={() => { setContextMenu(null); void runCommand("edit.pasteValues"); }} className={`flex-1 rounded border px-1.5 py-0.5 text-[10px] ${chromeBorder} ${btnGhost}`}>
                  Paste Values
                </button>
                <button type="button" onClick={() => { setContextMenu(null); void runCommand("edit.pasteFormulas"); }} className={`flex-1 rounded border px-1.5 py-0.5 text-[10px] ${chromeBorder} ${btnGhost}`}>
                  Paste Formulas
                </button>
              </div>
              <div className={`my-1 border-t ${chromeBorder}`} />
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("sheet.insertRowAbove", { row: contextMenu.row }); }} className={`block w-full px-3 py-1 text-left ${btnGhost}`}>Insert Row Above</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("sheet.insertRowBelow", { row: contextMenu.row }); }} className={`block w-full px-3 py-1 text-left ${btnGhost}`}>Insert Row Below</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("sheet.insertColLeft", { col: contextMenu.col }); }} className={`block w-full px-3 py-1 text-left ${btnGhost}`}>Insert Column Left</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("sheet.insertColRight", { col: contextMenu.col }); }} className={`block w-full px-3 py-1 text-left ${btnGhost}`}>Insert Column Right</button>
              <div className="flex gap-1 px-2.5 py-1">
                <button type="button" onClick={() => { setContextMenu(null); void runCommand("sheet.deleteRow", { row: contextMenu.row }); }} className={`flex-1 rounded border px-1.5 py-0.5 text-[10px] text-rose-600 ${chromeBorder} ${btnGhost}`}>Delete Row</button>
                <button type="button" onClick={() => { setContextMenu(null); void runCommand("sheet.deleteCol", { col: contextMenu.col }); }} className={`flex-1 rounded border px-1.5 py-0.5 text-[10px] text-rose-600 ${chromeBorder} ${btnGhost}`}>Delete Col</button>
              </div>
              <div className={`my-1 border-t ${chromeBorder}`} />
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("edit.clearContents"); }} className={`block w-full px-3 py-1 text-left ${btnGhost}`}>Clear Contents</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("edit.clearFormats"); }} className={`block w-full px-3 py-1 text-left ${btnGhost}`}>Clear Formatting</button>
              <div className={`my-1 border-t ${chromeBorder}`} />
              <div className="px-2.5 py-1">
                <div className="mb-1 text-[10px] font-semibold opacity-60">Quick Format</div>
                <div className="flex flex-wrap gap-1">
                  {[
                    ["General", "General"],
                    ["RM", '"RM "#,##0.00'],
                    ["%", "0%"],
                    ["Date", "dd/mm/yyyy"],
                    ["0.00", "#,##0.00"],
                  ].map(([lbl, code]) => (
                    <button
                      key={lbl}
                      type="button"
                      onClick={() => { setContextMenu(null); void runCommand("format.numFmt", { code }); }}
                      className={`rounded border px-1.5 py-0.5 text-[10px] font-medium ${chromeBorder} ${btnGhost}`}
                    >
                      {lbl}
                    </button>
                  ))}
                  <button
                    type="button"
                    onClick={() => { setContextMenu(null); setShowFormatDialog(true); }}
                    className={`rounded border px-1.5 py-0.5 text-[10px] font-semibold text-[#107C41] ${chromeBorder} ${btnGhost}`}
                  >
                    More...
                  </button>
                </div>
              </div>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("format.mergeCenter"); }} className={`block w-full px-3 py-1 text-left ${btnGhost}`}>Merge &amp; Center / Unmerge</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("format.wrapText"); }} className={`block w-full px-3 py-1 text-left ${btnGhost}`}>Toggle Wrap Text</button>
              <div className={`my-1 border-t ${chromeBorder}`} />
              <div className="flex gap-1 px-2.5 py-1">
                <button type="button" onClick={() => { setContextMenu(null); void runCommand("data.sort", { asc: true }); }} className={`flex-1 rounded border px-1.5 py-0.5 text-[10px] ${chromeBorder} ${btnGhost}`}>Sort A→Z</button>
                <button type="button" onClick={() => { setContextMenu(null); void runCommand("data.sort", { asc: false }); }} className={`flex-1 rounded border px-1.5 py-0.5 text-[10px] ${chromeBorder} ${btnGhost}`}>Sort Z→A</button>
                <button type="button" onClick={() => { setContextMenu(null); void runCommand("data.filterByValue"); }} className={`flex-1 rounded border px-1.5 py-0.5 text-[10px] ${chromeBorder} ${btnGhost}`}>Filter</button>
              </div>
              <div className={`my-1 border-t ${chromeBorder}`} />
              <button
                type="button"
                onClick={() => {
                  const k = editKey(activeSheetIdx, contextMenu.ref);
                  setNoteModalCell(contextMenu.ref);
                  setNoteDraft(cellNotes[k] ?? "");
                  setContextMenu(null);
                }}
                className={`block w-full px-3 py-1 text-left ${btnGhost}`}
              >
                Insert / Edit Note
              </button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("formula.autoSumFn", { fn: "SUM" }); }} className={`block w-full px-3 py-1 text-left font-semibold text-[#107C41] ${btnGhost}`}>
                AutoSum (Σ)
              </button>
              <button
                type="button"
                onClick={() => {
                  setContextMenu(null);
                  picInsertModeRef.current = "in_cell";
                  picFileInputRef.current?.click();
                }}
                className={`block w-full px-3 py-1 text-left ${btnGhost}`}
              >
                Insert Picture in Cell...
              </button>
            </>
          )}

          {contextMenu.kind === "image" && (() => {
            const targetImg = activeSheetImages.find((im) => im.id === contextMenu.imageId);
            if (!targetImg) return null;
            return (
              <>
                <div className="px-3 pb-1 text-[10px] font-bold uppercase tracking-wider opacity-55">
                  Picture: {targetImg.alt_text || "Picture"}
                </div>
                <button
                  type="button"
                  onClick={() => {
                    setContextMenu(null);
                    toggleImagePlacement(targetImg);
                  }}
                  className={`flex w-full items-center gap-2 px-3 py-1.5 text-left font-semibold text-[#107C41] ${btnGhost}`}
                >
                  <ImageIcon className="h-3.5 w-3.5" />
                  <span>{targetImg.placement === "over_cells" ? "Place in Cell" : "Place over Cells"}</span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setContextMenu(null);
                    deleteImageById(targetImg.id);
                  }}
                  className={`flex w-full items-center gap-2 px-3 py-1.5 text-left text-rose-600 ${btnGhost}`}
                >
                  <Trash2 className="h-3.5 w-3.5" />
                  <span>Delete Picture</span>
                </button>
              </>
            );
          })()}

          {contextMenu.kind === "row" && (
            <>
              <div className="px-3 pb-1 text-[10px] font-bold uppercase tracking-wider opacity-55">
                Row {contextMenu.row}
              </div>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("edit.cut"); }} className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}>Cut Row</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("edit.copy"); }} className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}>Copy Row</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("edit.paste"); }} className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}>Paste</button>
              <div className={`my-1 border-t ${chromeBorder}`} />
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("sheet.insertRowAbove", { row: contextMenu.row }); }} className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}>Insert Row Above</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("sheet.insertRowBelow", { row: contextMenu.row }); }} className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}>Insert Row Below</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("sheet.deleteRow", { row: contextMenu.row }); }} className={`block w-full px-3 py-1.5 text-left text-rose-600 ${btnGhost}`}>Delete Row</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("edit.clearContents"); }} className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}>Clear Contents</button>
              <div className={`my-1 border-t ${chromeBorder}`} />
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("sheet.autoFitRow", { row: contextMenu.row }); }} className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}>Auto-Fit Row Height</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("sheet.hideRow", { row: contextMenu.row }); }} className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}>Hide Row</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("sheet.unhideRows"); }} className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}>Unhide All Rows</button>
            </>
          )}

          {contextMenu.kind === "col" && (
            <>
              <div className="px-3 pb-1 text-[10px] font-bold uppercase tracking-wider opacity-55">
                Column {colToLetters(contextMenu.col)}
              </div>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("edit.cut"); }} className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}>Cut Column</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("edit.copy"); }} className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}>Copy Column</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("edit.paste"); }} className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}>Paste</button>
              <div className={`my-1 border-t ${chromeBorder}`} />
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("sheet.insertColLeft", { col: contextMenu.col }); }} className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}>Insert Column Left</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("sheet.insertColRight", { col: contextMenu.col }); }} className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}>Insert Column Right</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("sheet.deleteCol", { col: contextMenu.col }); }} className={`block w-full px-3 py-1.5 text-left text-rose-600 ${btnGhost}`}>Delete Column</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("edit.clearContents"); }} className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}>Clear Contents</button>
              <div className={`my-1 border-t ${chromeBorder}`} />
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("data.sort", { asc: true }); }} className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}>Sort A → Z</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("data.sort", { asc: false }); }} className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}>Sort Z → A</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("sheet.autoFitCol", { col: contextMenu.col }); }} className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}>Auto-Fit Column Width</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("sheet.hideCol", { col: contextMenu.col }); }} className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}>Hide Column</button>
              <button type="button" onClick={() => { setContextMenu(null); void runCommand("sheet.unhideCols"); }} className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}>Unhide All Columns</button>
            </>
          )}

          {contextMenu.kind === "sheet" && (
            <>
              <div className="px-3 pb-1 text-[10px] font-bold uppercase tracking-wider opacity-55">
                Sheet: {contextMenu.sheetName}
              </div>
              <button
                type="button"
                onClick={() => {
                  setRenameSheetModal({ idx: contextMenu.sheetIdx, name: contextMenu.sheetName });
                  setContextMenu(null);
                }}
                className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}
              >
                Rename Sheet
              </button>
              <button
                type="button"
                onClick={() => {
                  setContextMenu(null);
                  void runCommand("sheet.duplicateSheet", { sheetIdx: contextMenu.sheetIdx });
                }}
                className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}
              >
                Duplicate Sheet
              </button>
              <button
                type="button"
                onClick={() => {
                  setContextMenu(null);
                  void runCommand("sheet.addWorksheet");
                }}
                className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}
              >
                Insert New Sheet
              </button>
              <button
                type="button"
                onClick={() => {
                  setContextMenu(null);
                  void runCommand("sheet.toggleHideSheet", { sheetIdx: contextMenu.sheetIdx });
                }}
                className={`block w-full px-3 py-1.5 text-left ${btnGhost}`}
              >
                Hide / Show Sheet
              </button>
            </>
          )}
        </div>
      )}

      {/* Searchable Insert Function (fx) Modal (50+ Excel Functions!) */}
      {showFxModal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-xs">
          <div className={`flex max-h-[82vh] w-full max-w-2xl flex-col rounded-xl border p-4 shadow-2xl ${cardBg}`}>
            <div className="flex items-center justify-between border-b pb-2.5">
              <div>
                <h3 className="text-sm font-bold">Insert Function (fx) — GridCraft Rust Formula Engine</h3>
                <p className="text-[11px] opacity-70">
                  Search {EXCEL_FUNCTIONS_CATALOG.length} supported Excel functions and insert into {activeCell}
                </p>
              </div>
              <button type="button" onClick={() => setShowFxModal(false)} className={`rounded p-1 ${btnGhost}`}>
                <X className="h-4 w-4" />
              </button>
            </div>
            <div className="mt-3 flex flex-wrap items-center gap-2">
              <input
                autoFocus
                spellCheck={false}
                value={fxSearch}
                onChange={(e) => setFxSearch(e.target.value)}
                placeholder="Search function (e.g. SUMIF, VLOOKUP, TRIM, IFERROR)..."
                className={`flex-1 rounded-lg border px-3 py-1.5 text-xs focus:border-[#107C41] focus:outline-none ${inputCls}`}
              />
              <select
                value={fxCategory}
                onChange={(e) => setFxCategory(e.target.value)}
                className={`rounded-lg border px-2.5 py-1.5 text-xs ${inputCls}`}
              >
                {["All", "Logical", "Math & Trig", "Statistical", "Text", "Lookup & Ref", "Date & Time", "Info"].map(
                  (cat) => (
                    <option key={cat} value={cat}>
                      {cat}
                    </option>
                  )
                )}
              </select>
            </div>
            <div className="mt-3 flex-1 space-y-1 overflow-y-auto pr-1 text-xs">
              {EXCEL_FUNCTIONS_CATALOG.filter((fn) => {
                if (fxCategory !== "All" && fn.category !== fxCategory) return false;
                const q = fxSearch.trim().toLowerCase();
                if (!q) return true;
                return (
                  fn.name.toLowerCase().includes(q) ||
                  fn.desc.toLowerCase().includes(q) ||
                  fn.category.toLowerCase().includes(q)
                );
              }).map((fn) => (
                <button
                  key={fn.name}
                  type="button"
                  onClick={() => {
                    setShowFxModal(false);
                    void runCommand("formula.insert", { snippet: fn.snippet });
                  }}
                  className={`flex w-full items-center justify-between gap-3 rounded-lg border px-3 py-2 text-left ${chromeBorder} ${btnGhost}`}
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="font-mono font-bold text-[#107C41]">{fn.name}</span>
                      <span className="rounded bg-black/5 px-1.5 py-0.5 text-[10px] opacity-70">{fn.category}</span>
                    </div>
                    <p className="mt-0.5 font-mono text-[10px] opacity-75">{fn.syntax}</p>
                    <p className="text-[11px] opacity-80">{fn.desc}</p>
                  </div>
                  <span className="shrink-0 rounded bg-[#107C41]/15 px-2 py-1 text-[10px] font-semibold text-[#107C41]">
                    Insert
                  </span>
                </button>
              ))}
            </div>
          </div>
        </div>
      )}

      {/* Find & Replace Dialog (Ctrl+F / Ctrl+H) */}
      {showFindReplaceModal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4 backdrop-blur-xs">
          <div className={`w-full max-w-md rounded-xl border p-4 shadow-2xl ${cardBg}`}>
            <div className="flex items-center justify-between">
              <h3 className="text-sm font-bold">Find &amp; Replace ({currentSheet?.name})</h3>
              <button type="button" onClick={() => setShowFindReplaceModal(false)} className={`rounded p-1 ${btnGhost}`}>
                <X className="h-4 w-4" />
              </button>
            </div>
            <div className="mt-3 space-y-2.5 text-xs">
              <div>
                <label className="mb-1 block opacity-70">Find what</label>
                <input
                  autoFocus
                  spellCheck={false}
                  value={findQuery}
                  onChange={(e) => setFindQuery(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") handleFindJump();
                  }}
                  placeholder="Text, number, or formula fragment..."
                  className={`w-full rounded-lg border px-3 py-1.5 ${inputCls}`}
                />
              </div>
              <div>
                <label className="mb-1 block opacity-70">Replace with</label>
                <input
                  spellCheck={false}
                  value={replaceQuery}
                  onChange={(e) => setReplaceQuery(e.target.value)}
                  placeholder="Replacement text..."
                  className={`w-full rounded-lg border px-3 py-1.5 ${inputCls}`}
                />
              </div>
              <div className="flex items-center gap-4 pt-1">
                <label className="inline-flex cursor-pointer items-center gap-1.5">
                  <input
                    type="checkbox"
                    checked={findMatchCase}
                    onChange={(e) => setFindMatchCase(e.target.checked)}
                    className="accent-[#107C41]"
                  />
                  Match case
                </label>
                <label className="inline-flex cursor-pointer items-center gap-1.5">
                  <input
                    type="checkbox"
                    checked={findWholeCell}
                    onChange={(e) => setFindWholeCell(e.target.checked)}
                    className="accent-[#107C41]"
                  />
                  Match entire cell
                </label>
              </div>
            </div>
            <div className="mt-4 flex flex-wrap justify-end gap-2 text-xs">
              <button type="button" onClick={handleFindJump} className={`rounded-lg border px-3 py-1.5 font-medium ${chromeBorder} ${btnGhost}`}>
                Find Next
              </button>
              <button type="button" onClick={handleReplaceCurrent} className={`rounded-lg border px-3 py-1.5 font-medium ${chromeBorder} ${btnGhost}`}>
                Replace
              </button>
              <button type="button" onClick={handleReplaceAll} className="rounded-lg bg-[#107C41] px-3 py-1.5 font-semibold text-white hover:bg-[#0D6535]">
                Replace All
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Format Cells Dialog */}
      {showFormatDialog && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4 backdrop-blur-xs">
          <div className={`w-full max-w-md rounded-xl border p-4 shadow-2xl ${cardBg}`}>
            <div className="flex items-center justify-between">
              <h3 className="text-sm font-bold">Format Cells — {selectionToRef(selection)}</h3>
              <button type="button" onClick={() => setShowFormatDialog(false)} className={`rounded p-1 ${btnGhost}`}>
                <X className="h-4 w-4" />
              </button>
            </div>
            <div className="mt-3 space-y-3 text-xs">
              <div>
                <label className="mb-1 block font-semibold opacity-75">Number Format</label>
                <select
                  value={activeCellStyle.num_fmt ?? "General"}
                  onChange={(e) => void runCommand("format.numFmt", { code: e.target.value })}
                  className={`w-full rounded-lg border px-2.5 py-1.5 ${inputCls}`}
                >
                  {NUM_FORMAT_OPTIONS.map((o) => (
                    <option key={o.code} value={o.code}>{o.label}</option>
                  ))}
                </select>
              </div>
              <div className="grid grid-cols-2 gap-2">
                <div>
                  <label className="mb-1 block font-semibold opacity-75">Horizontal Align</label>
                  <select
                    value={activeCellStyle.h_align ?? "left"}
                    onChange={(e) => void runCommand("format.hAlign", { align: e.target.value })}
                    className={`w-full rounded-lg border px-2 py-1.5 ${inputCls}`}
                  >
                    <option value="left">Left</option>
                    <option value="center">Center</option>
                    <option value="right">Right</option>
                  </select>
                </div>
                <div>
                  <label className="mb-1 block font-semibold opacity-75">Vertical Align</label>
                  <select
                    value={activeCellStyle.v_align ?? "center"}
                    onChange={(e) => void runCommand("format.vAlign", { align: e.target.value })}
                    className={`w-full rounded-lg border px-2 py-1.5 ${inputCls}`}
                  >
                    <option value="top">Top</option>
                    <option value="center">Middle</option>
                    <option value="bottom">Bottom</option>
                  </select>
                </div>
              </div>
              <div>
                <label className="mb-1 block font-semibold opacity-75">Border Style</label>
                <div className="grid grid-cols-2 gap-1.5">
                  {(
                    [
                      ["All Thin", "thin"],
                      ["Medium Box", "medium"],
                      ["Double Bottom", "double_bottom"],
                      ["None", "none"],
                    ] as const
                  ).map(([lbl, preset]) => (
                    <button
                      key={preset}
                      type="button"
                      onClick={() => void runCommand("format.border", { preset })}
                      className={`rounded border px-2 py-1 ${chromeBorder} ${btnGhost}`}
                    >
                      {lbl}
                    </button>
                  ))}
                </div>
              </div>
            </div>
            <div className="mt-4 flex justify-end">
              <button
                type="button"
                onClick={() => setShowFormatDialog(false)}
                className="rounded-lg bg-[#107C41] px-4 py-1.5 text-xs font-semibold text-white"
              >
                Done
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Insert Hyperlink Modal */}
      {showHyperlinkModal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4 backdrop-blur-xs">
          <div className={`w-full max-w-sm rounded-xl border p-4 shadow-2xl ${cardBg}`}>
            <h3 className="text-sm font-bold">Insert Hyperlink — {activeCell}</h3>
            <div className="mt-3 space-y-2.5 text-xs">
              <div>
                <label className="mb-1 block opacity-70">Display Text</label>
                <input
                  value={hyperlinkLabel}
                  onChange={(e) => setHyperlinkLabel(e.target.value)}
                  placeholder="e.g. Receipt Portal"
                  className={`w-full rounded-lg border px-2.5 py-1.5 ${inputCls}`}
                />
              </div>
              <div>
                <label className="mb-1 block opacity-70">URL</label>
                <input
                  spellCheck={false}
                  value={hyperlinkUrl}
                  onChange={(e) => setHyperlinkUrl(e.target.value)}
                  placeholder="https://example.com"
                  className={`w-full rounded-lg border px-2.5 py-1.5 ${inputCls}`}
                />
              </div>
            </div>
            <div className="mt-4 flex justify-end gap-2 text-xs">
              <button type="button" onClick={() => setShowHyperlinkModal(false)} className={`rounded border px-3 py-1 ${chromeBorder} ${btnGhost}`}>
                Cancel
              </button>
              <button
                type="button"
                onClick={() => {
                  const k = editKey(activeSheetIdx, activeCell);
                  const url = hyperlinkUrl.trim();
                  if (url) {
                    setCellLinks((p) => ({ ...p, [k]: url }));
                    commitCellValue(activeCell, hyperlinkLabel.trim() || url);
                    onNotify(`Added hyperlink on ${activeCell} (Ctrl+Click to open).`);
                  }
                  setShowHyperlinkModal(false);
                }}
                className="rounded bg-[#107C41] px-3 py-1 font-semibold text-white"
              >
                Save Link
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Data Validation Modal */}
      {showValidationModal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4 backdrop-blur-xs">
          <div className={`w-full max-w-sm rounded-xl border p-4 shadow-2xl ${cardBg}`}>
            <h3 className="text-sm font-bold">Data Validation — {selectionToRef(selection)}</h3>
            <div className="mt-3 space-y-2.5 text-xs">
              <div>
                <label className="mb-1 block opacity-70">Allow</label>
                <select
                  value={valRuleType}
                  onChange={(e) => setValRuleType(e.target.value as "list" | "number")}
                  className={`w-full rounded-lg border px-2.5 py-1.5 ${inputCls}`}
                >
                  <option value="list">Dropdown List</option>
                  <option value="number">Number Range</option>
                </select>
              </div>
              {valRuleType === "list" ? (
                <div>
                  <label className="mb-1 block opacity-70">Comma-separated options</label>
                  <input
                    value={valRuleList}
                    onChange={(e) => setValRuleList(e.target.value)}
                    placeholder="Approved, Pending, Rejected"
                    className={`w-full rounded-lg border px-2.5 py-1.5 ${inputCls}`}
                  />
                </div>
              ) : (
                <div className="grid grid-cols-2 gap-2">
                  <div>
                    <label className="mb-1 block opacity-70">Minimum</label>
                    <input value={valRuleMin} onChange={(e) => setValRuleMin(e.target.value)} className={`w-full rounded-lg border px-2 py-1.5 ${inputCls}`} />
                  </div>
                  <div>
                    <label className="mb-1 block opacity-70">Maximum</label>
                    <input value={valRuleMax} onChange={(e) => setValRuleMax(e.target.value)} className={`w-full rounded-lg border px-2 py-1.5 ${inputCls}`} />
                  </div>
                </div>
              )}
            </div>
            <div className="mt-4 flex justify-end gap-2 text-xs">
              <button
                type="button"
                onClick={() => {
                  const { minRow, maxRow: mr, minCol, maxCol: mc } = normalizeSelection(selection);
                  setValidationRules((prev) => {
                    const cp = { ...prev };
                    for (let r = minRow; r <= mr; r++) {
                      for (let c = minCol; c <= mc; c++) {
                        delete cp[editKey(activeSheetIdx, `${colToLetters(c)}${r}`)];
                      }
                    }
                    return cp;
                  });
                  setShowValidationModal(false);
                  onNotify("Cleared data validation rule(s) on selection.");
                }}
                className={`rounded border px-2.5 py-1 text-rose-600 ${chromeBorder} ${btnGhost}`}
              >
                Clear
              </button>
              <button type="button" onClick={() => setShowValidationModal(false)} className={`rounded border px-3 py-1 ${chromeBorder} ${btnGhost}`}>
                Cancel
              </button>
              <button
                type="button"
                onClick={() => {
                  const { minRow, maxRow: mr, minCol, maxCol: mc } = normalizeSelection(selection);
                  const rule: ValidationRule =
                    valRuleType === "list"
                      ? { type: "list", options: valRuleList.split(",").map((s) => s.trim()).filter(Boolean) }
                      : { type: "number", min: Number(valRuleMin), max: Number(valRuleMax) };
                  setValidationRules((prev) => {
                    const cp = { ...prev };
                    for (let r = minRow; r <= mr; r++) {
                      for (let c = minCol; c <= mc; c++) {
                        cp[editKey(activeSheetIdx, `${colToLetters(c)}${r}`)] = rule;
                      }
                    }
                    return cp;
                  });
                  setShowValidationModal(false);
                  onNotify(`Applied ${valRuleType} validation rule to ${selectionToRef(selection)}.`);
                }}
                className="rounded bg-[#107C41] px-3 py-1 font-semibold text-white"
              >
                Apply
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Text-to-Columns Modal */}
      {showTextToColsModal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4 backdrop-blur-xs">
          <div className={`w-full max-w-sm rounded-xl border p-4 shadow-2xl ${cardBg}`}>
            <h3 className="text-sm font-bold">Text to Columns — {selectionToRef(selection)}</h3>
            <p className="mt-1 text-[11px] opacity-70">
              Splits selected cells into adjacent columns using the delimiter below.
            </p>
            <div className="mt-3 flex items-center gap-2 text-xs">
              {[
                ["Comma (,)", ","],
                ["Semicolon (;)", ";"],
                ["Pipe (|)", "|"],
                ["Space", " "],
              ].map(([lbl, d]) => (
                <button
                  key={lbl}
                  type="button"
                  onClick={() => setTtcDelimiter(d)}
                  className={`rounded border px-2 py-1 ${chromeBorder} ${ttcDelimiter === d ? btnActive : btnGhost}`}
                >
                  {lbl}
                </button>
              ))}
            </div>
            <div className="mt-4 flex justify-end gap-2 text-xs">
              <button type="button" onClick={() => setShowTextToColsModal(false)} className={`rounded border px-3 py-1 ${chromeBorder} ${btnGhost}`}>
                Cancel
              </button>
              <button
                type="button"
                onClick={() => {
                  setShowTextToColsModal(false);
                  void runCommand("data.textToColumns", { delimiter: ttcDelimiter });
                }}
                className="rounded bg-[#107C41] px-3 py-1 font-semibold text-white"
              >
                Split Columns
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Rename Sheet Modal */}
      {renameSheetModal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4 backdrop-blur-xs">
          <div className={`w-full max-w-sm rounded-xl border p-4 shadow-2xl ${cardBg}`}>
            <h3 className="text-sm font-bold">Rename Worksheet</h3>
            <input
              autoFocus
              spellCheck={false}
              value={renameSheetModal.name}
              onChange={(e) => setRenameSheetModal({ ...renameSheetModal, name: e.target.value })}
              className={`mt-3 w-full rounded-lg border px-3 py-1.5 text-xs ${inputCls}`}
            />
            <div className="mt-4 flex justify-end gap-2 text-xs">
              <button type="button" onClick={() => setRenameSheetModal(null)} className={`rounded border px-3 py-1 ${chromeBorder} ${btnGhost}`}>
                Cancel
              </button>
              <button
                type="button"
                onClick={() => {
                  const trimmed = renameSheetModal.name.trim();
                  if (trimmed && workbook) {
                    setWorkbook({
                      ...workbook,
                      sheets: workbook.sheets.map((s, i) => (i === renameSheetModal.idx ? { ...s, name: trimmed } : s)),
                    });
                    onNotify(`Renamed sheet to "${trimmed}".`);
                  }
                  setRenameSheetModal(null);
                }}
                className="rounded bg-[#107C41] px-3 py-1 font-semibold text-white"
              >
                Rename
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Cell Note Modal */}
      {noteModalCell && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-xs">
          <div className={`w-full max-w-sm rounded-xl border p-4 shadow-2xl ${cardBg}`}>
            <h3 className="text-sm font-semibold">Cell Note — {noteModalCell}</h3>
            <textarea
              rows={3}
              value={noteDraft}
              onChange={(e) => setNoteDraft(e.target.value)}
              placeholder="Enter review note or audit comment..."
              className={`mt-2 w-full rounded-lg border p-2 text-xs focus:border-[#107C41] focus:outline-none ${inputCls}`}
            />
            <div className="mt-3 flex justify-end gap-2 text-xs">
              <button
                type="button"
                onClick={() => setNoteModalCell(null)}
                className={`rounded border px-3 py-1 ${chromeBorder} ${btnGhost}`}
              >
                Cancel
              </button>
              <button
                type="button"
                onClick={() => {
                  const k = editKey(activeSheetIdx, noteModalCell);
                  setCellNotes((prev) => {
                    const cp = { ...prev };
                    if (noteDraft.trim()) cp[k] = noteDraft.trim();
                    else delete cp[k];
                    return cp;
                  });
                  setNoteModalCell(null);
                }}
                className="rounded bg-[#107C41] px-3 py-1 font-semibold text-white hover:bg-[#0D6535]"
              >
                Save Note
              </button>
            </div>
          </div>
        </div>
      )}

      {/* New / Duplicate Workbook Modal */}
      {showNewDialog && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-xs">
          <div className={`w-full max-w-md rounded-xl border p-5 shadow-2xl ${cardBg}`}>
            <h3 className="text-sm font-semibold">
              {copyFrom ? "Duplicate Workbook" : "New Blank Workbook (.xlsx)"}
            </h3>
            <div className="mt-3 space-y-3 text-xs">
              <div>
                <label className="mb-1 block opacity-70">Target Folder</label>
                <select
                  value={newFolder}
                  onChange={(e) => setNewFolder(e.target.value)}
                  className={`w-full rounded-lg border px-3 py-2 ${inputCls}`}
                >
                  <option value="Templete">Templete</option>
                  <option value="Claims">Claims</option>
                  <option value="Quatation">Quatation</option>
                  <option value="Invoice">Invoice</option>
                  <option value="Local Order">Local Order</option>
                  <option value="Service Order">Service Order</option>
                </select>
              </div>
              <div>
                <label className="mb-1 block opacity-70">Filename</label>
                <input
                  value={newName}
                  onChange={(e) => setNewName(e.target.value)}
                  placeholder="e.g. Monthly_Claim_2026.xlsx"
                  className={`w-full rounded-lg border px-3 py-2 ${inputCls}`}
                />
              </div>
            </div>
            <div className="mt-4 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setShowNewDialog(false)}
                className={`rounded-lg border px-3 py-1.5 text-xs ${chromeBorder} ${btnGhost}`}
              >
                Cancel
              </button>
              <button
                type="button"
                onClick={() => void handleCreateOrDuplicate()}
                className="rounded-lg bg-[#107C41] px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-[#0D6535]"
              >
                Create Workbook
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
