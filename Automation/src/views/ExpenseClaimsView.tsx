import React, { useCallback, useEffect, useRef, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  ExternalLink,
  FileSpreadsheet,
  FileText,
  FolderSearch,
  Loader2,
  Plus,
  ReceiptText,
  Trash2,
  Upload,
  X,
} from "lucide-react";
import {
  approveExpenseClaim,
  createExpenseClaim,
  deleteExpenseClaim,
  ensureClaimTemplate,
  formatRM,
  getExpenseClaimDetail,
  listExpenseClaims,
  openWorkspaceFile,
  scanClaimPdfs,
  submitClaimPdf,
} from "../lib/tauri";
import type {
  ExpenseClaimDetail,
  ExpenseClaimRecord,
  InventoryItemRecord,
} from "../types/app";
import { listInventoryItems } from "../lib/tauri";

interface ExpenseClaimsViewProps {
  onOpenInGridCraft: (relPath: string) => void;
  onRefreshDashboard: () => void;
  onNotify: (msg: string, isError?: boolean) => void;
}

const CLAIM_CATEGORIES = [
  { id: "TRAVEL", label: "Travel & Mileage" },
  { id: "SUBSISTENCE_LODGING", label: "Subsistence & Lodging" },
  { id: "ENTERTAINMENT", label: "Entertainment" },
  { id: "MISC_STOCK", label: "Misc & Stock" },
];

