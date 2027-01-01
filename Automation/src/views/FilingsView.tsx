import React, { useState } from "react";
import {
  ArrowRight,
  CheckCircle2,
  ExternalLink,
  FileDown,
  FileOutput,
  FileSpreadsheet,
  PencilLine,
  Plus,
  RotateCcw,
  Trash2,
  XCircle,
} from "lucide-react";
import {
  exportDocumentPdf,
  formatRM,
  openWorkspaceFile,
  restoreMissingTemplates,
  updateDocumentStatus,
} from "../lib/tauri";
import { DiscardDraftModal } from "../components/DiscardDraftModal";
import type {
  DashboardSnapshot,
  DocType,
  DocumentSummary,
  WorkspaceStatus,
} from "../types/app";

interface FilingsViewProps {
  workspace: WorkspaceStatus;
  dashboard: DashboardSnapshot;
  testingMode: boolean;
  onOpenBuilder: (docType: DocType) => void;
  onConvertQt: (qtId: number, targetType: DocType) => void;
  onGenerateTest: () => void;
  onRefresh: () => void;
  onNotify: (msg: string, isError?: boolean) => void;
  onOpenInStudio?: (relPath: string) => void;
}

const STATUS_OPTIONS_BY_TYPE: Record<string, string[]> = {
  QT: ["Draft", "Sent", "Approved", "Rejected", "Expired"],
  INV: ["Draft", "Sent", "Unpaid", "Paid", "Overdue"],
  LO: ["Draft", "Issued", "Delivered", "Completed", "Cancelled"],
  SO_ITEMIZED: ["Draft", "Scheduled", "In Progress", "Completed", "Cancelled"],
  SO_PACKAGE: ["Draft", "Scheduled", "In Progress", "Completed", "Cancelled"],
  CLM: ["Submitted", "Approved", "Rejected"],
};

const STATUS_STYLES: Record<string, string> = {
  Approved: "bg-emerald-500/15 text-emerald-600 dark:text-emerald-300",
  Paid: "bg-emerald-500/15 text-emerald-600 dark:text-emerald-300",
  Completed: "bg-emerald-500/15 text-emerald-600 dark:text-emerald-300",
  Unpaid: "bg-amber-500/15 text-amber-600 dark:text-amber-300",
  "In Progress": "bg-amber-500/15 text-amber-600 dark:text-amber-300",
  Delivered: "bg-amber-500/15 text-amber-600 dark:text-amber-300",
  Draft: "bg-slate-500/15 text-[var(--text-secondary)]",
  Submitted: "bg-sky-500/15 text-sky-600 dark:text-sky-300",
  Sent: "bg-sky-500/15 text-sky-600 dark:text-sky-300",
  Issued: "bg-sky-500/15 text-sky-600 dark:text-sky-300",
  Scheduled: "bg-sky-500/15 text-sky-600 dark:text-sky-300",
  Overdue: "bg-rose-500/15 text-rose-600 dark:text-rose-300",
  Rejected: "bg-rose-500/15 text-rose-600 dark:text-rose-300",
  Cancelled: "bg-rose-500/15 text-rose-600 dark:text-rose-300",
  Expired: "bg-rose-500/15 text-rose-600 dark:text-rose-300",
};

