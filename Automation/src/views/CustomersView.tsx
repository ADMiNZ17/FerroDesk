import React, { useState } from "react";
import { Building2, Pencil, Phone, Plus, Search, Trash2, Users } from "lucide-react";
import { deleteContact } from "../lib/tauri";
import { ContactModal } from "../components/ContactModal";
import type { ContactRecord, DashboardSnapshot } from "../types/app";

interface CustomersViewProps {
  dashboard: DashboardSnapshot;
  onRefresh: () => void;
}

type FilterMode = "ALL" | "CUSTOMER" | "SUPPLIER";

export const CustomersView: React.FC<CustomersViewProps> = ({
  dashboard,
  onRefresh,
}) => {
  const [filter, setFilter] = useState<FilterMode>("ALL");
  const [query, setQuery] = useState("");
  const [modalOpen, setModalOpen] = useState(false);
  const [editing, setEditing] = useState<ContactRecord | null>(null);
  const [actionErr, setActionErr] = useState<string | null>(null);

  const q = query.trim().toLowerCase();
  const filtered = dashboard.contacts.filter((c) => {
    const matchType =
      filter === "ALL" || c.contact_type === "BOTH" || c.contact_type === filter;
    if (!matchType) return false;
    if (!q) return true;
    return (
      c.name.toLowerCase().includes(q) ||
      (c.organization_branch ?? "").toLowerCase().includes(q) ||
      (c.phone ?? "").toLowerCase().includes(q)
    );
  });

  const handleDelete = async (c: ContactRecord) => {
    setActionErr(null);
    try {
      await deleteContact(c.id);
      onRefresh();
    } catch (err) {
      setActionErr(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div className="space-y-6">
      {actionErr && (
        <div className="rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-2.5 text-xs text-rose-500">
          {actionErr}
        </div>
      )}

      {/* Filter & Actions Header */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-3">
          <div className="surface-elevated inline-flex rounded-xl p-1">
            {(["ALL", "CUSTOMER", "SUPPLIER"] as FilterMode[]).map((mode) => (
              <button
                key={mode}
                type="button"
                onClick={() => setFilter(mode)}
                className={`rounded-lg px-3.5 py-1.5 text-xs font-semibold transition-colors ${
                  filter === mode
                    ? "bg-sky-600 text-white shadow-sm"
                    : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                }`}
              >
                {mode === "ALL"
                  ? "All Contacts"
                  : mode === "CUSTOMER"
                    ? "Customers"
                    : "Suppliers"}
              </button>
            ))}
          </div>

          <div className="relative">
            <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
            <input
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search name, branch, phone..."
              className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] py-1.5 pl-8 pr-3 text-xs text-[var(--text-primary)] outline-none focus:border-sky-500"
            />
          </div>
        </div>

        <div className="flex items-center gap-3">
          <span className="inline-flex items-center gap-1.5 text-xs text-[var(--text-muted)]">
            <Users className="h-3.5 w-3.5" />
            {filtered.length} record{filtered.length === 1 ? "" : "s"}
          </span>
          <button
            type="button"
            onClick={() => {
              setEditing(null);
              setModalOpen(true);
            }}
            className="inline-flex items-center gap-1.5 rounded-xl bg-sky-600 px-3.5 py-2 text-xs font-semibold text-white shadow-sm hover:bg-sky-500"
          >
            <Plus className="h-3.5 w-3.5" />
            Add Contact
          </button>
        </div>
      </div>

      {/* Contacts Table */}
      <div className="surface-card overflow-hidden rounded-2xl">
        <div className="border-b border-[var(--border-subtle)] px-5 py-4">
          <h3 className="text-sm font-semibold text-[var(--text-primary)]">
            Customer & Supplier Directory
          </h3>
          <p className="text-xs text-[var(--text-muted)]">
            Maps directly to document cells A10 (Name), A11 (Branch/Org), A12 (Phone) & MyInvois TIN
          </p>
        </div>

        <div className="scroll-region-x">
          <table className="w-full text-left text-xs">
            <thead className="bg-[var(--bg-surface-elevated)] text-[11px] uppercase tracking-wider text-[var(--text-muted)]">
              <tr>
                <th className="px-5 py-3 font-semibold">Name (A10)</th>
                <th className="px-5 py-3 font-semibold">Type</th>
                <th className="px-5 py-3 font-semibold">Organization / Branch (A11)</th>
                <th className="px-5 py-3 font-semibold">Phone (A12)</th>
                <th className="px-5 py-3 font-semibold">MyInvois TIN / BRN</th>
                <th className="px-5 py-3 font-semibold">Terms</th>
                <th className="px-5 py-3 text-right font-semibold">Actions</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[var(--border-subtle)]">
              {filtered.length === 0 ? (
                <tr>
                  <td
                    colSpan={7}
                    className="px-5 py-10 text-center text-xs text-[var(--text-muted)]"
                  >
                    No contacts match the selected filter.
                  </td>
                </tr>
              ) : (
                filtered.map((c) => (
                  <tr
                    key={c.id}
                    className="transition-colors hover:bg-[var(--bg-surface-elevated)]/60"
                  >
                    <td className="px-5 py-3.5 font-semibold text-[var(--text-primary)]">
                      {c.name}
                    </td>
                    <td className="px-5 py-3.5">
                      <span
                        className={`rounded-full px-2.5 py-0.5 text-[10px] font-semibold ${
                          c.contact_type === "CUSTOMER"
                            ? "bg-sky-500/15 text-sky-600 dark:text-sky-300"
                            : c.contact_type === "SUPPLIER"
                              ? "bg-indigo-500/15 text-indigo-600 dark:text-indigo-300"
                              : "bg-emerald-500/15 text-emerald-600 dark:text-emerald-300"
                        }`}
                      >
                        {c.contact_type}
                      </span>
                    </td>
                    <td className="px-5 py-3.5 text-[var(--text-secondary)]">
                      <span className="inline-flex items-center gap-1.5">
                        <Building2 className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                        {c.organization_branch ?? "—"}
                      </span>
                    </td>
                    <td className="font-mono-num px-5 py-3.5 text-[var(--text-secondary)]">
                      <span className="inline-flex items-center gap-1.5">
                        <Phone className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                        {c.phone ?? "—"}
                      </span>
                    </td>
                    <td className="px-5 py-3.5 text-[var(--text-muted)]">
                      {c.lhdn_tin ?? c.ssm_or_ic_no ?? "Pending TIN"}
                    </td>
                    <td className="font-mono-num px-5 py-3.5 text-[var(--text-secondary)]">
                      {c.payment_terms_days}d
                    </td>
                    <td className="px-5 py-3.5 text-right">
                      <div className="inline-flex items-center gap-1">
                        <button
                          type="button"
                          onClick={() => {
                            setEditing(c);
                            setModalOpen(true);
                          }}
                          className="rounded-lg p-1.5 text-[var(--text-muted)] hover:bg-sky-500/15 hover:text-sky-500"
                          title="Edit contact"
                        >
                          <Pencil className="h-3.5 w-3.5" />
                        </button>
                        <button
                          type="button"
                          onClick={() => void handleDelete(c)}
                          className="rounded-lg p-1.5 text-[var(--text-muted)] hover:bg-rose-500/15 hover:text-rose-500"
                          title="Delete contact"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </div>

      <ContactModal
        open={modalOpen}
        onClose={() => setModalOpen(false)}
        editing={editing}
        defaultType={filter === "SUPPLIER" ? "SUPPLIER" : "CUSTOMER"}
        onSaved={() => onRefresh()}
      />
    </div>
  );
};
