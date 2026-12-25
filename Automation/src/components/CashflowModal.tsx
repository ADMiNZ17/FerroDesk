import React, { useEffect, useState } from "react";
import { Loader2, Paperclip, Save, Wallet, X, Zap } from "lucide-react";
import {
  createCashflowEntry,
  readFileAsBase64,
  suggestCashflowCategory,
} from "../lib/tauri";
import type {
  CashflowEntryRecord,
  ContactRecord,
  TaxCategoryRecord,
} from "../types/app";

interface CashflowModalProps {
  open: boolean;
  onClose: () => void;
  taxCategories: TaxCategoryRecord[];
  contacts: ContactRecord[];
  onSaved: (entry: CashflowEntryRecord) => void;
}

function todayIso(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

export const CashflowModal: React.FC<CashflowModalProps> = ({
  open,
  onClose,
  taxCategories,
  contacts,
  onSaved,
}) => {
  const [flowType, setFlowType] = useState<"INFLOW" | "OUTFLOW">("OUTFLOW");
  const [entryDate, setEntryDate] = useState(todayIso());
  const [categoryCode, setCategoryCode] = useState("EXP_COGS");
  const [description, setDescription] = useState("");
  const [amountRm, setAmountRm] = useState("");
  const [paymentMethod, setPaymentMethod] = useState("BANK_TRANSFER");
  const [bankRef, setBankRef] = useState("");
  const [contactId, setContactId] = useState("");
  const [notes, setNotes] = useState("");
  const [receiptFile, setReceiptFile] = useState<File | null>(null);
  const [npuBusy, setNpuBusy] = useState(false);
  const [npuHint, setNpuHint] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  const availableCats = taxCategories.filter((c) => c.flow_type === flowType);

  useEffect(() => {
    if (!open) return;
    setFlowType("OUTFLOW");
    setEntryDate(todayIso());
    setCategoryCode("EXP_COGS");
    setDescription("");
    setAmountRm("");
    setPaymentMethod("BANK_TRANSFER");
    setBankRef("");
    setContactId("");
    setNotes("");
    setReceiptFile(null);
    setNpuHint(null);
    setErr(null);
  }, [open]);

  if (!open) return null;

  const handleAutoCategorize = async () => {
    if (!description.trim() || npuBusy) return;
    setNpuBusy(true);
    setNpuHint(null);
    setErr(null);
    try {
      const sug = await suggestCashflowCategory(description.trim());
      setFlowType(sug.flow_type);
      setCategoryCode(sug.code);
      const pct = Math.round(sug.confidence * 100);
      const tag = sug.provider.includes("VitisAI") ? "NPU" : "ONNX CPU";
      setNpuHint(`Suggested ${sug.code} (${pct}% • ${sug.latency_ms.toFixed(1)} ms • ${tag})`);
    } catch (error) {
      setErr(error instanceof Error ? error.message : String(error));
    } finally {
      setNpuBusy(false);
    }
  };

  const switchFlow = (ft: "INFLOW" | "OUTFLOW") => {
    setFlowType(ft);
    const first = taxCategories.find((c) => c.flow_type === ft);
    if (first) setCategoryCode(first.code);
  };

  const selectedCat = taxCategories.find((c) => c.code === categoryCode);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const num = Number.parseFloat(amountRm);
    if (!description.trim() || !Number.isFinite(num) || num <= 0) {
      setErr("Enter a description and valid amount > RM 0.00.");
      return;
    }
    setSaving(true);
    setErr(null);
    try {
      let receipt_base64: string | null = null;
      let receipt_filename: string | null = null;
      if (receiptFile) {
        receipt_filename = receiptFile.name;
        receipt_base64 = await readFileAsBase64(receiptFile);
      }
      const saved = await createCashflowEntry({
        entry_date: entryDate,
        flow_type: flowType,
        tax_category_code: categoryCode,
        contact_id: contactId ? Number.parseInt(contactId, 10) : null,
        description: description.trim(),
        amount_sen: Math.round(num * 100),
        payment_method: paymentMethod,
        bank_reference: bankRef.trim() || null,
        receipt_filename,
        receipt_base64,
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
        aria-label="Close cashflow modal"
        onClick={onClose}
        className="fixed inset-0 bg-black/55 backdrop-blur-[2px]"
      />
      <form
        onSubmit={(e) => void handleSubmit(e)}
        className="surface-card relative z-10 flex max-h-[90vh] w-full max-w-lg flex-col overflow-hidden rounded-2xl shadow-2xl"
      >
        <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-5 py-4">
          <div className="flex items-center gap-2.5">
            <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-emerald-500/15 text-emerald-500">
              <Wallet className="h-4 w-4" />
            </div>
            <div>
              <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                Record Cashflow Entry
              </h3>
              <p className="text-[11px] text-[var(--text-muted)]">
                Mapped to Malaysia LHDN Form B & 7-year receipt archive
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

          <div className="grid grid-cols-2 gap-2">
            <button
              type="button"
              onClick={() => switchFlow("INFLOW")}
              className={`rounded-xl border px-3 py-2 font-semibold transition-colors ${
                flowType === "INFLOW"
                  ? "border-emerald-500 bg-emerald-500/15 text-emerald-500"
                  : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] text-[var(--text-secondary)]"
              }`}
            >
              + Inflow (Income)
            </button>
            <button
              type="button"
              onClick={() => switchFlow("OUTFLOW")}
              className={`rounded-xl border px-3 py-2 font-semibold transition-colors ${
                flowType === "OUTFLOW"
                  ? "border-rose-500 bg-rose-500/15 text-rose-400"
                  : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] text-[var(--text-secondary)]"
              }`}
            >
              − Outflow (Expense)
            </button>
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                Entry Date
              </label>
              <input
                type="date"
                value={entryDate}
                onChange={(e) => setEntryDate(e.target.value)}
                className="font-mono-num w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
              />
            </div>
            <div>
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                Amount (RM) *
              </label>
              <input
                type="number"
                step="0.01"
                min="0.01"
                required
                value={amountRm}
                onChange={(e) => setAmountRm(e.target.value)}
                placeholder="0.00"
                className="font-mono-num w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-right font-semibold text-[var(--text-primary)] outline-none focus:border-sky-500"
              />
            </div>
          </div>

          <div>
            <div className="mb-1 flex items-center justify-between">
              <label className="font-medium text-[var(--text-secondary)]">
                LHDN Form B Category
              </label>
              {selectedCat && (
                <span
                  className={`rounded px-1.5 py-0.5 text-[10px] font-semibold ${
                    selectedCat.is_tax_allowable
                      ? "bg-sky-500/15 text-sky-400"
                      : "bg-amber-500/15 text-amber-400"
                  }`}
                >
                  {selectedCat.is_tax_allowable ? "Allowable (Sec. 33)" : "Non-Allowable / CapEx"}
                </span>
              )}
            </div>
            <select
              value={categoryCode}
              onChange={(e) => setCategoryCode(e.target.value)}
              className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
            >
              {availableCats.map((cat) => (
                <option key={cat.code} value={cat.code}>
                  {cat.name} ({cat.form_b_section})
                </option>
              ))}
            </select>
          </div>

          <div>
            <div className="mb-1 flex items-center justify-between gap-2">
              <label className="font-medium text-[var(--text-secondary)]">
                Description *
              </label>
              <button
                type="button"
                disabled={npuBusy || !description.trim()}
                onClick={() => void handleAutoCategorize()}
                className="inline-flex items-center gap-1 rounded-lg border border-emerald-500/40 bg-emerald-500/12 px-2 py-0.5 text-[10px] font-semibold text-emerald-400 transition-colors hover:bg-emerald-500/20 disabled:opacity-40"
                title="Classify LHDN Form B category using lightweight multilingual-e5-small ONNX / XDNA 1 NPU"
              >
                {npuBusy ? (
                  <Loader2 className="h-3 w-3 animate-spin" />
                ) : (
                  <Zap className="h-3 w-3" />
                )}
                NPU Auto-Category
              </button>
            </div>
            <input
              type="text"
              required
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder="e.g. Shell petrol Shah Alam / Shopee ASUS battery"
              className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
            />
            {npuHint && (
              <p className="mt-1 font-mono-num text-[10px] font-medium text-emerald-400">
                {npuHint}
              </p>
            )}
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                Payment Method
              </label>
              <select
                value={paymentMethod}
                onChange={(e) => setPaymentMethod(e.target.value)}
                className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
              >
                <option value="BANK_TRANSFER">Bank Transfer</option>
                <option value="DUITNOW_QR">DuitNow QR</option>
                <option value="FPX">FPX</option>
                <option value="CASH">Cash</option>
                <option value="CARD">Card</option>
                <option value="CHEQUE">Cheque</option>
              </select>
            </div>
            <div>
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                Bank / Receipt Ref
              </label>
              <input
                type="text"
                value={bankRef}
                onChange={(e) => setBankRef(e.target.value)}
                placeholder="Ref No."
                className="font-mono-num w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
              />
            </div>
          </div>

          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div>
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                Contact (Optional)
              </label>
              <select
                value={contactId}
                onChange={(e) => setContactId(e.target.value)}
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
                Receipt / Slip (7-Year Archive)
              </label>
              <label className="flex cursor-pointer items-center gap-2 rounded-lg border border-dashed border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-secondary)] hover:border-sky-500">
                <Paperclip className="h-3.5 w-3.5 shrink-0 text-sky-400" />
                <span className="truncate">
                  {receiptFile ? receiptFile.name : "Attach PDF / PNG / JPG"}
                </span>
                <input
                  type="file"
                  accept=".pdf,.png,.jpg,.jpeg,.webp"
                  className="hidden"
                  onChange={(e) => setReceiptFile(e.target.files?.[0] ?? null)}
                />
              </label>
            </div>
          </div>

          <div>
            <label className="mb-1 block font-medium text-[var(--text-secondary)]">
              Notes
            </label>
            <input
              type="text"
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              placeholder="Optional audit note"
              className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
            />
          </div>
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
            className="inline-flex items-center gap-1.5 rounded-xl bg-emerald-600 px-4 py-2 text-xs font-semibold text-white hover:bg-emerald-500 disabled:opacity-50"
          >
            <Save className="h-3.5 w-3.5" />
            {saving ? "Saving..." : "Record Entry"}
          </button>
        </div>
      </form>
    </div>
  );
};
