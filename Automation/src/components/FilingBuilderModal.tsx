import React, { useEffect, useRef, useState } from "react";
import {
  AlertCircle,
  Boxes,
  CheckCircle2,
  CheckSquare,
  FileSpreadsheet,
  Plus,
  Square,
  Trash2,
  UserPlus,
  X,
} from "lucide-react";
import {
  checkDocNoAvailability,
  createContact,
  createFiling,
  formatRM,
  getNextDocNo,
  listInventoryItems,
} from "../lib/tauri";
import type {
  ContactRecord,
  DocNoAvailability,
  DocType,
  DocumentDetail,
  DocumentSummary,
  InventoryItemRecord,
} from "../types/app";

interface FilingBuilderModalProps {
  open: boolean;
  onClose: () => void;
  initialDocType: DocType;
  convertFrom?: DocumentDetail | null;
  contacts: ContactRecord[];
  onCreated: (doc: DocumentSummary) => void;
  onContactAdded: (contact: ContactRecord) => void;
}

interface EditableItem {
  key: number;
  is_checked: boolean;
  qty: string;
  description: string;
  unit_price_rm: string;
  inventory_item_id?: number | null;
  serial_no?: string | null;
}

const DOC_TYPE_OPTIONS: { id: DocType; label: string; offsetDays: number; partyLabel: string; statuses: string[] }[] = [
  { id: "QT", label: "Quotation", offsetDays: 30, partyLabel: "Client (Bill To)", statuses: ["Draft", "Sent", "Approved", "Rejected", "Expired"] },
  { id: "INV", label: "Invoice", offsetDays: 30, partyLabel: "Client (Bill To)", statuses: ["Draft", "Sent", "Unpaid", "Paid", "Overdue"] },
  { id: "LO", label: "Local Order", offsetDays: 14, partyLabel: "Supplier (To)", statuses: ["Draft", "Issued", "Delivered", "Completed", "Cancelled"] },
  { id: "SO_ITEMIZED", label: "SO Itemized", offsetDays: 7, partyLabel: "Client (Bill To)", statuses: ["Draft", "Scheduled", "In Progress", "Completed", "Cancelled"] },
  { id: "SO_PACKAGE", label: "SO Package", offsetDays: 7, partyLabel: "Client (Bill To)", statuses: ["Draft", "Scheduled", "In Progress", "Completed", "Cancelled"] },
];