export const FilingsView: React.FC<FilingsViewProps> = ({
  workspace,
  dashboard,
  testingMode,
  onOpenBuilder,
  onConvertQt,
  onGenerateTest,
  onRefresh,
  onNotify,
  onOpenInStudio,
}) => {
  const [exportingId, setExportingId] = useState<number | null>(null);
  const [discardTarget, setDiscardTarget] = useState<DocumentSummary | null>(null);
  const [restoringTemplates, setRestoringTemplates] = useState(false);

  const missingTemplateCount = workspace.templates.filter((t) => !t.exists).length;

  const handleRestoreTemplates = async () => {
    setRestoringTemplates(true);
    try {
      const restored = await restoreMissingTemplates();
      if (restored.length > 0) {
        onNotify(`Restored ${restored.length} missing template(s): ${restored.join(", ")}`);
      } else {
        onNotify("All 6 master templates are already linked.");
      }
      onRefresh();
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    } finally {
      setRestoringTemplates(false);
    }
  };

  const handleStatusChange = async (doc: DocumentSummary, nextStatus: string) => {
    try {
      const res = await updateDocumentStatus(doc.id, nextStatus);
      const msg = res.auto_cashflow_message
        ? `${doc.doc_no} → ${nextStatus} • ${res.auto_cashflow_message}`
        : `${doc.doc_no} status updated to ${nextStatus}`;
      onNotify(msg);
      onRefresh();
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    }
  };

  const handleExportPdf = async (doc: DocumentSummary) => {
    setExportingId(doc.id);
    try {
      const rel = await exportDocumentPdf(doc.id);
      onNotify(`Exported PDF: ${rel}`);
      onRefresh();
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    } finally {
      setExportingId(null);
    }
  };

  const handlePdfAction = async (doc: DocumentSummary) => {
    if (doc.pdf_path) {
      try {
        await openWorkspaceFile(doc.pdf_path);
      } catch (err) {
        onNotify(err instanceof Error ? err.message : String(err), true);
      }
      return;
    }
    await handleExportPdf(doc);
  };

  return (
    <div className="space-y-6">
      {/* 5 Linked Template Cards (Click any to launch Quick Filing Builder) */}
      <div>
        <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="text-sm font-semibold text-[var(--text-primary)]">
              Master Excel Templates (Templete/)
            </h3>
            <p className="text-xs text-[var(--text-muted)]">
              Click any template card to fill in & generate a styled .xlsx filing immediately
            </p>
          </div>
          <div className="flex items-center gap-2">
            {missingTemplateCount > 0 && (
              <button
                type="button"
                disabled={restoringTemplates}
                onClick={() => void handleRestoreTemplates()}
                className="inline-flex items-center gap-1.5 rounded-xl border border-amber-500/45 bg-amber-500/15 px-3 py-1.5 text-xs font-semibold text-amber-500 transition-colors hover:bg-amber-500/25 disabled:cursor-not-allowed disabled:opacity-60 dark:text-amber-300"
              >
                <RotateCcw className={`h-3.5 w-3.5 ${restoringTemplates ? "animate-spin" : ""}`} />
                {restoringTemplates
                  ? "Restoring..."
                  : `Restore Missing Templates (${missingTemplateCount})`}
              </button>
            )}
            {testingMode && (
              <button
                type="button"
                onClick={onGenerateTest}
                className="inline-flex items-center gap-1.5 rounded-xl border border-amber-500/35 bg-[var(--bg-surface-elevated)] px-3 py-1.5 text-xs font-medium text-amber-400 transition-colors hover:border-amber-400"
              >
                <FileOutput className="h-3.5 w-3.5" />
                Test Spinner
              </button>
            )}
            <button
              type="button"
              onClick={() => onOpenBuilder("QT")}
              className="inline-flex items-center gap-1.5 rounded-xl bg-sky-600 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-sky-500"
            >
              <Plus className="h-3.5 w-3.5" />
              Create Filing
            </button>
          </div>
        </div>

        <div className="grid grid-cols-1 gap-4 md:grid-cols-2 xl:grid-cols-3">
          {workspace.templates.map((tpl) => {
            const templateRelPath = `Templete/${tpl.filename}`;
            return (
              <div
                key={tpl.code}
                className="surface-card group flex flex-col justify-between rounded-2xl p-4 text-left transition-all hover:border-sky-500/50 hover:shadow-md hover:shadow-sky-500/5"
              >
                <button
                  type="button"
                  onClick={() => onOpenBuilder(tpl.code as DocType)}
                  className="w-full cursor-pointer text-left focus:outline-none"
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="flex items-center gap-2.5">
                      <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-sky-500/15 text-sky-500 transition-colors group-hover:bg-sky-500 group-hover:text-white">
                        <FileSpreadsheet className="h-4 w-4" />
                      </div>
                      <div>
                        <h4 className="text-sm font-semibold text-[var(--text-primary)]">
                          {tpl.label}
                        </h4>
                        <p className="font-mono-num text-[11px] text-[var(--text-muted)]">
                          Prefix: {tpl.prefix}XXXX
                        </p>
                      </div>
                    </div>
                    {tpl.exists ? (
                      <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/15 px-2 py-0.5 text-[10px] font-semibold text-emerald-600 dark:text-emerald-300">
                        <CheckCircle2 className="h-3 w-3" />
                        Linked
                      </span>
                    ) : (
                      <span className="inline-flex items-center gap-1 rounded-full bg-rose-500/15 px-2 py-0.5 text-[10px] font-semibold text-rose-500">
                        <XCircle className="h-3 w-3" />
                        Missing
                      </span>
                    )}
                  </div>

                  <p className="mt-3 truncate text-[11px] text-[var(--text-secondary)]">
                    {tpl.filename}
                  </p>
                </button>

                <div className="mt-4 space-y-2.5 border-t border-[var(--border-subtle)] pt-3">
                  <div className="flex items-center justify-between text-[11px] text-[var(--text-muted)]">
                    <span>Offset: +{tpl.default_offset_days} days</span>
                    <button
                      type="button"
                      onClick={() => onOpenBuilder(tpl.code as DocType)}
                      className="inline-flex items-center gap-1 font-semibold text-sky-500 hover:text-sky-400"
                    >
                      {tpl.code === "CLM" ? "Open Expense Claims" : "New "}
                      {tpl.code === "SO_ITEMIZED"
                        ? "SO (Item)"
                        : tpl.code === "SO_PACKAGE"
                          ? "SO (Pkg)"
                          : tpl.code === "CLM"
                            ? ""
                            : tpl.code}
                      <ArrowRight className="h-3 w-3" />
                    </button>
                  </div>

                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      disabled={!tpl.exists || !onOpenInStudio}
                      onClick={() => onOpenInStudio?.(templateRelPath)}
                      className="inline-flex flex-1 items-center justify-center gap-1 rounded-lg bg-indigo-500/15 px-2 py-1 text-[10px] font-semibold text-indigo-600 transition-colors hover:bg-indigo-500/25 disabled:cursor-not-allowed disabled:opacity-45 dark:text-indigo-300"
                      title={
                        !tpl.exists
                          ? "Template file missing"
                          : onOpenInStudio
                            ? `Edit ${templateRelPath} in XLSX Studio`
                            : "Open in XLSX Studio"
                      }
                    >
                      <PencilLine className="h-3 w-3" />
                      Edit in Studio
                    </button>
                    <button
                      type="button"
                      disabled={!tpl.exists}
                      onClick={() =>
                        void openWorkspaceFile(templateRelPath).catch((err) =>
                          onNotify(String(err), true)
                        )
                      }
                      className="inline-flex flex-1 items-center justify-center gap-1 rounded-lg bg-emerald-500/15 px-2 py-1 text-[10px] font-semibold text-emerald-600 transition-colors hover:bg-emerald-500/25 disabled:cursor-not-allowed disabled:opacity-45 dark:text-emerald-300"
                      title={
                        tpl.exists
                          ? `Direct Edit ${templateRelPath} in Excel / LibreOffice`
                          : "Template file missing"
                      }
                    >
                      <ExternalLink className="h-3 w-3" />
                      Direct Edit
                    </button>
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      </div>

      {/* Document Filing Records Table */}
      <div className="surface-card overflow-hidden rounded-2xl">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] px-5 py-4">
          <div>
            <h3 className="text-sm font-semibold text-[var(--text-primary)]">
              Document Filing Records ({dashboard.documents.length})
            </h3>
            <p className="text-xs text-[var(--text-muted)]">
              Update status, open XLSX/PDF directly, or 1-click convert Quotation → Invoice / Service Order
            </p>
          </div>
        </div>

        <div className="scroll-region-x">
          <table className="w-full text-left text-xs">
            <thead className="bg-[var(--bg-surface-elevated)] text-[11px] uppercase tracking-wider text-[var(--text-muted)]">
              <tr>
                <th className="px-5 py-3 font-semibold">Doc No.</th>
                <th className="px-5 py-3 font-semibold">Type</th>
                <th className="px-5 py-3 font-semibold">Client / Supplier</th>
                <th className="px-5 py-3 font-semibold">Issue Date</th>
                <th className="px-5 py-3 font-semibold">Ref</th>
                <th className="px-5 py-3 text-right font-semibold">Total</th>
                <th className="px-5 py-3 font-semibold">Status</th>
                <th className="px-5 py-3 text-right font-semibold">Actions & Files</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[var(--border-subtle)]">
              {dashboard.documents.map((doc) => {
                const statusOpts = STATUS_OPTIONS_BY_TYPE[doc.doc_type] ?? ["Draft"];
                return (
                  <tr
                    key={doc.id}
                    className="transition-colors hover:bg-[var(--bg-surface-elevated)]/60"
                  >
                    <td className="font-mono-num whitespace-nowrap px-5 py-3.5 font-semibold text-[var(--text-primary)]">
                      {doc.doc_no}
                    </td>
                    <td className="whitespace-nowrap px-5 py-3.5 text-[var(--text-secondary)]">
                      {doc.doc_type}
                    </td>
                    <td className="whitespace-nowrap px-5 py-3.5 text-[var(--text-primary)]">
                      {doc.contact_name ?? "—"}
                    </td>
                    <td className="font-mono-num whitespace-nowrap px-5 py-3.5 text-[var(--text-secondary)]">
                      {doc.issue_date}
                    </td>
                    <td className="font-mono-num whitespace-nowrap px-5 py-3.5 text-[var(--text-muted)]">
                      {doc.reference_no ?? "—"}
                    </td>
                    <td className="font-mono-num whitespace-nowrap px-5 py-3.5 text-right font-semibold text-[var(--text-primary)]">
                      {formatRM(doc.total_sen)}
                    </td>
                    <td className="whitespace-nowrap px-5 py-3.5">
                      <select
                        value={doc.status}
                        onChange={(e) => void handleStatusChange(doc, e.target.value)}
                        className={`cursor-pointer rounded-full border-0 px-2.5 py-0.5 text-[11px] font-semibold outline-none ${
                          STATUS_STYLES[doc.status] ?? STATUS_STYLES.Draft
                        }`}
                      >
                        {statusOpts.map((st) => (
                          <option
                            key={st}
                            value={st}
                            className="bg-slate-900 text-white"
                          >
                            {st}
                          </option>
                        ))}
                      </select>
                    </td>
                    <td className="whitespace-nowrap px-5 py-3.5 text-right">
                      <div className="inline-flex items-center gap-1.5">
                        {doc.doc_type === "QT" && (
                          <>
                            <button
                              type="button"
                              onClick={() => onConvertQt(doc.id, "INV")}
                              className="rounded-md bg-sky-500/15 px-2 py-1 text-[10px] font-semibold text-sky-600 hover:bg-sky-500/25 dark:text-sky-300"
                              title="Convert Quotation to Invoice"
                            >
                              → INV
                            </button>
                            <button
                              type="button"
                              onClick={() => onConvertQt(doc.id, "SO_ITEMIZED")}
                              className="rounded-md bg-indigo-500/15 px-2 py-1 text-[10px] font-semibold text-indigo-600 hover:bg-indigo-500/25 dark:text-indigo-300"
                              title="Convert Quotation to Service Order"
                            >
                              → SO
                            </button>
                          </>
                        )}

                        {doc.xlsx_path && (
                          <>
                            <button
                              type="button"
                              disabled={!onOpenInStudio}
                              onClick={() => onOpenInStudio?.(doc.xlsx_path!)}
                              className="inline-flex items-center gap-1 rounded-md bg-indigo-500/15 px-2 py-1 text-[10px] font-semibold text-indigo-600 hover:bg-indigo-500/25 disabled:cursor-not-allowed disabled:opacity-45 dark:text-indigo-300"
                              title={
                                onOpenInStudio
                                  ? `Edit ${doc.xlsx_path} in XLSX Studio`
                                  : "Open in XLSX Studio"
                              }
                            >
                              <PencilLine className="h-3 w-3" />
                              Edit in Studio
                            </button>
                            <button
                              type="button"
                              onClick={() =>
                                void openWorkspaceFile(doc.xlsx_path!).catch(
                                  (err) => onNotify(String(err), true)
                                )
                              }
                              className="inline-flex items-center gap-1 rounded-md bg-emerald-500/15 px-2 py-1 text-[10px] font-semibold text-emerald-600 hover:bg-emerald-500/25 dark:text-emerald-300"
                              title={`Direct Edit ${doc.xlsx_path} in Excel / LibreOffice`}
                            >
                              <ExternalLink className="h-3 w-3" />
                              Direct Edit
                            </button>
                          </>
                        )}

                        <button
                          type="button"
                          disabled={exportingId === doc.id}
                          onClick={() => void handlePdfAction(doc)}
                          className={`inline-flex items-center gap-1 rounded-md px-2 py-1 text-[10px] font-semibold ${
                            doc.pdf_path
                              ? "bg-rose-500/15 text-rose-600 hover:bg-rose-500/25 dark:text-rose-300"
                              : "bg-slate-500/15 text-[var(--text-secondary)] hover:bg-rose-500/15 hover:text-rose-500"
                          }`}
                          title={
                            doc.pdf_path
                              ? `Open ${doc.pdf_path}`
                              : "Export PDF via Excel COM"
                          }
                        >
                          <FileDown className="h-3 w-3" />
                          {exportingId === doc.id
                            ? "..."
                            : doc.pdf_path
                              ? "PDF"
                              : "Export PDF"}
                        </button>

                        {doc.doc_type === "CLM" && doc.pdf_path && doc.xlsx_path && (
                          <button
                            type="button"
                            disabled={exportingId === doc.id}
                            onClick={() => void handleExportPdf(doc)}
                            className="inline-flex items-center gap-1 rounded-md bg-slate-500/15 px-2 py-1 text-[10px] font-semibold text-[var(--text-secondary)] hover:bg-rose-500/15 hover:text-rose-500 disabled:opacity-50"
                            title="Re-export Claim A4 PDF from XLSX via Excel COM"
                          >
                            <FileDown className="h-3 w-3" />
                            {exportingId === doc.id ? "..." : "Export PDF"}
                          </button>
                        )}

                        {doc.status === "Draft" && (
                          <button
                            type="button"
                            onClick={() => setDiscardTarget(doc)}
                            className="inline-flex items-center gap-1 rounded-md bg-rose-600/15 px-2 py-1 text-[10px] font-semibold text-rose-500 hover:bg-rose-600/25"
                            title="Discard draft (requires CONFIRM + human hold check)"
                          >
                            <Trash2 className="h-3 w-3" />
                            Discard
                          </button>
                        )}
                      </div>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </div>

      <DiscardDraftModal
        doc={discardTarget}
        onClose={() => setDiscardTarget(null)}
        onDiscarded={(msg) => {
          onNotify(msg);
          onRefresh();
        }}
      />
    </div>
  );
};