export const ExpenseClaimsView: React.FC<ExpenseClaimsViewProps> = ({
  onOpenInGridCraft,
  onRefreshDashboard,
  onNotify,
}) => {
  const [claims, setClaims] = useState<ExpenseClaimRecord[]>([]);
  const [selected, setSelected] = useState<ExpenseClaimDetail | null>(null);
  const [scanning, setScanning] = useState(false);
  const [uploading, setUploading] = useState(false);
  const [approving, setApproving] = useState(false);
  const [dragActive, setDragActive] = useState(false);
  const [showNewModal, setShowNewModal] = useState(false);
  const [inventoryItems, setInventoryItems] = useState<InventoryItemRecord[]>([]);
  const [approverName, setApproverName] = useState("Employer Admin");
  const [bankRef, setBankRef] = useState("");
  const pdfInputRef = useRef<HTMLInputElement | null>(null);

  // Manual claim draft state
  const [claimantName, setClaimantName] = useState("");
  const [department, setDepartment] = useState("Operations");
  const [claimPeriod, setClaimPeriod] = useState(new Date().toISOString().slice(0, 7));
  const [advanceRm, setAdvanceRm] = useState("0");
  const [draftCategory, setDraftCategory] = useState("TRAVEL");
  const [draftPurpose, setDraftPurpose] = useState("");
  const [draftKm, setDraftKm] = useState("");
  const [draftTrips, setDraftTrips] = useState("1");
  const [draftMileageRate, setDraftMileageRate] = useState("0.60");
  const [draftTollRm, setDraftTollRm] = useState("0");
  const [draftAmountRm, setDraftAmountRm] = useState("");
  const [draftInvId, setDraftInvId] = useState("");
  const [draftRestockQty, setDraftRestockQty] = useState("0");
  const selectedIdRef = useRef<number | null>(null);
  selectedIdRef.current = selected?.claim.id ?? null;

  const loadClaims = useCallback(async () => {
    try {
      const list = await listExpenseClaims();
      setClaims(list);
      const activeId = selectedIdRef.current;
      if (activeId !== null && list.some((c) => c.id === activeId)) {
        const det = await getExpenseClaimDetail(activeId).catch(() => null);
        if (det) setSelected(det);
      } else if (list.length > 0) {
        const det = await getExpenseClaimDetail(list[0].id).catch(() => null);
        if (det) setSelected(det);
      } else {
        setSelected(null);
      }
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    }
  }, [onNotify]);

  useEffect(() => {
    void loadClaims();
    void listInventoryItems().then(setInventoryItems).catch(() => {});
  }, [loadClaims]);

  const handleScanFolder = async () => {
    setScanning(true);
    try {
      const res = await scanClaimPdfs();
      onNotify(
        `Scanned ${res.scanned_files} PDF(s): ${res.newly_imported} imported (${res.matched_count} verified match, ${res.mismatched_count} flagged mismatch), ${res.skipped_duplicates} already recorded.`
      );
      await loadClaims();
      onRefreshDashboard();
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    } finally {
      setScanning(false);
    }
  };

  const handlePdfFile = async (file: File) => {
    if (!file.name.toLowerCase().endsWith(".pdf")) {
      onNotify("Please submit a PDF file (e.g. claim_form.pdf).", true);
      return;
    }
    setUploading(true);
    try {
      const b64 = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(String(reader.result ?? ""));
        reader.onerror = () => reject(new Error("Failed to read PDF file."));
        reader.readAsDataURL(file);
      });
      const detail = await submitClaimPdf(file.name, b64);
      setSelected(detail);
      await loadClaims();
      onRefreshDashboard();
      onNotify(
        detail.claim.tally_status === "VERIFIED_MATCH"
          ? `${detail.claim.claim_no} verified & recorded (${formatRM(detail.claim.computed_net_sen)}).`
          : `${detail.claim.claim_no} flagged with tally mismatch — inspect before approving.`,
        detail.claim.tally_status !== "VERIFIED_MATCH"
      );
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    } finally {
      setUploading(false);
    }
  };

  const handleOpenTemplate = async () => {
    try {
      await ensureClaimTemplate();
      onOpenInGridCraft("Templete/Claim_Form_Template.xlsx");
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    }
  };

  const handleApprove = async () => {
    if (!selected) return;
    setApproving(true);
    try {
      const updated = await approveExpenseClaim(
        selected.claim.id,
        approverName.trim() || "Employer Admin",
        "BANK_TRANSFER",
        bankRef.trim() || null
      );
      setSelected(updated);
      setBankRef("");
      await loadClaims();
      onRefreshDashboard();
      onNotify(`Approved ${updated.claim.claim_no} and synced outflow to Cashflow & LHDN TCC.`);
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    } finally {
      setApproving(false);
    }
  };

  const handleDelete = async (claimId: number) => {
    try {
      await deleteExpenseClaim(claimId);
      if (selected?.claim.id === claimId) setSelected(null);
      await loadClaims();
      onRefreshDashboard();
      onNotify("Removed expense claim record.");
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    }
  };

  // Live mileage & net total computation (rate stored as integer sen/km; sub-sen decimals round half-up)
  const parsedMileageRate = Number(draftMileageRate);
  const safeMileageRate =
    Number.isFinite(parsedMileageRate) && parsedMileageRate >= 0 ? parsedMileageRate : 0;
  const rateSenPerKm = Math.max(0, Math.round(safeMileageRate * 100));
  const effectiveRateRm = rateSenPerKm / 100;
  const hasSubSenRounding =
    draftMileageRate.trim() !== "" &&
    Number.isFinite(parsedMileageRate) &&
    parsedMileageRate >= 0 &&
    Math.abs(parsedMileageRate * 100 - rateSenPerKm) > 1e-6;
  const liveKm = Math.max(0, Number(draftKm) || 0);
  const liveTrips = Math.max(1, Number(draftTrips) || 1);
  const liveTollSen = Math.max(0, Math.round((Number(draftTollRm) || 0) * 100));
  const liveAdvanceSen = Math.max(0, Math.round((Number(advanceRm) || 0) * 100));
  const liveMileageSen =
    draftCategory === "TRAVEL" ? Math.round(liveKm * liveTrips * rateSenPerKm) : 0;
  const liveGrossSen =
    draftCategory === "TRAVEL"
      ? liveMileageSen + liveTollSen
      : Math.max(0, Math.round((Number(draftAmountRm) || 0) * 100));
  const liveNetSen = liveGrossSen - liveAdvanceSen;

  const handleCreateManual = async () => {
    if (!claimantName.trim() || !draftPurpose.trim()) {
      onNotify("Enter claimant name and expense purpose.", true);
      return;
    }
    const km = liveKm;
    const trips = liveTrips;
    const tollSen = liveTollSen;
    const manualAmtSen =
      draftCategory === "TRAVEL" ? 0 : Math.max(0, Math.round((Number(draftAmountRm) || 0) * 100));
    const advSen = liveAdvanceSen;
    try {
      const detail = await createExpenseClaim({
        claimant_name: claimantName.trim(),
        department: department.trim() || null,
        claim_period: claimPeriod,
        submission_date: new Date().toISOString().slice(0, 10),
        advance_deduction_sen: advSen,
        items: [
          {
            category: draftCategory,
            item_date: new Date().toISOString().slice(0, 10),
            purpose: draftPurpose.trim(),
            distance_km: draftCategory === "TRAVEL" && km > 0 ? km : null,
            trip_multiplier: trips,
            rate_sen_per_km: rateSenPerKm,
            toll_sen: draftCategory === "TRAVEL" ? tollSen : 0,
            parking_sen: 0,
            allowance_sen: 0,
            inventory_item_id: draftInvId ? Number(draftInvId) : null,
            restock_qty: Number(draftRestockQty) || 0,
            amount_sen: manualAmtSen,
          },
        ],
      });
      setSelected(detail);
      setShowNewModal(false);
      setClaimantName("");
      setDraftPurpose("");
      setDraftKm("");
      setDraftMileageRate("0.60");
      setDraftTollRm("0");
      setAdvanceRm("0");
      setDraftAmountRm("");
      await loadClaims();
      onRefreshDashboard();
      onNotify(`Created ${detail.claim.claim_no} & synced to Document Filing Records.`);
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    }
  };

  const verifiedCount = claims.filter((c) => c.tally_status === "VERIFIED_MATCH").length;
  const flaggedCount = claims.filter((c) => c.tally_status === "MISMATCH_FLAGGED").length;
  const approvedSen = claims
    .filter((c) => c.status === "APPROVED" || c.status === "PAID")
    .reduce((acc, c) => acc + c.computed_net_sen, 0);

  return (
    <div className="space-y-4">
      {/* Option C Top 4-KPI Strip */}
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <div className="surface-card rounded-2xl p-4">
          <p className="text-[11px] font-medium text-[var(--text-muted)]">Submitted Claims</p>
          <p className="font-mono-num mt-1 text-2xl font-bold text-[var(--text-primary)]">{claims.length}</p>
        </div>
        <div className="surface-card rounded-2xl p-4">
          <p className="text-[11px] font-medium text-[var(--text-muted)]">Verified Tally Match</p>
          <p className="font-mono-num mt-1 text-2xl font-bold text-emerald-400">{verifiedCount}</p>
        </div>
        <div className="surface-card rounded-2xl p-4">
          <p className="text-[11px] font-medium text-[var(--text-muted)]">Flagged Mismatches</p>
          <p className="font-mono-num mt-1 text-2xl font-bold text-amber-400">{flaggedCount}</p>
        </div>
        <div className="surface-card rounded-2xl p-4">
          <p className="text-[11px] font-medium text-[var(--text-muted)]">Approved &amp; Synced (TCC)</p>
          <p className="font-mono-num mt-1 text-2xl font-bold text-sky-400">{formatRM(approvedSen)}</p>
        </div>
      </div>

      {/* Action Bar + Auto-Tally PDF Dropzone */}
      <div
        onDragOver={(e) => {
          e.preventDefault();
          setDragActive(true);
        }}
        onDragLeave={() => setDragActive(false)}
        onDrop={(e) => {
          e.preventDefault();
          setDragActive(false);
          const f = e.dataTransfer.files?.[0];
          if (f) void handlePdfFile(f);
        }}
        className={`surface-card flex flex-wrap items-center justify-between gap-4 rounded-2xl border-2 border-dashed p-4 transition-colors ${
          dragActive ? "border-sky-400 bg-sky-500/10" : "border-[var(--border-subtle)]"
        }`}
      >
        <div className="flex items-center gap-3">
          <div className="flex h-11 w-11 items-center justify-center rounded-xl bg-sky-500/15 text-sky-400">
            <FileText className="h-5 w-5" />
          </div>
          <div>
            <h3 className="text-sm font-semibold text-[var(--text-primary)]">
              Submit <code className="text-sky-400">claim_form.pdf</code> for Auto-Tally
            </h3>
            <p className="text-[11px] text-[var(--text-muted)]">
              Drop a submitted PDF here, or save it in your workspace <code className="text-[var(--text-secondary)]">Claims/</code> folder and click Scan.
            </p>
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            disabled={uploading}
            onClick={() => pdfInputRef.current?.click()}
            className="inline-flex items-center gap-1.5 rounded-xl bg-sky-500 px-3.5 py-2 text-xs font-semibold text-white hover:bg-sky-400 disabled:opacity-50"
          >
            {uploading ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Upload className="h-3.5 w-3.5" />}
            Upload PDF
          </button>
          <input
            ref={pdfInputRef}
            type="file"
            accept=".pdf,application/pdf"
            className="hidden"
            onChange={(e) => {
              const f = e.target.files?.[0];
              e.target.value = "";
              if (f) void handlePdfFile(f);
            }}
          />
          <button
            type="button"
            disabled={scanning}
            onClick={() => void handleScanFolder()}
            className="inline-flex items-center gap-1.5 rounded-xl border border-emerald-500/35 bg-emerald-500/10 px-3 py-2 text-xs font-semibold text-emerald-400 hover:bg-emerald-500/20 disabled:opacity-50"
          >
            {scanning ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <FolderSearch className="h-3.5 w-3.5" />}
            Scan Claims/ Folder
          </button>
          <button
            type="button"
            onClick={() => void handleOpenTemplate()}
            className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-xs font-semibold text-[var(--text-secondary)] hover:border-sky-500/40"
          >
            <FileSpreadsheet className="h-3.5 w-3.5 text-emerald-400" />
            Edit Claim Template
          </button>
          <button
            type="button"
            onClick={() => setShowNewModal(true)}
            className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-xs font-semibold text-[var(--text-primary)] hover:border-sky-500/40"
          >
            <Plus className="h-3.5 w-3.5" /> New Claim
          </button>
        </div>
      </div>

      {/* Option B Split Master-Detail Workbench */}
      <div className="grid grid-cols-1 gap-4 xl:grid-cols-12">
        {/* Left Claims Table */}
        <div className="surface-card overflow-hidden rounded-2xl xl:col-span-7">
          <div className="border-b border-[var(--border-subtle)] px-4 py-3">
            <h3 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              Submitted Claims Ledger
            </h3>
          </div>
          <div className="overflow-x-auto">
            <table className="w-full text-left text-xs">
              <thead>
                <tr className="border-b border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/60 text-[10px] uppercase tracking-wider text-[var(--text-muted)]">
                  <th className="px-4 py-2.5">Claim Ref</th>
                  <th className="px-3 py-2.5">Claimant</th>
                  <th className="px-3 py-2.5">Period</th>
                  <th className="px-3 py-2.5 text-right">Net Payable</th>
                  <th className="px-3 py-2.5">Tally Check</th>
                  <th className="px-3 py-2.5">Status</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--border-subtle)]">
                {claims.map((c) => {
                  const isSel = selected?.claim.id === c.id;
                  const isMatch = c.tally_status === "VERIFIED_MATCH";
                  return (
                    <tr
                      key={c.id}
                      onClick={() => void getExpenseClaimDetail(c.id).then(setSelected)}
                      className={`cursor-pointer transition-colors ${
                        isSel ? "bg-sky-500/12" : "hover:bg-[var(--bg-surface-elevated)]/50"
                      }`}
                    >
                      <td className="px-4 py-3 font-mono font-semibold text-sky-400">{c.claim_no}</td>
                      <td className="px-3 py-3 text-[var(--text-primary)]">{c.claimant_name}</td>
                      <td className="px-3 py-3 font-mono text-[var(--text-muted)]">{c.claim_period}</td>
                      <td className="px-3 py-3 text-right font-mono-num font-semibold text-[var(--text-primary)]">
                        {formatRM(c.computed_net_sen)}
                      </td>
                      <td className="px-3 py-3">
                        <span
                          className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                            isMatch
                              ? "bg-emerald-500/15 text-emerald-400"
                              : "bg-amber-500/15 text-amber-400"
                          }`}
                        >
                          {isMatch ? (
                            <CheckCircle2 className="h-3 w-3" />
                          ) : (
                            <AlertTriangle className="h-3 w-3" />
                          )}
                          {isMatch ? "TALLY MATCH" : "MISMATCH"}
                        </span>
                      </td>
                      <td className="px-3 py-3">
                        <span className="rounded-full bg-[var(--bg-surface-elevated)] px-2 py-0.5 text-[10px] font-semibold text-[var(--text-secondary)]">
                          {c.status}
                        </span>
                      </td>
                    </tr>
                  );
                })}
                {claims.length === 0 && (
                  <tr>
                    <td colSpan={6} className="px-4 py-12 text-center text-xs text-[var(--text-muted)]">
                      <ReceiptText className="mx-auto mb-2 h-7 w-7 opacity-40" />
                      No expense claims submitted yet. Upload <code>claim_form.pdf</code> or create a new claim above.
                    </td>
                  </tr>
                )}
              </tbody>
            </table>
          </div>
        </div>

        {/* Option B Right-Hand Live PDF Auto-Tally Inspector */}
        <aside className="surface-card flex flex-col rounded-2xl p-4 xl:col-span-5">
          {!selected ? (
            <div className="flex h-full min-h-[280px] flex-col items-center justify-center text-center text-xs text-[var(--text-muted)]">
              <FileText className="mb-2 h-8 w-8 opacity-40" />
              Select a claim row to inspect its PDF auto-tally breakdown &amp; approve reimbursement.
            </div>
          ) : (
            <div className="space-y-3 text-xs">
              <div className="flex items-start justify-between gap-2 border-b border-[var(--border-subtle)] pb-3">
                <div>
                  <span className="font-mono text-[11px] font-semibold text-sky-400">
                    {selected.claim.claim_no}
                  </span>
                  <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                    {selected.claim.claimant_name}
                  </h3>
                  <p className="text-[11px] text-[var(--text-muted)]">
                    Period: {selected.claim.claim_period} • Submitted: {selected.claim.submission_date}
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => void handleDelete(selected.claim.id)}
                  className="rounded-lg p-1.5 text-[var(--text-muted)] hover:bg-rose-500/15 hover:text-rose-400"
                  title="Delete claim"
                >
                  <Trash2 className="h-4 w-4" />
                </button>
              </div>

              {/* Tally Banner */}
              <div
                className={`rounded-xl border p-3 ${
                  selected.claim.tally_status === "VERIFIED_MATCH"
                    ? "border-emerald-500/35 bg-emerald-500/10 text-emerald-300"
                    : "border-amber-500/35 bg-amber-500/10 text-amber-300"
                }`}
              >
                <div className="flex items-center gap-1.5 font-semibold">
                  {selected.claim.tally_status === "VERIFIED_MATCH" ? (
                    <CheckCircle2 className="h-4 w-4" />
                  ) : (
                    <AlertTriangle className="h-4 w-4" />
                  )}
                  {selected.claim.tally_status === "VERIFIED_MATCH"
                    ? "Deterministic Tally Match Verified"
                    : `Math Mismatch Detected (Diff: ${formatRM(selected.claim.tally_diff_sen)})`}
                </div>
                {selected.claim.tally_notes && (
                  <p className="mt-1 text-[11px] opacity-90">{selected.claim.tally_notes}</p>
                )}
              </div>

              {/* Category Breakdown */}
              <div className="space-y-1.5 rounded-xl bg-[var(--bg-surface-elevated)]/70 p-3 font-mono-num">
                <div className="flex justify-between">
                  <span className="text-[var(--text-muted)]">1. Travel &amp; Mileage</span>
                  <span>{formatRM(selected.claim.travel_sen)}</span>
                </div>
                <div className="flex justify-between">
                  <span className="text-[var(--text-muted)]">2. Subsistence &amp; Lodging</span>
                  <span>{formatRM(selected.claim.subsistence_lodging_sen)}</span>
                </div>
                <div className="flex justify-between">
                  <span className="text-[var(--text-muted)]">3. Client Entertainment</span>
                  <span>{formatRM(selected.claim.entertainment_sen)}</span>
                </div>
                <div className="flex justify-between">
                  <span className="text-[var(--text-muted)]">4. Misc &amp; Stock Purchases</span>
                  <span>{formatRM(selected.claim.misc_stock_sen)}</span>
                </div>
                <div className="flex justify-between border-t border-[var(--border-subtle)] pt-1.5">
                  <span className="text-[var(--text-muted)]">Less: Cash Advance</span>
                  <span className="text-rose-400">-{formatRM(selected.claim.advance_deduction_sen)}</span>
                </div>
                <div className="flex justify-between border-t border-[var(--border-subtle)] pt-1.5 text-sm font-bold text-[var(--text-primary)]">
                  <span>Computed Net Payable</span>
                  <span className="text-emerald-400">{formatRM(selected.claim.computed_net_sen)}</span>
                </div>
                {selected.claim.stated_net_sen !== selected.claim.computed_net_sen && (
                  <div className="flex justify-between text-[11px] text-amber-400">
                    <span>Form Stated Total</span>
                    <span>{formatRM(selected.claim.stated_net_sen)}</span>
                  </div>
                )}
              </div>

              {selected.claim.xlsx_path && (
                <button
                  type="button"
                  onClick={() => onOpenInGridCraft(selected.claim.xlsx_path!)}
                  className="inline-flex w-full items-center justify-center gap-1.5 rounded-xl border border-indigo-500/35 bg-indigo-500/10 py-2 text-xs font-semibold text-indigo-400 hover:bg-indigo-500/20"
                >
                  <FileSpreadsheet className="h-3.5 w-3.5" />
                  Edit {selected.claim.claim_no} in Studio
                </button>
              )}

              {selected.claim.source_pdf_path && (
                <button
                  type="button"
                  onClick={() => void openWorkspaceFile(selected.claim.source_pdf_path!)}
                  className="inline-flex w-full items-center justify-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] py-2 text-xs font-semibold text-sky-400 hover:border-sky-500/40"
                >
                  <ExternalLink className="h-3.5 w-3.5" />
                  Open Archived claim_form.pdf
                </button>
              )}

              {/* Approve & Reimburse Panel */}
              {!selected.claim.cashflow_synced ? (
                <div className="space-y-2 rounded-xl border border-[var(--border-subtle)] p-3">
                  <p className="text-[11px] font-semibold text-[var(--text-primary)]">
                    Approve &amp; Post to Cashflow / LHDN TCC
                  </p>
                  <div className="grid grid-cols-2 gap-2">
                    <input
                      value={approverName}
                      onChange={(e) => setApproverName(e.target.value)}
                      placeholder="Approved By"
                      className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-xs"
                    />
                    <input
                      value={bankRef}
                      onChange={(e) => setBankRef(e.target.value)}
                      placeholder="Bank Ref (optional)"
                      className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-xs"
                    />
                  </div>
                  <button
                    type="button"
                    disabled={approving}
                    onClick={() => void handleApprove()}
                    className="inline-flex w-full items-center justify-center gap-1.5 rounded-xl bg-emerald-600 py-2 text-xs font-semibold text-white hover:bg-emerald-500 disabled:opacity-50"
                  >
                    {approving ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <CheckCircle2 className="h-3.5 w-3.5" />}
                    Approve &amp; Record Reimbursement
                  </button>
                </div>
              ) : (
                <div className="rounded-xl bg-emerald-500/10 px-3 py-2 text-[11px] font-medium text-emerald-400">
                  Synced to Cashflow &amp; LHDN TCC • Approved by {selected.claim.approved_by}
                </div>
              )}
            </div>
          )}
        </aside>
      </div>

      {/* New Manual Claim Modal */}
      {showNewModal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm">
          <div className="surface-card w-full max-w-lg rounded-2xl p-5">
            <div className="flex items-center justify-between">
              <h3 className="text-sm font-semibold text-[var(--text-primary)]">New Expense Claim</h3>
              <button type="button" onClick={() => setShowNewModal(false)}>
                <X className="h-4 w-4 text-[var(--text-muted)]" />
              </button>
            </div>
            <div className="mt-3 grid grid-cols-2 gap-3 text-xs">
              <div>
                <label className="mb-1 block text-[var(--text-muted)]">Claimant Name *</label>
                <input
                  value={claimantName}
                  onChange={(e) => setClaimantName(e.target.value)}
                  className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5"
                />
              </div>
              <div>
                <label className="mb-1 block text-[var(--text-muted)]">Department</label>
                <input
                  value={department}
                  onChange={(e) => setDepartment(e.target.value)}
                  className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5"
                />
              </div>
              <div>
                <label className="mb-1 block text-[var(--text-muted)]">Claim Period</label>
                <input
                  value={claimPeriod}
                  onChange={(e) => setClaimPeriod(e.target.value)}
                  placeholder="2026-12"
                  className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5"
                />
              </div>
              <div>
                <label className="mb-1 block text-[var(--text-muted)]">Cash Advance (RM)</label>
                <input
                  type="number"
                  step="0.01"
                  value={advanceRm}
                  onChange={(e) => setAdvanceRm(e.target.value)}
                  className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5"
                />
              </div>
              <div>
                <label className="mb-1 block text-[var(--text-muted)]">Category</label>
                <select
                  value={draftCategory}
                  onChange={(e) => setDraftCategory(e.target.value)}
                  className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5"
                >
                  {CLAIM_CATEGORIES.map((c) => (
                    <option key={c.id} value={c.id}>{c.label}</option>
                  ))}
                </select>
              </div>
              <div>
                <label className="mb-1 block text-[var(--text-muted)]">Purpose *</label>
                <input
                  value={draftPurpose}
                  onChange={(e) => setDraftPurpose(e.target.value)}
                  placeholder="Client site visit / stock buy"
                  className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5"
                />
              </div>

              {draftCategory === "TRAVEL" ? (
                <>
                  <div>
                    <label className="mb-1 block text-[var(--text-muted)]">
                      Mileage Rate (RM/km)
                    </label>
                    <input
                      type="number"
                      step="0.05"
                      min="0"
                      value={draftMileageRate}
                      onChange={(e) => setDraftMileageRate(e.target.value)}
                      placeholder="0.60"
                      className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5"
                    />
                    {hasSubSenRounding && (
                      <p className="mt-1 text-[10px] text-amber-400">
                        Stored as RM {effectiveRateRm.toFixed(2)}/km (rounded to nearest sen)
                      </p>
                    )}
                  </div>
                  <div>
                    <label className="mb-1 block text-[var(--text-muted)]">
                      Distance (km @ RM {effectiveRateRm.toFixed(2)})
                    </label>
                    <input
                      type="number"
                      step="0.1"
                      min="0"
                      value={draftKm}
                      onChange={(e) => setDraftKm(e.target.value)}
                      className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5"
                    />
                  </div>
                  <div className="col-span-2 grid grid-cols-2 gap-3">
                    <div>
                      <label className="mb-1 block text-[var(--text-muted)]">Trips (1/2)</label>
                      <select
                        value={draftTrips}
                        onChange={(e) => setDraftTrips(e.target.value)}
                        className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2 py-1.5"
                      >
                        <option value="1">1-Way</option>
                        <option value="2">2-Way</option>
                      </select>
                    </div>
                    <div>
                      <label className="mb-1 block text-[var(--text-muted)]">Toll (RM)</label>
                      <input
                        type="number"
                        step="0.01"
                        min="0"
                        value={draftTollRm}
                        onChange={(e) => setDraftTollRm(e.target.value)}
                        className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2 py-1.5"
                      />
                    </div>
                  </div>
                </>
              ) : (
                <div>
                  <label className="mb-1 block text-[var(--text-muted)]">Amount (RM)</label>
                  <input
                    type="number"
                    step="0.01"
                    min="0"
                    value={draftAmountRm}
                    onChange={(e) => setDraftAmountRm(e.target.value)}
                    className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5"
                  />
                </div>
              )}

              {draftCategory === "MISC_STOCK" && (
                <div className="grid grid-cols-2 gap-2">
                  <div>
                    <label className="mb-1 block text-[var(--text-muted)]">Restock Item</label>
                    <select
                      value={draftInvId}
                      onChange={(e) => setDraftInvId(e.target.value)}
                      className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2 py-1.5"
                    >
                      <option value="">None</option>
                      {inventoryItems.map((it) => (
                        <option key={it.id} value={it.id}>{it.sku} — {it.name}</option>
                      ))}
                    </select>
                  </div>
                  <div>
                    <label className="mb-1 block text-[var(--text-muted)]">Qty</label>
                    <input
                      type="number"
                      step="1"
                      value={draftRestockQty}
                      onChange={(e) => setDraftRestockQty(e.target.value)}
                      className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2 py-1.5"
                    />
                  </div>
                </div>
              )}
            </div>

            {/* Live Mileage & Net Payable Preview */}
            <div className="mt-3 space-y-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/70 px-3 py-2 font-mono-num text-[11px]">
              {draftCategory === "TRAVEL" && (
                <div className="flex justify-between text-[var(--text-muted)]">
                  <span>
                    Mileage ({liveKm} km × {liveTrips} × RM {effectiveRateRm.toFixed(2)})
                  </span>
                  <span>{formatRM(liveMileageSen)}</span>
                </div>
              )}
              {draftCategory === "TRAVEL" && liveTollSen > 0 && (
                <div className="flex justify-between text-[var(--text-muted)]">
                  <span>Toll</span>
                  <span>{formatRM(liveTollSen)}</span>
                </div>
              )}
              {liveAdvanceSen > 0 && (
                <div className="flex justify-between text-rose-400">
                  <span>Less: Cash Advance</span>
                  <span>-{formatRM(liveAdvanceSen)}</span>
                </div>
              )}
              <div className="flex justify-between border-t border-[var(--border-subtle)] pt-1 text-xs font-bold text-[var(--text-primary)]">
                <span>Net Payable</span>
                <span className="text-emerald-400">{formatRM(liveNetSen)}</span>
              </div>
            </div>
            <div className="mt-4 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setShowNewModal(false)}
                className="rounded-lg border border-[var(--border-subtle)] px-3 py-1.5 text-xs text-[var(--text-secondary)]"
              >
                Cancel
              </button>
              <button
                type="button"
                onClick={() => void handleCreateManual()}
                className="rounded-lg bg-sky-500 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-sky-400"
              >
                Save Claim
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
