import React, { useEffect, useState } from "react";
import { Save, UserPlus, X } from "lucide-react";
import type { ContactInput, ContactRecord } from "../types/app";
import { createContact, updateContact } from "../lib/tauri";

interface ContactModalProps {
  open: boolean;
  onClose: () => void;
  editing: ContactRecord | null;
  defaultType?: "CUSTOMER" | "SUPPLIER" | "BOTH";
  onSaved: (contact: ContactRecord) => void;
}

export const ContactModal: React.FC<ContactModalProps> = ({
  open,
  onClose,
  editing,
  defaultType = "CUSTOMER",
  onSaved,
}) => {
  const [contactType, setContactType] = useState<"CUSTOMER" | "SUPPLIER" | "BOTH">(defaultType);
  const [name, setName] = useState("");
  const [org, setOrg] = useState("");
  const [phone, setPhone] = useState("");
  const [email, setEmail] = useState("");
  const [ssmOrIc, setSsmOrIc] = useState("");
  const [tin, setTin] = useState("");
  const [terms, setTerms] = useState("30");
  const [tags, setTags] = useState("");
  const [saving, setSaving] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    if (editing) {
      setContactType(editing.contact_type);
      setName(editing.name);
      setOrg(editing.organization_branch ?? "");
      setPhone(editing.phone ?? "");
      setEmail(editing.email ?? "");
      setSsmOrIc(editing.ssm_or_ic_no ?? "");
      setTin(editing.lhdn_tin ?? "");
      setTerms(String(editing.payment_terms_days ?? 30));
      setTags(editing.tags ?? "");
    } else {
      setContactType(defaultType);
      setName("");
      setOrg("");
      setPhone("");
      setEmail("");
      setSsmOrIc("");
      setTin("");
      setTerms("30");
      setTags("");
    }
    setErr(null);
  }, [open, editing, defaultType]);

  if (!open) return null;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) {
      setErr("Name (Cell A10) is required.");
      return;
    }
    setSaving(true);
    setErr(null);
    const payload: ContactInput = {
      contact_type: contactType,
      name: name.trim(),
      organization_branch: org.trim() || null,
      phone: phone.trim() || null,
      email: email.trim() || null,
      ssm_or_ic_no: ssmOrIc.trim() || null,
      lhdn_tin: tin.trim() || null,
      payment_terms_days: Number.parseInt(terms, 10) || 30,
      tags: tags.trim() || null,
    };
    try {
      const saved = editing
        ? await updateContact(editing.id, payload)
        : await createContact(payload);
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
        aria-label="Close contact modal"
        onClick={onClose}
        className="fixed inset-0 bg-black/50 backdrop-blur-[2px]"
      />
      <form
        onSubmit={(e) => void handleSubmit(e)}
        className="surface-card relative z-10 flex max-h-[90vh] w-full max-w-lg flex-col overflow-hidden rounded-2xl shadow-2xl"
      >
        <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-5 py-4">
          <div className="flex items-center gap-2.5">
            <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-sky-500/15 text-sky-400">
              <UserPlus className="h-4 w-4" />
            </div>
            <div>
              <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                {editing ? "Edit Contact" : "Add Customer / Supplier"}
              </h3>
              <p className="text-[11px] text-[var(--text-muted)]">
                Auto-fills document cells A10–A12 & MyInvois fields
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
            <label className="mb-1.5 block font-medium text-[var(--text-secondary)]">
              Contact Type
            </label>
            <div className="grid grid-cols-3 gap-2">
              {(["CUSTOMER", "SUPPLIER", "BOTH"] as const).map((t) => (
                <button
                  key={t}
                  type="button"
                  onClick={() => setContactType(t)}
                  className={`rounded-lg border px-3 py-2 font-semibold transition-colors ${
                    contactType === t
                      ? "border-sky-500 bg-sky-500/15 text-sky-600 dark:text-sky-300"
                      : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] text-[var(--text-secondary)]"
                  }`}
                >
                  {t === "CUSTOMER" ? "Customer" : t === "SUPPLIER" ? "Supplier" : "Both"}
                </button>
              ))}
            </div>
          </div>

          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div className="sm:col-span-2">
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                Name (Cell A10) *
              </label>
              <input
                type="text"
                required
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="e.g. Alex Tan"
                className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
              />
            </div>

            <div className="sm:col-span-2">
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                Organization / Branch (Cell A11)
              </label>
              <input
                type="text"
                value={org}
                onChange={(e) => setOrg(e.target.value)}
                placeholder="e.g. Main Branch / Operations Dept"
                className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
              />
            </div>

            <div>
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                Phone (Cell A12)
              </label>
              <input
                type="text"
                value={phone}
                onChange={(e) => setPhone(e.target.value)}
                placeholder="012-345 6789"
                className="font-mono-num w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
              />
            </div>

            <div>
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                Email
              </label>
              <input
                type="email"
                value={email}
                onChange={(e) => setEmail(e.target.value)}
                placeholder="client@example.com"
                className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
              />
            </div>

            <div>
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                SSM / NRIC (MyInvois)
              </label>
              <input
                type="text"
                value={ssmOrIc}
                onChange={(e) => setSsmOrIc(e.target.value)}
                placeholder="BRN or IC No."
                className="font-mono-num w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
              />
            </div>

            <div>
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                LHDN TIN
              </label>
              <input
                type="text"
                value={tin}
                onChange={(e) => setTin(e.target.value)}
                placeholder="IG / C number"
                className="font-mono-num w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
              />
            </div>

            <div>
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                Payment Terms (Days)
              </label>
              <input
                type="number"
                min={0}
                value={terms}
                onChange={(e) => setTerms(e.target.value)}
                className="font-mono-num w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
              />
            </div>

            <div>
              <label className="mb-1 block font-medium text-[var(--text-secondary)]">
                Tags
              </label>
              <input
                type="text"
                value={tags}
                onChange={(e) => setTags(e.target.value)}
                placeholder='e.g. Corporate, Repeat'
                className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
              />
            </div>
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
            className="inline-flex items-center gap-1.5 rounded-xl bg-sky-600 px-4 py-2 text-xs font-semibold text-white hover:bg-sky-500 disabled:opacity-50"
          >
            <Save className="h-3.5 w-3.5" />
            {saving ? "Saving..." : editing ? "Save Changes" : "Create Contact"}
          </button>
        </div>
      </form>
    </div>
  );
};