function todayIso(): string {
  const d = new Date();
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

function addDaysIso(baseIso: string, days: number): string {
  const parts = baseIso.split("-").map(Number);
  if (parts.length !== 3) return baseIso;
  const d = new Date(parts[0], parts[1] - 1, parts[2]);
  d.setDate(d.getDate() + days);
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

function rmToSen(val: string): number {
  const num = Number.parseFloat(val);
  if (!Number.isFinite(num) || num < 0) return 0;
  return Math.round(num * 100);
}

let rowKeySeq = 1;

export const FilingBuilderModal: React.FC<FilingBuilderModalProps> = ({
  open,
  onClose,
  initialDocType,
  convertFrom,
  contacts,
  onCreated,
  onContactAdded,
}) => {
  const [docType, setDocType] = useState<DocType>(initialDocType);
  const [docNo, setDocNo] = useState("");
  const [issueDate, setIssueDate] = useState(todayIso());
  const [dueDate, setDueDate] = useState(addDaysIso(todayIso(), 30));
  const [referenceNo, setReferenceNo] = useState("");
  const [projectSummary, setProjectSummary] = useState("");
  const [status, setStatus] = useState("Draft");
  const [notes, setNotes] = useState("");

  const [selectedContactId, setSelectedContactId] = useState<string>("");
  const [showAllContacts, setShowAllContacts] = useState(false);
  const [partyName, setPartyName] = useState("");
  const [partyOrg, setPartyOrg] = useState("");
  const [partyPhone, setPartyPhone] = useState("");
  const [quickAddMode, setQuickAddMode] = useState(false);
  const [warehouseItems, setWarehouseItems] = useState<InventoryItemRecord[]>([]);
  const [warehousePickerOpen, setWarehousePickerOpen] = useState(false);

  useEffect(() => {
    if (open) {
      void listInventoryItems().then(setWarehouseItems).catch(() => {});
    }
  }, [open]);

  const addFromWarehouse = (it: InventoryItemRecord) => {
    if (items.length >= 12) return;
    const priceSen = docType === "LO" ? it.cost_price_sen : it.sell_price_sen;
    const nextKey = rowKeySeq++;
    const label = it.is_batch_tracked && it.batch_number
      ? `${it.name} [${it.sku} • Batch ${it.batch_number}]`
      : `${it.name} [${it.sku}]`;
    setItems((prev) => [
      ...prev.filter((row, idx) => !(prev.length === 1 && idx === 0 && !row.description.trim())),
      {
        key: nextKey,
        is_checked: false,
        qty: "1",
        description: label,
        unit_price_rm: (priceSen / 100).toFixed(2),
        inventory_item_id: it.id,
        serial_no: null,
      },
    ]);
    setWarehousePickerOpen(false);
  };

  const [items, setItems] = useState<EditableItem[]>([
    { key: rowKeySeq++, is_checked: false, qty: "1", description: "", unit_price_rm: "" },
  ]);
  const [packageFeeRm, setPackageFeeRm] = useState("0");
  const [discountRm, setDiscountRm] = useState("0");
  const [exportPdf, setExportPdf] = useState(false);

  const [submitting, setSubmitting] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [docNoStatus, setDocNoStatus] = useState<DocNoAvailability | null>(null);

  const descInputRefs = useRef<Map<number, HTMLInputElement>>(new Map());
  const pendingFocusKeyRef = useRef<number | null>(null);

  const meta = DOC_TYPE_OPTIONS.find((o) => o.id === docType) ?? DOC_TYPE_OPTIONS[0];
  const isSo = docType === "SO_ITEMIZED" || docType === "SO_PACKAGE";
  const isPackage = docType === "SO_PACKAGE";

  useEffect(() => {
    if (!open) return;
    const t = initialDocType;
    setDocType(t);
    const tMeta = DOC_TYPE_OPTIONS.find((o) => o.id === t) ?? DOC_TYPE_OPTIONS[0];
    const today = todayIso();
    setIssueDate(today);
    setDueDate(addDaysIso(today, tMeta.offsetDays));
    setStatus(t === "INV" ? "Unpaid" : "Draft");
    setExportPdf(false);
    setQuickAddMode(false);
    setShowAllContacts(false);
    setErr(null);

    void getNextDocNo(t, convertFrom?.document.doc_no).then(setDocNo).catch(() => {});

    if (convertFrom) {
      setReferenceNo(convertFrom.document.doc_no);
      setProjectSummary(convertFrom.document.project_summary ?? "");
      setNotes(`Converted from ${convertFrom.document.doc_no}`);
      setDiscountRm((convertFrom.document.discount_sen / 100).toFixed(2));
      const matched = contacts.find((c) => c.id === convertFrom.contact_id);
      if (matched) {
        setSelectedContactId(String(matched.id));
        setPartyName(matched.name);
        setPartyOrg(matched.organization_branch ?? "");
        setPartyPhone(matched.phone ?? "");
      } else {
        setSelectedContactId("");
        setPartyName(convertFrom.document.contact_name ?? "");
        setPartyOrg("");
        setPartyPhone("");
      }
      if (convertFrom.items.length > 0) {
        setItems(
          convertFrom.items.slice(0, 12).map((it) => ({
            key: rowKeySeq++,
            is_checked: it.is_checked,
            qty: String(it.qty || 1),
            description: it.description,
            unit_price_rm: (
              (t === "SO_ITEMIZED" ? it.amount_sen : it.unit_price_sen) / 100
            ).toFixed(2),
          }))
        );
        setPackageFeeRm((convertFrom.document.subtotal_sen / 100).toFixed(2));
      } else {
        setItems([
          { key: rowKeySeq++, is_checked: false, qty: "1", description: "", unit_price_rm: "" },
        ]);
      }
    } else {
      setReferenceNo("");
      setProjectSummary("");
      setNotes("");
      setDiscountRm("0");
      setPackageFeeRm("0");
      setSelectedContactId("");
      setPartyName("");
      setPartyOrg("");
      setPartyPhone("");
      setItems([
        { key: rowKeySeq++, is_checked: false, qty: "1", description: "", unit_price_rm: "" },
      ]);
    }
  }, [open, initialDocType, convertFrom, contacts]);

  // Focus newly added line item Description input after Enter / Add Row
  useEffect(() => {
    if (pendingFocusKeyRef.current !== null) {
      const el = descInputRefs.current.get(pendingFocusKeyRef.current);
      if (el) {
        el.focus();
        pendingFocusKeyRef.current = null;
      }
    }
  }, [items]);

  // Live debounced SQL duplicate & QT-sync check on Document No.
  useEffect(() => {
    if (!open || !docNo.trim()) {
      setDocNoStatus(null);
      return;
    }
    const timer = window.setTimeout(() => {
      void checkDocNoAvailability(
        docType,
        docNo,
        convertFrom?.document.id ?? null
      )
        .then(setDocNoStatus)
        .catch(() => {});
    }, 200);
    return () => window.clearTimeout(timer);
  }, [open, docType, docNo, convertFrom]);

  if (!open) return null;

  const switchDocType = (nextType: DocType) => {
    setDocType(nextType);
    const nextMeta = DOC_TYPE_OPTIONS.find((o) => o.id === nextType) ?? DOC_TYPE_OPTIONS[0];
    setDueDate(addDaysIso(issueDate, nextMeta.offsetDays));
    setStatus(nextType === "INV" ? "Unpaid" : "Draft");
    void getNextDocNo(nextType, convertFrom?.document.doc_no).then(setDocNo).catch(() => {});
  };

  const handleSelectContact = (cid: string) => {
    setSelectedContactId(cid);
    const found = contacts.find((c) => String(c.id) === cid);
    if (found) {
      setPartyName(found.name);
      setPartyOrg(found.organization_branch ?? "");
      setPartyPhone(found.phone ?? "");
    }
  };

  const handleQuickSaveContact = async () => {
    if (!partyName.trim()) {
      setErr("Enter a name before quick-saving the contact.");
      return;
    }
    try {
      const saved = await createContact({
        contact_type: docType === "LO" ? "SUPPLIER" : "CUSTOMER",
        name: partyName.trim(),
        organization_branch: partyOrg.trim() || null,
        phone: partyPhone.trim() || null,
        payment_terms_days: meta.offsetDays,
      });
      onContactAdded(saved);
      setSelectedContactId(String(saved.id));
      setQuickAddMode(false);
      setErr(null);
    } catch (error) {
      setErr(error instanceof Error ? error.message : String(error));
    }
  };

  const filteredContacts = showAllContacts
    ? contacts
    : contacts.filter((c) => {
        if (c.contact_type === "BOTH") return true;
        return docType === "LO"
          ? c.contact_type === "SUPPLIER"
          : c.contact_type === "CUSTOMER";
      });

  const subtotalSen = isPackage
    ? rmToSen(packageFeeRm)
    : items.reduce((sum, it) => {
        if (!it.description.trim()) return sum;
        if (docType === "SO_ITEMIZED") return sum + rmToSen(it.unit_price_rm);
        const q = Number.parseFloat(it.qty) || 1;
        return sum + Math.round(q * rmToSen(it.unit_price_rm));
      }, 0);
  const discountSen = Math.min(subtotalSen, rmToSen(discountRm));
  const totalSen = Math.max(0, subtotalSen - discountSen);

  const updateItem = (key: number, patch: Partial<EditableItem>) => {
    setItems((prev) => prev.map((it) => (it.key === key ? { ...it, ...patch } : it)));
  };

  const addItemRow = (focusNew = false) => {
    if (items.length >= 12) return;
    const nextKey = rowKeySeq++;
    if (focusNew) pendingFocusKeyRef.current = nextKey;
    setItems((prev) => [
      ...prev,
      { key: nextKey, is_checked: false, qty: "1", description: "", unit_price_rm: "" },
    ]);
  };

  const handleItemKeyDown = (e: React.KeyboardEvent, idx: number) => {
    if (e.key !== "Enter") return;
    e.preventDefault();
    e.stopPropagation();
    if (idx < items.length - 1) {
      const nextKey = items[idx + 1].key;
      descInputRefs.current.get(nextKey)?.focus();
    } else if (items.length < 12) {
      addItemRow(true);
    }
  };

  const handleFormKeyDown = (e: React.KeyboardEvent<HTMLFormElement>) => {
    if (e.key === "Enter" && (e.target as HTMLElement).tagName === "INPUT") {
      e.preventDefault();
    }
  };

  const removeItemRow = (key: number) => {
    setItems((prev) => (prev.length <= 1 ? prev : prev.filter((it) => it.key !== key)));
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!partyName.trim()) {
      setErr(`${meta.partyLabel} name is required.`);
      return;
    }
    const cleanItems = items
      .filter((it) => it.description.trim().length > 0)
      .slice(0, 12)
      .map((it) => {
        const qty = Number.parseFloat(it.qty) || 1;
        const unitSen = rmToSen(it.unit_price_rm);
        const amountSen =
          docType === "SO_ITEMIZED"
            ? unitSen
            : docType === "SO_PACKAGE"
              ? 0
              : Math.round(qty * unitSen);
        return {
          is_checked: it.is_checked,
          qty,
          description: it.description.trim(),
          unit_price_sen: unitSen,
          amount_sen: amountSen,
          inventory_item_id: it.inventory_item_id ?? null,
          serial_no: it.serial_no ?? null,
        };
      });
    if (cleanItems.length === 0) {
      setErr("Add at least one line item or service task.");
      return;
    }

    if (docNoStatus && !docNoStatus.available) {
      setErr(docNoStatus.reason);
      return;
    }

    setSubmitting(true);
    setErr(null);
    try {
      const created = await createFiling({
        doc_type: docType,
        doc_no: docNo.trim() || null,
        contact_id: selectedContactId ? Number.parseInt(selectedContactId, 10) : null,
        party_name: partyName.trim(),
        party_org: partyOrg.trim() || null,
        party_phone: partyPhone.trim() || null,
        source_doc_id: convertFrom?.document.id ?? null,
        reference_no: docType === "QT" ? null : referenceNo.trim() || null,
        issue_date: issueDate,
        due_or_target_date: dueDate,
        project_summary: projectSummary.trim() || null,
        status,
        notes: notes.trim() || null,
        items: cleanItems,
        package_fee_sen: isPackage ? rmToSen(packageFeeRm) : null,
        discount_sen: discountSen,
        export_pdf: exportPdf,
      });
      onCreated(created);
      onClose();
    } catch (error) {
      setErr(error instanceof Error ? error.message : String(error));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-4">
      <button
        type="button"
        aria-label="Close filing builder"
        onClick={onClose}
        className="fixed inset-0 bg-black/55 backdrop-blur-[2px]"
      />

      <form
        onSubmit={(e) => void handleSubmit(e)}
        onKeyDown={handleFormKeyDown}
        className="surface-card relative z-10 flex max-h-[92vh] w-full max-w-4xl flex-col overflow-hidden rounded-2xl shadow-2xl"
      >
        {/* Header */}
        <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-6 py-4">
          <div className="flex items-center gap-3">
            <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-sky-500/15 text-sky-400">
              <FileSpreadsheet className="h-4 w-4" />
            </div>
            <div>
              <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                {convertFrom
                  ? `Convert ${convertFrom.document.doc_no} → ${meta.label}`
                  : "Quick Business Filing Generator"}
              </h3>
              <p className="text-[11px] text-[var(--text-muted)]">
                Clones master .xlsx template from SSM\Templete\ preserving logo, signature & formulas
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

        {/* Scrollable Body */}
        <div className="scroll-region-y flex-1 space-y-5 p-6 text-xs">
          {err && (
            <div className="rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-2.5 text-rose-500">
              {err}
            </div>
          )}

          {/* Template Type Switcher */}
          <div className="flex flex-wrap gap-2">
            {DOC_TYPE_OPTIONS.map((opt) => (
              <button
                key={opt.id}
                type="button"
                onClick={() => switchDocType(opt.id)}
                className={`rounded-xl border px-3.5 py-2 text-xs font-semibold transition-colors ${
                  docType === opt.id
                    ? "border-sky-500 bg-sky-600 text-white shadow-sm"
                    : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                }`}
              >
                {opt.label}
              </button>
            ))}
          </div>

          {/* Document Metadata & Party Section */}
          <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
            {/* Party Box */}
            <div className="surface-elevated space-y-3 rounded-xl p-4">
              <div className="flex items-center justify-between">
                <span className="font-semibold text-[var(--text-primary)]">
                  {meta.partyLabel}
                </span>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => setShowAllContacts((v) => !v)}
                    className="text-[11px] font-medium text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                  >
                    {showAllContacts ? "Filtered" : "Show All"}
                  </button>
                  <button
                    type="button"
                    onClick={() => setQuickAddMode((v) => !v)}
                    className="inline-flex items-center gap-1 rounded-md bg-sky-500/15 px-2 py-0.5 text-[11px] font-semibold text-sky-500"
                  >
                    <UserPlus className="h-3 w-3" />
                    Quick Add
                  </button>
                </div>
              </div>

              <select
                value={selectedContactId}
                onChange={(e) => handleSelectContact(e.target.value)}
                className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
              >
                <option value="">— Select existing or type manually —</option>
                {filteredContacts.map((c) => (
                  <option key={c.id} value={String(c.id)}>
                    {c.name}
                    {c.organization_branch ? ` (${c.organization_branch})` : ""}
                  </option>
                ))}
              </select>

              <input
                type="text"
                required
                value={partyName}
                onChange={(e) => setPartyName(e.target.value)}
                placeholder="Name (A10) *"
                className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
              />
              <div className="grid grid-cols-2 gap-2">
                <input
                  type="text"
                  value={partyOrg}
                  onChange={(e) => setPartyOrg(e.target.value)}
                  placeholder="Branch / Org (A11)"
                  className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
                />
                <input
                  type="text"
                  value={partyPhone}
                  onChange={(e) => setPartyPhone(e.target.value)}
                  placeholder="Phone (A12)"
                  className="font-mono-num w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
                />
              </div>

              {quickAddMode && (
                <button
                  type="button"
                  onClick={() => void handleQuickSaveContact()}
                  className="w-full rounded-lg bg-emerald-600 py-1.5 font-semibold text-white hover:bg-emerald-500"
                >
                  Save to Directory as {docType === "LO" ? "Supplier" : "Customer"}
                </button>
              )}
            </div>

            {/* Metadata Box */}
            <div className="surface-elevated grid grid-cols-2 gap-3 rounded-xl p-4">
              <div>
                <label className="mb-1 block font-medium text-[var(--text-muted)]">
                  Document No. (E9)
                </label>
                <input
                  type="text"
                  value={docNo}
                  onChange={(e) => setDocNo(e.target.value)}
                  className={`font-mono-num w-full rounded-lg border bg-[var(--bg-surface)] px-3 py-2 font-semibold text-[var(--text-primary)] outline-none ${
                    docNoStatus && !docNoStatus.available
                      ? "border-rose-500 focus:border-rose-500"
                      : docNoStatus?.is_backfill
                        ? "border-amber-500 focus:border-amber-500"
                        : "border-[var(--border-subtle)] focus:border-sky-500"
                  }`}
                />
                {docNoStatus && (
                  <p
                    className={`mt-1 flex items-start gap-1 text-[10px] leading-tight ${
                      !docNoStatus.available
                        ? "text-rose-400"
                        : docNoStatus.is_backfill
                          ? "text-amber-400"
                          : "text-emerald-500"
                    }`}
                  >
                    {docNoStatus.available ? (
                      <CheckCircle2 className="mt-0.5 h-3 w-3 shrink-0" />
                    ) : (
                      <AlertCircle className="mt-0.5 h-3 w-3 shrink-0" />
                    )}
                    <span>{docNoStatus.reason}</span>
                  </p>
                )}
              </div>
              <div>
                <label className="mb-1 block font-medium text-[var(--text-muted)]">
                  Status
                </label>
                <select
                  value={status}
                  onChange={(e) => setStatus(e.target.value)}
                  className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
                >
                  {meta.statuses.map((st) => (
                    <option key={st} value={st}>
                      {st}
                    </option>
                  ))}
                </select>
              </div>
              <div>
                <label className="mb-1 block font-medium text-[var(--text-muted)]">
                  Issue Date (E10)
                </label>
                <input
                  type="date"
                  value={issueDate}
                  onChange={(e) => {
                    setIssueDate(e.target.value);
                    setDueDate(addDaysIso(e.target.value, meta.offsetDays));
                  }}
                  className="font-mono-num w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
                />
              </div>
              <div>
                <label className="mb-1 block font-medium text-[var(--text-muted)]">
                  {docType === "QT"
                    ? "Valid Until (E11)"
                    : docType === "INV"
                      ? "Due Date (E11)"
                      : docType === "LO"
                        ? "Delivery Date (E11)"
                        : "Target Date (E11)"}
                </label>
                <input
                  type="date"
                  value={dueDate}
                  onChange={(e) => setDueDate(e.target.value)}
                  className="font-mono-num w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
                />
              </div>
              {docType !== "QT" && (
                <div>
                  <label className="mb-1 block font-medium text-[var(--text-muted)]">
                    Ref No. (E12)
                  </label>
                  <input
                    type="text"
                    value={referenceNo}
                    onChange={(e) => setReferenceNo(e.target.value)}
                    placeholder="e.g. QT-COMP-0001"
                    className="font-mono-num w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
                  />
                </div>
              )}
              <div className={docType === "QT" ? "col-span-2" : ""}>
                <label className="mb-1 block font-medium text-[var(--text-muted)]">
                  Project Summary (Log)
                </label>
                <input
                  type="text"
                  value={projectSummary}
                  onChange={(e) => setProjectSummary(e.target.value)}
                  placeholder="Short description for tracker"
                  className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
                />
              </div>
            </div>
          </div>

          {/* Line Items / Service Checklist */}
          <div className="surface-elevated space-y-3 rounded-xl p-4">
            <div className="flex items-center justify-between">
              <span className="font-semibold text-[var(--text-primary)]">
                {isPackage
                  ? `Service Tasks in Sequence (${items.length}/12)`
                  : isSo
                    ? `Service Checklist with Separate Fees (${items.length}/12)`
                    : `Line Items (${items.length}/12)`}
              </span>
              <div className="relative flex items-center gap-2">
                {warehouseItems.length > 0 && (
                  <div className="relative">
                    <button
                      type="button"
                      disabled={items.length >= 12}
                      onClick={() => setWarehousePickerOpen((v) => !v)}
                      className="inline-flex items-center gap-1 rounded-lg bg-emerald-500/15 px-2.5 py-1 text-[11px] font-semibold text-emerald-400 hover:bg-emerald-500/25 disabled:opacity-40"
                    >
                      <Boxes className="h-3.5 w-3.5" />
                      Pick from Warehouse
                    </button>
                    {warehousePickerOpen && (
                      <div className="absolute right-0 top-full z-40 mt-1 max-h-56 w-72 overflow-y-auto rounded-xl border border-[var(--border-active)] bg-[var(--bg-surface)] p-1.5 shadow-2xl">
                        {warehouseItems.map((it) => (
                          <button
                            key={it.id}
                            type="button"
                            onClick={() => addFromWarehouse(it)}
                            className="flex w-full items-center justify-between rounded-lg px-2.5 py-2 text-left text-[11px] hover:bg-[var(--bg-surface-elevated)]"
                          >
                            <div className="min-w-0 pr-2">
                              <div className="truncate font-semibold text-[var(--text-primary)]">{it.name}</div>
                              <div className="font-mono text-[10px] text-[var(--text-muted)]">
                                {it.sku} • {it.quantity} {it.unit}
                              </div>
                            </div>
                            <span className="shrink-0 font-mono-num text-emerald-400">
                              {formatRM(docType === "LO" ? it.cost_price_sen : it.sell_price_sen)}
                            </span>
                          </button>
                        ))}
                      </div>
                    )}
                  </div>
                )}
                <button
                  type="button"
                  disabled={items.length >= 12}
                  onClick={() => addItemRow(true)}
                  className="inline-flex items-center gap-1 rounded-lg bg-sky-500/15 px-2.5 py-1 text-[11px] font-semibold text-sky-500 hover:bg-sky-500/25 disabled:opacity-40"
                >
                  <Plus className="h-3.5 w-3.5" />
                  Add Row (Enter)
                </button>
              </div>
            </div>

            <div className="space-y-2">
              {items.map((it, idx) => {
                const qty = Number.parseFloat(it.qty) || 1;
                const unitSen = rmToSen(it.unit_price_rm);
                const lineAmtSen =
                  docType === "SO_ITEMIZED"
                    ? unitSen
                    : Math.round(qty * unitSen);

                return (
                  <div
                    key={it.key}
                    className="flex flex-wrap items-center gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2 sm:flex-nowrap"
                  >
                    {isSo && (
                      <button
                        type="button"
                        onClick={() =>
                          updateItem(it.key, { is_checked: !it.is_checked })
                        }
                        className="shrink-0 p-1 text-emerald-500"
                        title="Toggle completion checkbox (☐ / ☑)"
                      >
                        {it.is_checked ? (
                          <CheckSquare className="h-4 w-4" />
                        ) : (
                          <Square className="h-4 w-4 text-[var(--text-muted)]" />
                        )}
                      </button>
                    )}

                    <span className="font-mono-num w-6 shrink-0 text-center text-[11px] font-semibold text-[var(--text-muted)]">
                      {idx + 1}
                    </span>

                    {!isSo && (
                      <input
                        type="number"
                        step="any"
                        min="0.01"
                        value={it.qty}
                        onChange={(e) => updateItem(it.key, { qty: e.target.value })}
                        onKeyDown={(e) => handleItemKeyDown(e, idx)}
                        placeholder="Qty"
                        className="font-mono-num w-16 shrink-0 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2 py-1.5 text-center text-[var(--text-primary)] outline-none focus:border-sky-500"
                      />
                    )}

                    <input
                      ref={(el) => {
                        if (el) descInputRefs.current.set(it.key, el);
                        else descInputRefs.current.delete(it.key);
                      }}
                      type="text"
                      value={it.description}
                      onChange={(e) =>
                        updateItem(it.key, { description: e.target.value })
                      }
                      onKeyDown={(e) => handleItemKeyDown(e, idx)}
                      placeholder={
                        isPackage
                          ? `Step ${idx + 1} service task description... (Enter = next)`
                          : "Item or service description... (Enter = add row)"
                      }
                      className="min-w-[180px] flex-1 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5 text-[var(--text-primary)] outline-none focus:border-sky-500"
                    />

                    {!isPackage && (
                      <input
                        type="number"
                        step="0.01"
                        min="0"
                        value={it.unit_price_rm}
                        onChange={(e) =>
                          updateItem(it.key, { unit_price_rm: e.target.value })
                        }
                        onKeyDown={(e) => handleItemKeyDown(e, idx)}
                        placeholder={isSo ? "Fee (RM)" : "Unit (RM)"}
                        className="font-mono-num w-28 shrink-0 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5 text-right text-[var(--text-primary)] outline-none focus:border-sky-500"
                      />
                    )}

                    {!isSo && (
                      <span className="font-mono-num w-24 shrink-0 text-right text-[11px] font-semibold text-[var(--text-secondary)]">
                        {formatRM(lineAmtSen)}
                      </span>
                    )}

                    <button
                      type="button"
                      onClick={() => removeItemRow(it.key)}
                      disabled={items.length <= 1}
                      className="shrink-0 rounded p-1 text-[var(--text-muted)] hover:bg-rose-500/15 hover:text-rose-500 disabled:opacity-30"
                      title="Remove row"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                );
              })}
            </div>
          </div>

          {/* Totals, Notes & PDF Toggle */}
          <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
            <div className="space-y-3">
              <div>
                <label className="mb-1 block font-medium text-[var(--text-muted)]">
                  Internal / Log Notes
                </label>
                <textarea
                  rows={2}
                  value={notes}
                  onChange={(e) => setNotes(e.target.value)}
                  placeholder="Optional reference notes..."
                  className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
                />
              </div>

              <label className="flex cursor-pointer items-center gap-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2.5">
                <input
                  type="checkbox"
                  checked={exportPdf}
                  onChange={(e) => setExportPdf(e.target.checked)}
                  className="h-4 w-4 rounded border-slate-400 text-sky-600 focus:ring-sky-500"
                />
                <span className="text-xs font-medium text-[var(--text-primary)]">
                  Export PDF automatically (via Microsoft Excel COM)
                </span>
              </label>
            </div>

            <div className="surface-elevated space-y-2.5 rounded-xl p-4">
              {isPackage ? (
                <div className="flex items-center justify-between">
                  <span className="font-medium text-[var(--text-secondary)]">
                    Service Package Fee (RM)
                  </span>
                  <input
                    type="number"
                    step="0.01"
                    min="0"
                    value={packageFeeRm}
                    onChange={(e) => setPackageFeeRm(e.target.value)}
                    className="font-mono-num w-32 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1 text-right font-semibold text-[var(--text-primary)] outline-none focus:border-sky-500"
                  />
                </div>
              ) : (
                <div className="flex items-center justify-between">
                  <span className="text-[var(--text-secondary)]">Subtotal</span>
                  <span className="font-mono-num font-semibold text-[var(--text-primary)]">
                    {formatRM(subtotalSen)}
                  </span>
                </div>
              )}
              <div className="flex items-center justify-between">
                <span className="text-[var(--text-secondary)]">Discount (RM)</span>
                <input
                  type="number"
                  step="0.01"
                  min="0"
                  value={discountRm}
                  onChange={(e) => setDiscountRm(e.target.value)}
                  className="font-mono-num w-32 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1 text-right text-[var(--text-primary)] outline-none focus:border-sky-500"
                />
              </div>
              <div className="flex items-center justify-between border-t border-[var(--border-subtle)] pt-2.5 text-sm font-bold">
                <span className="text-[var(--text-primary)]">TOTAL</span>
                <span className="font-mono-num text-sky-500">
                  {formatRM(totalSen)}
                </span>
              </div>
            </div>
          </div>
        </div>

        {/* Footer */}
        <div className="flex items-center justify-end gap-2.5 border-t border-[var(--border-subtle)] px-6 py-4">
          <button
            type="button"
            onClick={onClose}
            className="rounded-xl border border-[var(--border-subtle)] px-4 py-2 text-xs font-semibold text-[var(--text-secondary)] hover:bg-[var(--bg-surface-elevated)]"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={submitting || (docNoStatus !== null && !docNoStatus.available)}
            className="inline-flex items-center gap-2 rounded-xl bg-sky-600 px-5 py-2 text-xs font-semibold text-white shadow-sm shadow-sky-600/25 hover:bg-sky-500 disabled:cursor-not-allowed disabled:opacity-50"
          >
            <FileSpreadsheet className="h-4 w-4" />
            {submitting
              ? "Generating .xlsx..."
              : `Generate ${meta.label} (${docNo || "Auto"})`}
          </button>
        </div>
      </form>
    </div>
  );
};
