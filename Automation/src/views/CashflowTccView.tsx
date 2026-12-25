import React, { useRef, useState } from "react";
import {
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Clock,
  Download,
  ExternalLink,
  Paperclip,
  Plus,
  Search,
  ShieldAlert,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import {
  attachCashflowReceipt,
  deleteCashflowEntry,
  exportTccTaxPack,
  formatRM,
  openWorkspaceFile,
  readFileAsBase64,
  toggleCashflowReconciled,
  updateTccChecklistStatus,
} from "../lib/tauri";
import { CashflowModal } from "../components/CashflowModal";
import type { CashflowEntryRecord, DashboardSnapshot } from "../types/app";

interface CashflowTccViewProps {
  dashboard: DashboardSnapshot;
  onRefresh: () => void;
  onNotify: (msg: string, isError?: boolean, openPath?: string) => void;
}

export const CashflowTccView: React.FC<CashflowTccViewProps> = ({
  dashboard,
  onRefresh,
  onNotify,
}) => {
  const [taxYear, setTaxYear] = useState(2026);
  const [flowFilter, setFlowFilter] = useState<"ALL" | "INFLOW" | "OUTFLOW">("ALL");
  const [query, setQuery] = useState("");
  const [modalOpen, setModalOpen] = useState(false);
  const [showCategories, setShowCategories] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [uploadTargetId, setUploadTargetId] = useState<number | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  const yearEntries = dashboard.cashflow_entries.filter(
    (e) => e.tax_year === taxYear
  );
  const q = query.trim().toLowerCase();
  const visibleEntries = yearEntries.filter((e) => {
    if (flowFilter !== "ALL" && e.flow_type !== flowFilter) return false;
    if (!q) return true;
    return (
      e.description.toLowerCase().includes(q) ||
      e.tax_category_name.toLowerCase().includes(q) ||
      (e.doc_no ?? "").toLowerCase().includes(q)
    );
  });

  const grossIncome = yearEntries
    .filter((e) => e.flow_type === "INFLOW")
    .reduce((s, e) => s + e.amount_sen, 0);
  const cogs = yearEntries
    .filter((e) => e.tax_category_code === "EXP_COGS")
    .reduce((s, e) => s + e.amount_sen, 0);
  const allowable = yearEntries
    .filter(
      (e) =>
        e.flow_type === "OUTFLOW" &&
        e.is_tax_allowable &&
        e.tax_category_code !== "EXP_COGS"
    )
    .reduce((s, e) => s + e.amount_sen, 0);
  const nonAllowable = yearEntries
    .filter((e) => e.flow_type === "OUTFLOW" && !e.is_tax_allowable)
    .reduce((s, e) => s + e.amount_sen, 0);
  const receiptsCount = yearEntries.filter((e) => !!e.receipt_path).length;
  const adjustedIncome = grossIncome - cogs - allowable;

  const handleExportTcc = async () => {
    setExporting(true);
    try {
      const rel = await exportTccTaxPack(taxYear);
      onNotify(`Exported TCC Tax Pack: SSM/${rel}`, false, rel);
      onRefresh();
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    } finally {
      setExporting(false);
    }
  };

  const handleReceiptPick = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file || uploadTargetId === null) return;
    try {
      const b64 = await readFileAsBase64(file);
      const rel = await attachCashflowReceipt(uploadTargetId, file.name, b64);
      onNotify(`Receipt saved → SSM/${rel}`, false, rel);
      onRefresh();
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    } finally {
      setUploadTargetId(null);
    }
  };

  const handleToggleRec = async (entry: CashflowEntryRecord) => {
    try {
      await toggleCashflowReconciled(entry.id, !entry.is_reconciled);
      onRefresh();
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    }
  };

  const handleDeleteEntry = async (entry: CashflowEntryRecord) => {
    try {
      await deleteCashflowEntry(entry.id);
      onNotify("Deleted cashflow entry");
      onRefresh();
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    }
  };

  const handleTccStatusChange = async (id: number, status: string) => {
    try {
      await updateTccChecklistStatus(id, status);
      onNotify("Updated TCC checklist status");
      onRefresh();
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    }
  };

  return (
    <div className="space-y-6">
      <input
        ref={fileInputRef}
        type="file"
        accept=".pdf,.png,.jpg,.jpeg,.webp"
        className="hidden"
        onChange={(e) => void handleReceiptPick(e)}
      />

      {/* Action Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2.5">
          <span className="text-xs font-medium text-[var(--text-muted)]">
            Tax Year (YA):
          </span>
          <select
            value={taxYear}
            onChange={(e) => setTaxYear(Number(e.target.value))}
            className="font-mono-num rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-1.5 text-xs font-semibold text-[var(--text-primary)] outline-none focus:border-sky-500"
          >
            <option value={2025}>YA 2025</option>
            <option value={2026}>YA 2026</option>
            <option value={2027}>YA 2027</option>
          </select>
        </div>

        <div className="flex flex-wrap items-center gap-2.5">
          <button
            type="button"
            disabled={exporting}
            onClick={() => void handleExportTcc()}
            className="inline-flex items-center gap-1.5 rounded-xl border border-emerald-500/40 bg-emerald-500/12 px-3.5 py-2 text-xs font-semibold text-emerald-600 transition-colors hover:bg-emerald-500/20 disabled:opacity-50 dark:text-emerald-300"
          >
            <Download className="h-3.5 w-3.5" />
            {exporting ? "Exporting ZIP..." : `Export TCC Tax Pack (.zip)`}
          </button>

          <button
            type="button"
            onClick={() => setModalOpen(true)}
            className="inline-flex items-center gap-1.5 rounded-xl bg-sky-600 px-3.5 py-2 text-xs font-semibold text-white shadow-sm hover:bg-sky-500"
          >
            <Plus className="h-3.5 w-3.5" />
            Record Cashflow
          </button>
        </div>
      </div>

      {/* Form B Summary Cards */}
      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-4">
        <div className="surface-card rounded-2xl p-5">
          <p className="text-xs font-medium text-[var(--text-muted)]">
            Gross Business Income
          </p>
          <p className="font-mono-num mt-2 text-xl font-bold text-emerald-500">
            {formatRM(grossIncome)}
          </p>
          <p className="mt-1 text-[11px] text-[var(--text-muted)]">
            YA {taxYear} • Inflows
          </p>
        </div>

        <div className="surface-card rounded-2xl p-5">
          <p className="text-xs font-medium text-[var(--text-muted)]">
            Allowable Expenses (Sec. 33)
          </p>
          <p className="font-mono-num mt-2 text-xl font-bold text-sky-400">
            {formatRM(cogs + allowable)}
          </p>
          <p className="mt-1 text-[11px] text-[var(--text-muted)]">
            COGS {formatRM(cogs)} + OpEx {formatRM(allowable)}
          </p>
        </div>

        <div className="surface-card rounded-2xl p-5">
          <p className="text-xs font-medium text-[var(--text-muted)]">
            Non-Allowable Add-Back
          </p>
          <p className="font-mono-num mt-2 text-xl font-bold text-amber-400">
            {formatRM(nonAllowable)}
          </p>
          <p className="mt-1 text-[11px] text-[var(--text-muted)]">
            Drawings, penalties & CapEx
          </p>
        </div>

        <div className="surface-card rounded-2xl p-5">
          <p className="text-xs font-medium text-[var(--text-muted)]">
            Est. Adjusted Income
          </p>
          <p className="font-mono-num mt-2 text-xl font-bold text-[var(--text-primary)]">
            {formatRM(adjustedIncome)}
          </p>
          <p className="mt-1 text-[11px] text-[var(--text-muted)]">
            {receiptsCount}/{yearEntries.length} receipts attached
          </p>
        </div>
      </div>

      {/* Cashflow Ledger Table */}
      <div className="surface-card overflow-hidden rounded-2xl">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border-subtle)] px-5 py-4">
          <div>
            <h3 className="text-sm font-semibold text-[var(--text-primary)]">
              Cashflow Ledger — YA {taxYear} ({visibleEntries.length})
            </h3>
            <p className="text-xs text-[var(--text-muted)]">
              Auto-syncs when Invoices are marked Paid or Local Orders Completed
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <div className="surface-elevated inline-flex rounded-lg p-0.5 text-[11px]">
              {(["ALL", "INFLOW", "OUTFLOW"] as const).map((f) => (
                <button
                  key={f}
                  type="button"
                  onClick={() => setFlowFilter(f)}
                  className={`rounded-md px-2.5 py-1 font-semibold ${
                    flowFilter === f
                      ? "bg-sky-600 text-white"
                      : "text-[var(--text-secondary)]"
                  }`}
                >
                  {f}
                </button>
              ))}
            </div>
            <div className="relative">
              <Search className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
              <input
                type="text"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Search ledger..."
                className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] py-1 pl-8 pr-2.5 text-xs text-[var(--text-primary)] outline-none focus:border-sky-500"
              />
            </div>
          </div>
        </div>

        {visibleEntries.length === 0 ? (
          <div className="px-6 py-10 text-center text-xs text-[var(--text-muted)]">
            No cashflow entries for YA {taxYear} yet. Click <strong>Record Cashflow</strong> or mark an Invoice as <strong>Paid</strong> to auto-record.
          </div>
        ) : (
          <div className="scroll-region-x">
            <table className="w-full text-left text-xs">
              <thead className="bg-[var(--bg-surface-elevated)] text-[11px] uppercase tracking-wider text-[var(--text-muted)]">
                <tr>
                  <th className="px-4 py-3 text-center font-semibold">Rec.</th>
                  <th className="px-4 py-3 font-semibold">Date</th>
                  <th className="px-4 py-3 font-semibold">Description</th>
                  <th className="px-4 py-3 font-semibold">Category</th>
                  <th className="px-4 py-3 text-right font-semibold">Amount</th>
                  <th className="px-4 py-3 font-semibold">Receipt</th>
                  <th className="px-4 py-3 text-right font-semibold">Actions</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--border-subtle)]">
                {visibleEntries.map((entry) => (
                  <tr
                    key={entry.id}
                    className="transition-colors hover:bg-[var(--bg-surface-elevated)]/60"
                  >
                    <td className="px-4 py-3 text-center">
                      <input
                        type="checkbox"
                        checked={entry.is_reconciled}
                        onChange={() => void handleToggleRec(entry)}
                        className="h-3.5 w-3.5 cursor-pointer rounded border-slate-400 text-emerald-500"
                        title="Toggle reconciled with bank statement"
                      />
                    </td>
                    <td className="font-mono-num whitespace-nowrap px-4 py-3 text-[var(--text-secondary)]">
                      {entry.entry_date}
                    </td>
                    <td className="max-w-xs truncate px-4 py-3 font-medium text-[var(--text-primary)]">
                      {entry.description}
                    </td>
                    <td className="whitespace-nowrap px-4 py-3">
                      <span
                        className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                          entry.is_tax_allowable
                            ? "bg-sky-500/15 text-sky-400"
                            : "bg-amber-500/15 text-amber-400"
                        }`}
                      >
                        {entry.tax_category_name}
                      </span>
                    </td>
                    <td
                      className={`font-mono-num whitespace-nowrap px-4 py-3 text-right font-semibold ${
                        entry.flow_type === "INFLOW"
                          ? "text-emerald-500"
                          : "text-rose-400"
                      }`}
                    >
                      {entry.flow_type === "INFLOW" ? "+" : "−"}
                      {formatRM(entry.amount_sen)}
                    </td>
                    <td className="whitespace-nowrap px-4 py-3">
                      {entry.receipt_path ? (
                        <button
                          type="button"
                          onClick={() =>
                            void openWorkspaceFile(entry.receipt_path!).catch((err) =>
                              onNotify(String(err), true)
                            )
                          }
                          className="inline-flex items-center gap-1 rounded bg-emerald-500/15 px-2 py-0.5 text-[10px] font-semibold text-emerald-400 hover:bg-emerald-500/25"
                        >
                          <ExternalLink className="h-3 w-3" />
                          View
                        </button>
                      ) : (
                        <button
                          type="button"
                          onClick={() => {
                            setUploadTargetId(entry.id);
                            fileInputRef.current?.click();
                          }}
                          className="inline-flex items-center gap-1 rounded bg-slate-500/15 px-2 py-0.5 text-[10px] font-semibold text-[var(--text-secondary)] hover:bg-sky-500/15 hover:text-sky-400"
                        >
                          <Paperclip className="h-3 w-3" />
                          Attach
                        </button>
                      )}
                    </td>
                    <td className="whitespace-nowrap px-4 py-3 text-right">
                      <button
                        type="button"
                        onClick={() => void handleDeleteEntry(entry)}
                        className="rounded p-1 text-[var(--text-muted)] hover:bg-rose-500/15 hover:text-rose-500"
                        title="Delete entry"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>

      {/* TCC Compliance Checklist (Interactive) */}
      <div className="surface-card rounded-2xl p-5">
        <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="text-sm font-semibold text-[var(--text-primary)]">
              Malaysia TCC Compliance Checklist (YA 2026)
            </h3>
            <p className="text-xs text-[var(--text-muted)]">
              Update statuses as you complete MyTax / SSM filings
            </p>
          </div>
          <span className="inline-flex items-center gap-1.5 rounded-full bg-emerald-500/15 px-3 py-1 text-xs font-semibold text-emerald-600 dark:text-emerald-300">
            <ShieldCheck className="h-3.5 w-3.5" />
            {dashboard.tcc_readiness_pct}% Ready
          </span>
        </div>

        <div className="space-y-2.5">
          {dashboard.tcc_checklist.map((item) => (
            <div
              key={item.id}
              className="surface-elevated flex flex-wrap items-center justify-between gap-3 rounded-xl px-4 py-3"
            >
              <div className="flex min-w-0 items-center gap-3">
                {item.status === "COMPLIANT" ? (
                  <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-500" />
                ) : item.status === "OVERDUE" ? (
                  <ShieldAlert className="h-4 w-4 shrink-0 text-rose-500" />
                ) : (
                  <Clock className="h-4 w-4 shrink-0 text-amber-400" />
                )}
                <div className="min-w-0">
                  <p className="text-xs font-semibold text-[var(--text-primary)]">
                    {item.title}
                  </p>
                  <p className="text-[11px] text-[var(--text-muted)]">
                    {item.notes ?? "—"}
                    {item.due_date ? ` • Due ${item.due_date}` : ""}
                  </p>
                </div>
              </div>
              <select
                value={item.status}
                onChange={(e) => void handleTccStatusChange(item.id, e.target.value)}
                className={`cursor-pointer rounded-full border-0 px-2.5 py-1 text-[10px] font-semibold outline-none ${
                  item.status === "COMPLIANT"
                    ? "bg-emerald-500/15 text-emerald-600 dark:text-emerald-300"
                    : item.status === "IN_PROGRESS"
                      ? "bg-sky-500/15 text-sky-600 dark:text-sky-300"
                      : item.status === "OVERDUE"
                        ? "bg-rose-500/15 text-rose-500"
                        : "bg-amber-500/15 text-amber-600 dark:text-amber-300"
                }`}
              >
                <option value="PENDING" className="bg-slate-900 text-white">PENDING</option>
                <option value="IN_PROGRESS" className="bg-slate-900 text-white">IN PROGRESS</option>
                <option value="COMPLIANT" className="bg-slate-900 text-white">COMPLIANT</option>
                <option value="OVERDUE" className="bg-slate-900 text-white">OVERDUE</option>
              </select>
            </div>
          ))}
        </div>
      </div>

      {/* Collapsible LHDN Categories Reference */}
      <div className="surface-card overflow-hidden rounded-2xl">
        <button
          type="button"
          onClick={() => setShowCategories((v) => !v)}
          className="flex w-full items-center justify-between px-5 py-3.5 text-left"
        >
          <span className="text-xs font-semibold text-[var(--text-primary)]">
            LHDN Form B Tax Categories Reference ({dashboard.tax_categories.length})
          </span>
          {showCategories ? (
            <ChevronUp className="h-4 w-4 text-[var(--text-muted)]" />
          ) : (
            <ChevronDown className="h-4 w-4 text-[var(--text-muted)]" />
          )}
        </button>

        {showCategories && (
          <div className="scroll-region-x border-t border-[var(--border-subtle)]">
            <table className="w-full text-left text-xs">
              <thead className="bg-[var(--bg-surface-elevated)] text-[11px] uppercase tracking-wider text-[var(--text-muted)]">
                <tr>
                  <th className="px-5 py-2.5 font-semibold">Code</th>
                  <th className="px-5 py-2.5 font-semibold">Category Name</th>
                  <th className="px-5 py-2.5 font-semibold">Flow</th>
                  <th className="px-5 py-2.5 font-semibold">Form B Section</th>
                  <th className="px-5 py-2.5 font-semibold">Status</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--border-subtle)]">
                {dashboard.tax_categories.map((cat) => (
                  <tr key={cat.code}>
                    <td className="font-mono-num px-5 py-2.5 font-semibold text-[var(--text-primary)]">
                      {cat.code}
                    </td>
                    <td className="px-5 py-2.5 text-[var(--text-primary)]">
                      {cat.name}
                    </td>
                    <td className="px-5 py-2.5 text-[var(--text-secondary)]">
                      {cat.flow_type}
                    </td>
                    <td className="px-5 py-2.5 text-[var(--text-secondary)]">
                      {cat.form_b_section}
                    </td>
                    <td className="px-5 py-2.5">
                      <span
                        className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                          cat.is_tax_allowable
                            ? "bg-sky-500/15 text-sky-400"
                            : "bg-amber-500/15 text-amber-400"
                        }`}
                      >
                        {cat.is_tax_allowable ? "Allowable" : "Non-Allowable"}
                      </span>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>

      <CashflowModal
        open={modalOpen}
        onClose={() => setModalOpen(false)}
        taxCategories={dashboard.tax_categories}
        contacts={dashboard.contacts}
        onSaved={(entry) => {
          onNotify(`Recorded ${entry.flow_type}: ${formatRM(entry.amount_sen)}`);
          onRefresh();
        }}
      />
    </div>
  );
};
