import React, { useEffect, useState } from "react";
import { Archive, HardDrive, Paperclip, Save, X } from "lucide-react";
import {
  createFixedAsset,
  disposeFixedAsset,
  formatRM,
  readFileAsBase64,
} from "../lib/tauri";
import type {
  ContactRecord,
  DocumentSummary,
  FixedAssetRecord,
} from "../types/app";

function todayIso(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

interface AssetPurchaseModalProps {
  open: boolean;
  onClose: () => void;
  contacts: ContactRecord[];
  localOrders: DocumentSummary[];
  onSaved: (asset: FixedAssetRecord) => void;
}

export const AssetPurchaseModal: React.FC<AssetPurchaseModalProps> = ({
  open,
  onClose,
  contacts,
  localOrders,
  onSaved,
}) => {
  const [name, setName] = useState("");
  const [assetClass, setAssetClass] = useState("ICT_COMPUTER");
  const [purchaseDate, setPurchaseDate] = useState(todayIso());
  const [costRm, setCostRm] = useState("");
  const [supplierId, setSupplierId] = useState("");
  const [loId, setLoId] = useState("");
  const [serialNo, setSerialNo] = useState("");
  const [location, setLocation] = useState("Main Office");
  const [receiptFile, setReceiptFile] = useState<File | null>(null);
  const [recordCapex, setRecordCapex] = useState(true);
  const [notes, setNotes] = useState("");
  const [saving, setSaving] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setName("");
    setAssetClass("ICT_COMPUTER");
    setPurchaseDate(todayIso());
    setCostRm("");
    setSupplierId("");
    setLoId("");
    setSerialNo("");
    setLocation("Main Office");
    setReceiptFile(null);
    setRecordCapex(true);
    setNotes("");
    setErr(null);
  }, [open]);

  if (!open) return null;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const costNum = Number.parseFloat(costRm);
    if (!name.trim() || !Number.isFinite(costNum) || costNum <= 0) {
      setErr("Asset name and purchase cost > RM 0.00 are required.");
      return;
    }
    setSaving(true);
    setErr(null);
    try {
      let receipt_filename: string | null = null;
      let receipt_base64: string | null = null;
      if (receiptFile) {
        receipt_filename = receiptFile.name;
        receipt_base64 = await readFileAsBase64(receiptFile);
      }
      const saved = await createFixedAsset({
        asset_name: name.trim(),
        asset_class: assetClass,
        purchase_date: purchaseDate,
        purchase_cost_sen: Math.round(costNum * 100),
        supplier_id: supplierId ? Number.parseInt(supplierId, 10) : null,
        lo_document_id: loId ? Number.parseInt(loId, 10) : null,
        serial_no: serialNo.trim() || null,
        location: location.trim() || null,
        receipt_filename,
        receipt_base64,
        record_capex_cashflow: recordCapex,
        notes: notes.trim() || null,
      });
      onSaved(saved);
      onClose();
    } catch (error) {
      setErr(error instanceof Error ? error.message : String(error));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-4">
      <button
        type="button"
        aria-label="Close purchase modal"
        onClick={onClose}
        className="fixed inset-0 bg-black/55 backdrop-blur-[2px]"
      />
      <form
        onSubmit={(e) => void handleSubmit(e)}
        className="surface-card relative z-10 flex max-h-[90vh] w-full max-w-lg flex-col overflow-hidden rounded-2xl shadow-2xl"
      >
        <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-5 py-4">
          <div className="flex items-center gap-2.5">
            <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-indigo-500/15 text-indigo-400">
              <HardDrive className="h-4 w-4" />
            </div>
            <div>
              <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                Record Asset Purchase (Schedule 3 CA)
              </h3>
              <p className="text-[11px] text-[var(--text-muted)]">
                Automatically calculates Malaysia IA / AA & Residual Expenditure
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1.5 text-[var(--text-muted)] hover:bg-[var(--bg-surface-elevated)]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="scroll-region-y space-y-4 p-5 text-xs">
          {err && (
            <div className="rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-2 text-rose-500">
              {err}
            </div>
          )}

          <div>
            <label className="mb-1 block font-medium text-[var(--text-secondary)]">
              Asset Name *
            </label>
            <input
              type="text"
              required
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="e.g. Soldering Rework Station / Lenovo Workstation"
              className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
            />
          </div>

          <div>
            <label className="mb-1 block font-medium text-[var(--text-secondary)]">
              LHDN Schedule 3 Asset Class
            </label>
            <select
              value={assetClass}
              onChange={(e) => setAssetClass(e.target.value)}
              className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
            >
              <option value="ICT_COMPUTER">ICT / Computer Equipment (IA 20% + AA 40%)</option>
              <option value="GENERAL_PLANT">General Plant & Tools (IA 20% + AA 14%)</option>
              <option value="OFFICE_EQUIPMENT">Office Equipment & Furniture (IA 20% + AA 10%)</option>
              <option value="MOTOR_VEHICLE">Motor Vehicle (IA 20% + AA 20%)</option>
              <option value="SMALL_VALUE_ASSET">Small Value Asset ≤ RM 2,000 (100% Claim)</option>
            </select>
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                Purchase Date
              </label>
              <input
                type="date"
                value={purchaseDate}
                onChange={(e) => setPurchaseDate(e.target.value)}
                className="font-mono-num w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
              />
            </div>
            <div>
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                Cost (RM) *
              </label>
              <input
                type="number"
                step="0.01"
                min="0.01"
                required
                value={costRm}
                onChange={(e) => setCostRm(e.target.value)}
                placeholder="0.00"
                className="font-mono-num w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-right font-semibold text-[var(--text-primary)] outline-none focus:border-sky-500"
              />
            </div>
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                Supplier (Optional)
              </label>
              <select
                value={supplierId}
                onChange={(e) => setSupplierId(e.target.value)}
                className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
              >
                <option value="">— None —</option>
                {contacts.map((c) => (
                  <option key={c.id} value={String(c.id)}>
                    {c.name}
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                Linked Local Order
              </label>
              <select
                value={loId}
                onChange={(e) => setLoId(e.target.value)}
                className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
              >
                <option value="">— None —</option>
                {localOrders.map((lo) => (
                  <option key={lo.id} value={String(lo.id)}>
                    {lo.doc_no} ({formatRM(lo.total_sen)})
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                Serial No.
              </label>
              <input
                type="text"
                value={serialNo}
                onChange={(e) => setSerialNo(e.target.value)}
                placeholder="S/N"
                className="font-mono-num w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
              />
            </div>
            <div>
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                Location
              </label>
              <input
                type="text"
                value={location}
                onChange={(e) => setLocation(e.target.value)}
                className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
              />
            </div>
          </div>

          <label className="flex cursor-pointer items-center gap-2 rounded-lg border border-dashed border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-secondary)] hover:border-sky-500">
            <Paperclip className="h-3.5 w-3.5 shrink-0 text-sky-400" />
            <span className="truncate">
              {receiptFile ? receiptFile.name : "Attach Purchase Invoice / Receipt"}
            </span>
            <input
              type="file"
              accept=".pdf,.png,.jpg,.jpeg,.webp"
              className="hidden"
              onChange={(e) => setReceiptFile(e.target.files?.[0] ?? null)}
            />
          </label>

          <label className="flex cursor-pointer items-center gap-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2.5">
            <input
              type="checkbox"
              checked={recordCapex}
              onChange={(e) => setRecordCapex(e.target.checked)}
              className="h-4 w-4 rounded border-slate-400 text-sky-600"
            />
            <span className="text-xs font-medium text-[var(--text-primary)]">
              Record CapEx outflow (EXP_ASSET_CAPEX) in Cashflow Ledger
            </span>
          </label>
        </div>

        <div className="flex items-center justify-end gap-2.5 border-t border-[var(--border-subtle)] px-5 py-3.5">
          <button
            type="button"
            onClick={onClose}
            className="rounded-xl border border-[var(--border-subtle)] px-4 py-2 text-xs font-semibold text-[var(--text-secondary)] hover:bg-[var(--bg-surface-elevated)]"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={saving}
            className="inline-flex items-center gap-1.5 rounded-xl bg-indigo-600 px-4 py-2 text-xs font-semibold text-white hover:bg-indigo-500 disabled:opacity-50"
          >
            <Save className="h-3.5 w-3.5" />
            {saving ? "Saving..." : "Save Asset"}
          </button>
        </div>
      </form>
    </div>
  );
};

interface AssetDisposeModalProps {
  asset: FixedAssetRecord | null;
  onClose: () => void;
  onDisposed: (asset: FixedAssetRecord) => void;
}

export const AssetDisposeModal: React.FC<AssetDisposeModalProps> = ({
  asset,
  onClose,
  onDisposed,
}) => {
  const [disposalDate, setDisposalDate] = useState(todayIso());
  const [status, setStatus] = useState<"DISPOSED" | "WRITTEN_OFF">("DISPOSED");
  const [proceedsRm, setProceedsRm] = useState("0");
  const [reason, setReason] = useState("");
  const [recordCashflow, setRecordCashflow] = useState(true);
  const [saving, setSaving] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    if (!asset) return;
    setDisposalDate(todayIso());
    setStatus("DISPOSED");
    setProceedsRm("0");
    setReason("");
    setRecordCashflow(true);
    setErr(null);
  }, [asset]);

  if (!asset) return null;

  const proceedsSen =
    status === "WRITTEN_OFF"
      ? 0
      : Math.max(0, Math.round((Number.parseFloat(proceedsRm) || 0) * 100));
  const rawAdj = proceedsSen - asset.residual_exp_sen;
  const estAdj = rawAdj > 0 ? Math.min(rawAdj, asset.accumulated_ca_sen) : rawAdj;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    setErr(null);
    try {
      const updated = await disposeFixedAsset({
        asset_id: asset.id,
        disposal_date: disposalDate,
        disposal_status: status,
        disposal_proceeds_sen: proceedsSen,
        disposal_reason: reason.trim() || null,
        record_proceeds_cashflow: recordCashflow && proceedsSen > 0,
      });
      onDisposed(updated);
      onClose();
    } catch (error) {
      setErr(error instanceof Error ? error.message : String(error));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-4">
      <button
        type="button"
        aria-label="Close dispose modal"
        onClick={onClose}
        className="fixed inset-0 bg-black/55 backdrop-blur-[2px]"
      />
      <form
        onSubmit={(e) => void handleSubmit(e)}
        className="surface-card relative z-10 w-full max-w-md overflow-hidden rounded-2xl shadow-2xl"
      >
        <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-5 py-4">
          <div className="flex items-center gap-2.5">
            <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-amber-500/15 text-amber-400">
              <Archive className="h-4 w-4" />
            </div>
            <div>
              <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                Dispose / Write-Off Asset
              </h3>
              <p className="text-[11px] text-[var(--text-muted)]">
                {asset.asset_code} — {asset.asset_name}
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1.5 text-[var(--text-muted)] hover:bg-[var(--bg-surface-elevated)]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="space-y-4 p-5 text-xs">
          {err && (
            <div className="rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-2 text-rose-500">
              {err}
            </div>
          )}

          <div className="grid grid-cols-2 gap-2">
            <button
              type="button"
              onClick={() => setStatus("DISPOSED")}
              className={`rounded-xl border px-3 py-2 font-semibold ${
                status === "DISPOSED"
                  ? "border-amber-500 bg-amber-500/15 text-amber-400"
                  : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] text-[var(--text-secondary)]"
              }`}
            >
              Sold / Disposed
            </button>
            <button
              type="button"
              onClick={() => setStatus("WRITTEN_OFF")}
              className={`rounded-xl border px-3 py-2 font-semibold ${
                status === "WRITTEN_OFF"
                  ? "border-rose-500 bg-rose-500/15 text-rose-400"
                  : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] text-[var(--text-secondary)]"
              }`}
            >
              Scrapped / Written Off
            </button>
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                Disposal Date
              </label>
              <input
                type="date"
                value={disposalDate}
                onChange={(e) => setDisposalDate(e.target.value)}
                className="font-mono-num w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
              />
            </div>
            <div>
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                Sale Proceeds (RM)
              </label>
              <input
                type="number"
                step="0.01"
                min="0"
                disabled={status === "WRITTEN_OFF"}
                value={status === "WRITTEN_OFF" ? "0" : proceedsRm}
                onChange={(e) => setProceedsRm(e.target.value)}
                className="font-mono-num w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-right font-semibold text-[var(--text-primary)] outline-none focus:border-sky-500 disabled:opacity-50"
              />
            </div>
          </div>

          <div>
            <label className="mb-1 block font-medium text-[var(--text-secondary)]">
              Reason / Buyer Note
            </label>
            <input
              type="text"
              value={reason}
              onChange={(e) => setReason(e.target.value)}
              placeholder="e.g. Upgraded workstation / damaged beyond repair"
              className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
            />
          </div>

          <div className="surface-elevated space-y-1.5 rounded-xl p-3.5">
            <div className="flex justify-between text-[var(--text-secondary)]">
              <span>Residual Expenditure (TWDV)</span>
              <span className="font-mono-num font-semibold text-[var(--text-primary)]">
                {formatRM(asset.residual_exp_sen)}
              </span>
            </div>
            <div className="flex justify-between">
              <span className="text-[var(--text-secondary)]">
                {estAdj >= 0 ? "Est. Balancing Charge (+taxable)" : "Est. Balancing Allowance (-deductible)"}
              </span>
              <span
                className={`font-mono-num font-bold ${
                  estAdj >= 0 ? "text-amber-400" : "text-emerald-500"
                }`}
              >
                {estAdj >= 0 ? "+" : ""}
                {formatRM(estAdj)}
              </span>
            </div>
          </div>

          {status === "DISPOSED" && proceedsSen > 0 && (
            <label className="flex cursor-pointer items-center gap-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2">
              <input
                type="checkbox"
                checked={recordCashflow}
                onChange={(e) => setRecordCashflow(e.target.checked)}
                className="h-4 w-4 rounded border-slate-400 text-sky-600"
              />
              <span className="text-xs font-medium text-[var(--text-primary)]">
                Record proceeds inflow in Cashflow Ledger
              </span>
            </label>
          )}
        </div>

        <div className="flex items-center justify-end gap-2.5 border-t border-[var(--border-subtle)] px-5 py-3.5">
          <button
            type="button"
            onClick={onClose}
            className="rounded-xl border border-[var(--border-subtle)] px-4 py-2 text-xs font-semibold text-[var(--text-secondary)] hover:bg-[var(--bg-surface-elevated)]"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={saving}
            className="inline-flex items-center gap-1.5 rounded-xl bg-amber-600 px-4 py-2 text-xs font-semibold text-white hover:bg-amber-500 disabled:opacity-50"
          >
            <Archive className="h-3.5 w-3.5" />
            {saving ? "Processing..." : "Confirm Disposal"}
          </button>
        </div>
      </form>
    </div>
  );
};
