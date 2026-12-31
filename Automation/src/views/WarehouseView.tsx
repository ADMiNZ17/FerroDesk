import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  Boxes,
  CalendarClock,
  Hash,
  ImagePlus,
  LayoutGrid,
  List,
  Package,
  Pencil,
  Plus,
  Search,
  Trash2,
  X,
} from "lucide-react";
import {
  deleteInventoryItem,
  formatRM,
  getInventoryImageDataUrl,
  getInventoryItemDetail,
  getWarehouseSummary,
  listInventoryItems,
  recordStockMovement,
  saveInventoryItem,
} from "../lib/tauri";
import type {
  ContactRecord,
  InventoryItemDetail,
  InventoryItemRecord,
  WarehouseSummary,
} from "../types/app";

interface WarehouseViewProps {
  contacts: ContactRecord[];
  onRefreshDashboard: () => void;
  onNotify: (msg: string, isError?: boolean) => void;
}

const CATEGORIES = ["Component", "Raw Material", "Finished Product", "Consumable", "Spare Part"];
const UNITS = ["pcs", "box", "pack", "meter", "kg", "roll", "set", "tube"];

export const WarehouseView: React.FC<WarehouseViewProps> = ({
  contacts,
  onRefreshDashboard,
  onNotify,
}) => {
  const [items, setItems] = useState<InventoryItemRecord[]>([]);
  const [summary, setSummary] = useState<WarehouseSummary | null>(null);
  const [imgCache, setImgCache] = useState<Record<string, string>>({});
  const [selected, setSelected] = useState<InventoryItemDetail | null>(null);
  const [viewMode, setViewMode] = useState<"cards" | "table">("cards");
  const [search, setSearch] = useState("");
  const [catFilter, setCatFilter] = useState("ALL");
  const [alertFilter, setAlertFilter] = useState("ALL");

  // Add / Edit Modal
  const [modalOpen, setModalOpen] = useState(false);
  const [editId, setEditId] = useState<number | null>(null);
  const [sku, setSku] = useState("");
  const [name, setName] = useState("");
  const [category, setCategory] = useState("Component");
  const [unit, setUnit] = useState("pcs");
  const [quantity, setQuantity] = useState("0");
  const [minStock, setMinStock] = useState("2");
  const [costRm, setCostRm] = useState("0");
  const [sellRm, setSellRm] = useState("0");
  const [inStockDate, setInStockDate] = useState(new Date().toISOString().slice(0, 10));
  const [binLocation, setBinLocation] = useState("");
  const [supplierId, setSupplierId] = useState("");
  const [isBatch, setIsBatch] = useState(false);
  const [batchNumber, setBatchNumber] = useState("");
  const [isPerishable, setIsPerishable] = useState(false);
  const [mfgDate, setMfgDate] = useState("");
  const [expDate, setExpDate] = useState("");
  const [isSerialized, setIsSerialized] = useState(false);
  const [serialsText, setSerialsText] = useState("");
  const [imgB64, setImgB64] = useState<string | null>(null);
  const [imgName, setImgName] = useState<string | null>(null);
  const [removeImg, setRemoveImg] = useState(false);
  const [notes, setNotes] = useState("");
  const imgInputRef = useRef<HTMLInputElement | null>(null);

  // Quick Stock Movement form
  const [movType, setMovType] = useState("STOCK_IN");
  const [movQty, setMovQty] = useState("1");
  const [movSerials, setMovSerials] = useState("");
  const [movRef, setMovRef] = useState("");
  const [movCogs, setMovCogs] = useState(false);

  const suppliers = useMemo(
    () => contacts.filter((c) => c.contact_type === "SUPPLIER" || c.contact_type === "BOTH"),
    [contacts]
  );

  const loadWarehouse = useCallback(async () => {
    try {
      const [list, sum] = await Promise.all([listInventoryItems(), getWarehouseSummary()]);
      setItems(list);
      setSummary(sum);
      for (const it of list) {
        if (it.image_path && !imgCache[it.image_path]) {
          void getInventoryImageDataUrl(it.image_path).then((url) => {
            if (url) {
              setImgCache((prev) => ({ ...prev, [it.image_path!]: url }));
            }
          });
        }
      }
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    }
  }, [onNotify, imgCache]);

  useEffect(() => {
    void loadWarehouse();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const openCreateModal = () => {
    setEditId(null);
    setSku("");
    setName("");
    setCategory("Component");
    setUnit("pcs");
    setQuantity("1");
    setMinStock("2");
    setCostRm("0");
    setSellRm("0");
    setInStockDate(new Date().toISOString().slice(0, 10));
    setBinLocation("");
    setSupplierId("");
    setIsBatch(false);
    setBatchNumber("");
    setIsPerishable(false);
    setMfgDate("");
    setExpDate("");
    setIsSerialized(false);
    setSerialsText("");
    setImgB64(null);
    setImgName(null);
    setRemoveImg(false);
    setNotes("");
    setModalOpen(true);
  };

  const openEditModal = (it: InventoryItemRecord) => {
    setEditId(it.id);
    setSku(it.sku);
    setName(it.name);
    setCategory(it.category);
    setUnit(it.unit);
    setQuantity(String(it.quantity));
    setMinStock(String(it.min_stock_qty));
    setCostRm((it.cost_price_sen / 100).toFixed(2));
    setSellRm((it.sell_price_sen / 100).toFixed(2));
    setInStockDate(it.in_stock_date);
    setBinLocation(it.bin_location ?? "");
    setSupplierId(it.supplier_contact_id ? String(it.supplier_contact_id) : "");
    setIsBatch(it.is_batch_tracked);
    setBatchNumber(it.batch_number ?? "");
    setIsPerishable(it.is_perishable);
    setMfgDate(it.manufacture_date ?? "");
    setExpDate(it.expired_date ?? "");
    setIsSerialized(it.is_serialized);
    setSerialsText("");
    setImgB64(null);
    setImgName(null);
    setRemoveImg(false);
    setNotes(it.notes ?? "");
    setModalOpen(true);
  };

  const handleSaveItem = async () => {
    try {
      const serialList = serialsText
        .split(/[\n,;]+/)
        .map((s) => s.trim())
        .filter(Boolean);
      const saved = await saveInventoryItem({
        id: editId,
        sku: sku.trim() || null,
        name: name.trim(),
        category,
        unit,
        quantity: Number(quantity) || 0,
        min_stock_qty: Number(minStock) || 0,
        cost_price_sen: Math.round((Number(costRm) || 0) * 100),
        sell_price_sen: Math.round((Number(sellRm) || 0) * 100),
        in_stock_date: inStockDate,
        bin_location: binLocation.trim() || null,
        supplier_contact_id: supplierId ? Number(supplierId) : null,
        is_batch_tracked: isBatch,
        batch_number: isBatch ? batchNumber.trim() : null,
        is_perishable: isPerishable,
        manufacture_date: isPerishable ? mfgDate : null,
        expired_date: isPerishable ? expDate : null,
        is_serialized: isSerialized,
        initial_serials: isSerialized && serialList.length > 0 ? serialList : null,
        image_base64: imgB64,
        image_filename: imgName,
        remove_image: removeImg,
        notes: notes.trim() || null,
      });
      setModalOpen(false);
      setSelected(saved);
      await loadWarehouse();
      onNotify(`Saved ${saved.item.sku} — ${saved.item.name}.`);
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    }
  };

  const handlePickImage = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const f = e.target.files?.[0];
    e.target.value = "";
    if (!f) return;
    const reader = new FileReader();
    reader.onload = () => {
      setImgB64(String(reader.result ?? ""));
      setImgName(f.name);
      setRemoveImg(false);
    };
    reader.readAsDataURL(f);
  };

  const handleMoveStock = async () => {
    if (!selected) return;
    try {
      const sns = movSerials
        .split(/[\n,;]+/)
        .map((s) => s.trim())
        .filter(Boolean);
      const updated = await recordStockMovement({
        item_id: selected.item.id,
        movement_type: movType,
        qty_delta: Number(movQty) || 0,
        serial_nos: sns.length > 0 ? sns : null,
        reference_label: movRef.trim() || null,
        record_cogs_cashflow: movCogs,
      });
      setSelected(updated);
      setMovSerials("");
      setMovRef("");
      await loadWarehouse();
      if (movCogs) onRefreshDashboard();
      onNotify(`Updated stock for ${updated.item.sku} -> ${updated.item.quantity} ${updated.item.unit}.`);
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    }
  };

  const handleDelete = async (id: number) => {
    try {
      await deleteInventoryItem(id);
      if (selected?.item.id === id) setSelected(null);
      await loadWarehouse();
      onNotify("Archived warehouse item.");
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    }
  };

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return items.filter((it) => {
      if (catFilter !== "ALL" && it.category !== catFilter) return false;
      if (alertFilter === "LOW" && !it.low_stock) return false;
      if (alertFilter === "EXPIRING" && it.expiry_status !== "EXPIRING_SOON" && it.expiry_status !== "EXPIRED") return false;
      if (alertFilter === "BATCH" && !it.is_batch_tracked) return false;
      if (alertFilter === "SERIAL" && !it.is_serialized) return false;
      if (q) {
        return (
          it.name.toLowerCase().includes(q) ||
          it.sku.toLowerCase().includes(q) ||
          (it.batch_number ?? "").toLowerCase().includes(q) ||
          (it.bin_location ?? "").toLowerCase().includes(q)
        );
      }
      return true;
    });
  }, [items, search, catFilter, alertFilter]);

  const expiryBadge = (it: InventoryItemRecord) => {
    if (!it.is_perishable || it.expiry_status === "NONE") return null;
    if (it.expiry_status === "EXPIRED") {
      return (
        <span className="rounded-full bg-rose-500/20 px-2 py-0.5 text-[10px] font-semibold text-rose-400">
          EXPIRED
        </span>
      );
    }
    if (it.expiry_status === "EXPIRING_SOON") {
      return (
        <span className="rounded-full bg-amber-500/20 px-2 py-0.5 text-[10px] font-semibold text-amber-400">
          EXP {it.days_until_expiry}d
        </span>
      );
    }
    return (
      <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-[10px] font-medium text-emerald-400">
        EXP {it.expired_date}
      </span>
    );
  };

  return (
    <div className="space-y-4">
      {/* Option C Top 4-KPI Strip */}
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <div className="surface-card rounded-2xl p-4">
          <p className="text-[11px] font-medium text-[var(--text-muted)]">Warehouse Value (Cost)</p>
          <p className="font-mono-num mt-1 text-2xl font-bold text-[var(--text-primary)]">
            {formatRM(summary?.total_cost_value_sen ?? 0)}
          </p>
          <p className="mt-0.5 text-[10px] text-[var(--text-muted)]">
            Retail: {formatRM(summary?.total_retail_value_sen ?? 0)}
          </p>
        </div>
        <div className="surface-card rounded-2xl p-4">
          <p className="text-[11px] font-medium text-[var(--text-muted)]">Active SKUs &amp; Units</p>
          <p className="font-mono-num mt-1 text-2xl font-bold text-sky-400">
            {summary?.total_items ?? 0}
          </p>
          <p className="mt-0.5 text-[10px] text-[var(--text-muted)]">
            {(summary?.total_units ?? 0).toLocaleString()} total units
          </p>
        </div>
        <div className="surface-card rounded-2xl p-4">
          <p className="text-[11px] font-medium text-[var(--text-muted)]">Low-Stock Alerts</p>
          <p className="font-mono-num mt-1 text-2xl font-bold text-amber-400">
            {summary?.low_stock_count ?? 0}
          </p>
        </div>
        <div className="surface-card rounded-2xl p-4">
          <p className="text-[11px] font-medium text-[var(--text-muted)]">Expiring / Expired</p>
          <p className="font-mono-num mt-1 text-2xl font-bold text-rose-400">
            {(summary?.expiring_soon_count ?? 0) + (summary?.expired_count ?? 0)}
          </p>
        </div>
      </div>

      {/* Filter & View-Toggle Toolbar */}
      <div className="surface-card flex flex-wrap items-center gap-2 rounded-2xl p-3">
        <div className="relative min-w-[200px] flex-1">
          <Search className="pointer-events-none absolute left-2.5 top-2 h-3.5 w-3.5 text-[var(--text-muted)]" />
          <input
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Search SKU, name, batch #, bin..."
            className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] py-1.5 pl-8 pr-3 text-xs text-[var(--text-primary)]"
          />
        </div>
        <select
          value={catFilter}
          onChange={(e) => setCatFilter(e.target.value)}
          className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5 text-xs"
        >
          <option value="ALL">All Categories</option>
          {CATEGORIES.map((c) => (
            <option key={c} value={c}>{c}</option>
          ))}
        </select>
        <select
          value={alertFilter}
          onChange={(e) => setAlertFilter(e.target.value)}
          className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5 text-xs"
        >
          <option value="ALL">All Items</option>
          <option value="LOW">Low Stock</option>
          <option value="EXPIRING">Expiring / Expired</option>
          <option value="BATCH">Batch Tracked</option>
          <option value="SERIAL">Serialized (S/N)</option>
        </select>
        <div className="flex rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] p-0.5">
          <button
            type="button"
            onClick={() => setViewMode("cards")}
            className={`rounded-lg p-1.5 ${viewMode === "cards" ? "bg-sky-500/20 text-sky-400" : "text-[var(--text-muted)]"}`}
            title="Visual Product Cards (Option A)"
          >
            <LayoutGrid className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={() => setViewMode("table")}
            className={`rounded-lg p-1.5 ${viewMode === "table" ? "bg-sky-500/20 text-sky-400" : "text-[var(--text-muted)]"}`}
            title="Dense Engineering Table (Option B)"
          >
            <List className="h-3.5 w-3.5" />
          </button>
        </div>
        <button
          type="button"
          onClick={openCreateModal}
          className="inline-flex items-center gap-1.5 rounded-xl bg-sky-500 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-sky-400"
        >
          <Plus className="h-3.5 w-3.5" /> Add Stock Item
        </button>
      </div>

      {/* Main Split: Cards/Table + Option B Right-Hand Slide-Over Inspector */}
      <div className="grid grid-cols-1 gap-4 xl:grid-cols-12">
        <div className="xl:col-span-8">
          {viewMode === "cards" ? (
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
              {filtered.map((it) => {
                const imgUrl = it.image_path ? imgCache[it.image_path] : null;
                const isSel = selected?.item.id === it.id;
                return (
                  <button
                    key={it.id}
                    type="button"
                    onClick={() => void getInventoryItemDetail(it.id).then(setSelected)}
                    className={`surface-card flex flex-col overflow-hidden rounded-2xl p-3 text-left transition ${
                      isSel ? "ring-2 ring-sky-500" : "hover:border-[var(--border-active)]"
                    }`}
                  >
                    <div className="mb-2.5 flex h-28 items-center justify-center overflow-hidden rounded-xl bg-[var(--bg-surface-elevated)]">
                      {imgUrl ? (
                        <img src={imgUrl} alt={it.name} className="h-full w-full object-cover" />
                      ) : (
                        <Package className="h-10 w-10 text-[var(--text-muted)] opacity-50" />
                      )}
                    </div>
                    <p className="font-mono text-[10px] text-sky-400">{it.sku}</p>
                    <h4 className="truncate text-sm font-semibold text-[var(--text-primary)]">{it.name}</h4>
                    <div className="mt-1.5 flex flex-wrap gap-1">
                      <span
                        className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                          it.low_stock
                            ? "bg-amber-500/20 text-amber-400"
                            : "bg-emerald-500/15 text-emerald-400"
                        }`}
                      >
                        In Stock: {it.quantity} {it.unit}
                      </span>
                      {expiryBadge(it)}
                      {it.is_batch_tracked && it.batch_number && (
                        <span className="rounded-full bg-[var(--bg-surface-elevated)] px-2 py-0.5 text-[10px] font-mono text-[var(--text-secondary)]">
                          BATCH #{it.batch_number}
                        </span>
                      )}
                      {it.is_serialized && (
                        <span className="rounded-full bg-indigo-500/15 px-2 py-0.5 text-[10px] font-mono text-indigo-300">
                          S/N: {it.active_serial_count}
                        </span>
                      )}
                    </div>
                    <div className="mt-auto flex items-baseline justify-between pt-3 text-xs">
                      <span className="text-[10px] text-[var(--text-muted)]">
                        Cost {formatRM(it.cost_price_sen)}
                      </span>
                      <span className="font-mono-num font-bold text-[var(--text-primary)]">
                        {formatRM(it.sell_price_sen)}
                      </span>
                    </div>
                  </button>
                );
              })}
              {filtered.length === 0 && (
                <div className="surface-card col-span-full rounded-2xl py-12 text-center text-xs text-[var(--text-muted)]">
                  <Boxes className="mx-auto mb-2 h-8 w-8 opacity-40" />
                  No warehouse items found. Click <b>+ Add Stock Item</b> to track materials, batches, perishables, and serial numbers.
                </div>
              )}
            </div>
          ) : (
            <div className="surface-card overflow-x-auto rounded-2xl">
              <table className="w-full text-left text-xs">
                <thead>
                  <tr className="border-b border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/60 text-[10px] uppercase tracking-wider text-[var(--text-muted)]">
                    <th className="px-3 py-2.5">SKU</th>
                    <th className="px-3 py-2.5">Item</th>
                    <th className="px-3 py-2.5">Qty</th>
                    <th className="px-3 py-2.5">Flags</th>
                    <th className="px-3 py-2.5 text-right">Cost / Sell</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-[var(--border-subtle)]">
                  {filtered.map((it) => (
                    <tr
                      key={it.id}
                      onClick={() => void getInventoryItemDetail(it.id).then(setSelected)}
                      className={`cursor-pointer ${selected?.item.id === it.id ? "bg-sky-500/12" : "hover:bg-[var(--bg-surface-elevated)]/40"}`}
                    >
                      <td className="px-3 py-2.5 font-mono text-sky-400">{it.sku}</td>
                      <td className="px-3 py-2.5 font-medium text-[var(--text-primary)]">{it.name}</td>
                      <td className="px-3 py-2.5 font-mono-num">
                        {it.quantity} {it.unit}
                        {it.low_stock && <AlertTriangle className="ml-1 inline h-3 w-3 text-amber-400" />}
                      </td>
                      <td className="px-3 py-2.5 space-x-1">
                        {it.is_batch_tracked && <span className="rounded bg-[var(--bg-surface-elevated)] px-1.5 py-0.5 text-[10px]">B:{it.batch_number}</span>}
                        {it.is_serialized && <span className="rounded bg-indigo-500/15 px-1.5 py-0.5 text-[10px] text-indigo-300">S/N:{it.active_serial_count}</span>}
                        {expiryBadge(it)}
                      </td>
                      <td className="px-3 py-2.5 text-right font-mono-num">
                        <div className="text-[var(--text-primary)]">{formatRM(it.sell_price_sen)}</div>
                        <div className="text-[10px] text-[var(--text-muted)]">{formatRM(it.cost_price_sen)}</div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>

        {/* Option B Right-Hand Item & Stock Inspector */}
        <aside className="surface-card rounded-2xl p-4 xl:col-span-4">
          {!selected ? (
            <div className="flex h-full min-h-[280px] flex-col items-center justify-center text-center text-xs text-[var(--text-muted)]">
              <Package className="mb-2 h-8 w-8 opacity-40" />
              Select an item card or row to inspect photo, Batch/Expiry/S/N details, and Stock In/Out history.
            </div>
          ) : (
            <div className="space-y-3 text-xs">
              <div className="flex items-start justify-between">
                <div>
                  <p className="font-mono text-[10px] text-sky-400">{selected.item.sku}</p>
                  <h3 className="text-sm font-semibold text-[var(--text-primary)]">{selected.item.name}</h3>
                </div>
                <div className="flex gap-1">
                  <button
                    type="button"
                    onClick={() => openEditModal(selected.item)}
                    className="rounded-lg p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-surface-elevated)]"
                  >
                    <Pencil className="h-3.5 w-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleDelete(selected.item.id)}
                    className="rounded-lg p-1.5 text-[var(--text-muted)] hover:bg-rose-500/15 hover:text-rose-400"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>

              <div className="flex h-36 items-center justify-center overflow-hidden rounded-xl bg-[var(--bg-surface-elevated)]">
                {selected.item.image_path && imgCache[selected.item.image_path] ? (
                  <img
                    src={imgCache[selected.item.image_path]}
                    alt={selected.item.name}
                    className="h-full w-full object-contain"
                  />
                ) : (
                  <Package className="h-12 w-12 text-[var(--text-muted)] opacity-40" />
                )}
              </div>

              <div className="grid grid-cols-2 gap-2 rounded-xl bg-[var(--bg-surface-elevated)]/70 p-3 font-mono-num">
                <div>
                  <span className="block text-[10px] text-[var(--text-muted)]">Cost Price</span>
                  <span className="font-semibold">{formatRM(selected.item.cost_price_sen)}</span>
                </div>
                <div>
                  <span className="block text-[10px] text-[var(--text-muted)]">Selling Price</span>
                  <span className="font-semibold text-emerald-400">{formatRM(selected.item.sell_price_sen)}</span>
                </div>
                <div>
                  <span className="block text-[10px] text-[var(--text-muted)]">In-Stock Date</span>
                  <span>{selected.item.in_stock_date}</span>
                </div>
                <div>
                  <span className="block text-[10px] text-[var(--text-muted)]">Bin / Rack</span>
                  <span>{selected.item.bin_location || "—"}</span>
                </div>
              </div>

              <div className="flex flex-wrap gap-1.5">
                {selected.item.is_batch_tracked && (
                  <span className="rounded-full bg-[var(--bg-surface-elevated)] px-2.5 py-1 text-[10px] font-mono">
                    Batch: {selected.item.batch_number}
                  </span>
                )}
                {selected.item.is_perishable && (
                  <span className="inline-flex items-center gap-1 rounded-full bg-amber-500/15 px-2.5 py-1 text-[10px] text-amber-300">
                    <CalendarClock className="h-3 w-3" />
                    Mfg: {selected.item.manufacture_date} • Exp: {selected.item.expired_date}
                  </span>
                )}
              </div>

              {/* Serial Number Registry */}
              {selected.item.is_serialized && (
                <div className="rounded-xl border border-[var(--border-subtle)] p-2.5">
                  <p className="mb-1.5 flex items-center gap-1 text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                    <Hash className="h-3 w-3" /> Serial Numbers ({selected.serials.length})
                  </p>
                  <div className="max-h-28 space-y-1 overflow-y-auto">
                    {selected.serials.map((s) => (
                      <div key={s.id} className="flex items-center justify-between text-[11px] font-mono">
                        <span>{s.serial_no}</span>
                        <span className={s.status === "IN_STOCK" ? "text-emerald-400" : "text-[var(--text-muted)]"}>
                          {s.status}
                        </span>
                      </div>
                    ))}
                  </div>
                </div>
              )}

              {/* Quick Stock Movement */}
              <div className="space-y-2 rounded-xl border border-[var(--border-subtle)] p-3">
                <p className="text-[11px] font-semibold text-[var(--text-primary)]">Quick Stock Movement</p>
                <div className="grid grid-cols-2 gap-2">
                  <select
                    value={movType}
                    onChange={(e) => setMovType(e.target.value)}
                    className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1 text-[11px]"
                  >
                    <option value="STOCK_IN">+ Stock In</option>
                    <option value="SALE_OUT">- Sale Out</option>
                    <option value="SERVICE_USE">- Service Use</option>
                    <option value="EXPIRED_WRITEOFF">- Expired Write-Off</option>
                    <option value="ADJUSTMENT">± Adjustment</option>
                  </select>
                  <input
                    type="number"
                    value={movQty}
                    onChange={(e) => setMovQty(e.target.value)}
                    className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1 text-[11px]"
                  />
                </div>
                {selected.item.is_serialized && (
                  <input
                    value={movSerials}
                    onChange={(e) => setMovSerials(e.target.value)}
                    placeholder="S/N (comma separated)"
                    className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1 text-[11px] font-mono"
                  />
                )}
                <input
                  value={movRef}
                  onChange={(e) => setMovRef(e.target.value)}
                  placeholder="Reference (PO / INV / note)"
                  className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1 text-[11px]"
                />
                {movType === "STOCK_IN" && (
                  <label className="flex items-center gap-1.5 text-[10px] text-[var(--text-muted)]">
                    <input type="checkbox" checked={movCogs} onChange={(e) => setMovCogs(e.target.checked)} />
                    Auto-record EXP_COGS outflow in Cashflow &amp; TCC
                  </label>
                )}
                <button
                  type="button"
                  onClick={() => void handleMoveStock()}
                  className="w-full rounded-lg bg-sky-500 py-1.5 text-[11px] font-semibold text-white hover:bg-sky-400"
                >
                  Apply Movement
                </button>
              </div>

              {/* Stock Movement History */}
              <div>
                <p className="mb-1 text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                  Stock In / Out History
                </p>
                <div className="max-h-32 space-y-1 overflow-y-auto text-[11px]">
                  {selected.movements.map((m) => (
                    <div key={m.id} className="flex items-center justify-between border-b border-[var(--border-subtle)]/50 pb-1">
                      <span className="truncate">
                        <span className={m.qty_delta >= 0 ? "text-emerald-400" : "text-rose-400"}>
                          {m.qty_delta >= 0 ? `+${m.qty_delta}` : m.qty_delta}
                        </span>{" "}
                        {m.movement_type}
                      </span>
                      <span className="font-mono text-[10px] text-[var(--text-muted)]">{m.balance_after} bal</span>
                    </div>
                  ))}
                </div>
              </div>
            </div>
          )}
        </aside>
      </div>

      {/* Add / Edit Item Modal */}
      {modalOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm">
          <div className="surface-card max-h-[90vh] w-full max-w-2xl overflow-y-auto rounded-2xl p-5">
            <div className="flex items-center justify-between border-b border-[var(--border-subtle)] pb-3">
              <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                {editId ? "Edit Stock Item" : "Add Warehouse Stock Item"}
              </h3>
              <button type="button" onClick={() => setModalOpen(false)}>
                <X className="h-4 w-4 text-[var(--text-muted)]" />
              </button>
            </div>

            <div className="mt-4 grid grid-cols-1 gap-3 text-xs sm:grid-cols-2">
              {/* Manual Picture Upload */}
              <div className="flex items-center gap-3 rounded-xl border border-dashed border-[var(--border-subtle)] p-3 sm:col-span-2">
                <div className="flex h-16 w-16 shrink-0 items-center justify-center overflow-hidden rounded-lg bg-[var(--bg-surface-elevated)]">
                  {imgB64 ? (
                    <img src={imgB64} alt="Preview" className="h-full w-full object-cover" />
                  ) : (
                    <ImagePlus className="h-6 w-6 text-[var(--text-muted)]" />
                  )}
                </div>
                <div className="flex-1">
                  <p className="font-semibold text-[var(--text-primary)]">Component / Material Picture</p>
                  <p className="text-[11px] text-[var(--text-muted)]">Upload manually (PNG, JPG, WebP). Stored offline inside Database/inventory_images/.</p>
                  <div className="mt-1.5 flex gap-2">
                    <button
                      type="button"
                      onClick={() => imgInputRef.current?.click()}
                      className="rounded-lg bg-sky-500/15 px-2.5 py-1 text-[11px] font-semibold text-sky-400"
                    >
                      Choose Picture
                    </button>
                    {(imgB64 || editId) && (
                      <button
                        type="button"
                        onClick={() => {
                          setImgB64(null);
                          setRemoveImg(true);
                        }}
                        className="rounded-lg border border-[var(--border-subtle)] px-2.5 py-1 text-[11px] text-[var(--text-muted)]"
                      >
                        Remove
                      </button>
                    )}
                  </div>
                  <input ref={imgInputRef} type="file" accept="image/png,image/jpeg,image/webp" className="hidden" onChange={(e) => void handlePickImage(e)} />
                </div>
              </div>

              <div>
                <label className="mb-1 block text-[var(--text-muted)]">Item Name *</label>
                <input value={name} onChange={(e) => setName(e.target.value)} className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5" />
              </div>
              <div>
                <label className="mb-1 block text-[var(--text-muted)]">SKU (auto if blank)</label>
                <input value={sku} onChange={(e) => setSku(e.target.value)} placeholder="SKU-COMP-0001" className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5 font-mono" />
              </div>
              <div>
                <label className="mb-1 block text-[var(--text-muted)]">Category</label>
                <select value={category} onChange={(e) => setCategory(e.target.value)} className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5">
                  {CATEGORIES.map((c) => <option key={c} value={c}>{c}</option>)}
                </select>
              </div>
              <div className="grid grid-cols-2 gap-2">
                <div>
                  <label className="mb-1 block text-[var(--text-muted)]">Quantity</label>
                  <input type="number" value={quantity} disabled={isSerialized && !editId} onChange={(e) => setQuantity(e.target.value)} className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5" />
                </div>
                <div>
                  <label className="mb-1 block text-[var(--text-muted)]">Unit</label>
                  <select value={unit} onChange={(e) => setUnit(e.target.value)} className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5">
                    {UNITS.map((u) => <option key={u} value={u}>{u}</option>)}
                  </select>
                </div>
              </div>
              <div>
                <label className="mb-1 block text-[var(--text-muted)]">Cost Price (RM)</label>
                <input type="number" step="0.01" value={costRm} onChange={(e) => setCostRm(e.target.value)} className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5" />
              </div>
              <div>
                <label className="mb-1 block text-[var(--text-muted)]">Selling Price (RM)</label>
                <input type="number" step="0.01" value={sellRm} onChange={(e) => setSellRm(e.target.value)} className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5" />
              </div>
              <div>
                <label className="mb-1 block text-[var(--text-muted)]">In-Stock Date *</label>
                <input type="date" value={inStockDate} onChange={(e) => setInStockDate(e.target.value)} className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5" />
              </div>
              <div className="grid grid-cols-2 gap-2">
                <div>
                  <label className="mb-1 block text-[var(--text-muted)]">Min Reorder Qty</label>
                  <input type="number" value={minStock} onChange={(e) => setMinStock(e.target.value)} className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5" />
                </div>
                <div>
                  <label className="mb-1 block text-[var(--text-muted)]">Bin / Rack</label>
                  <input value={binLocation} onChange={(e) => setBinLocation(e.target.value)} placeholder="A-02" className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5" />
                </div>
              </div>
              <div className="sm:col-span-2">
                <label className="mb-1 block text-[var(--text-muted)]">Preferred Supplier</label>
                <select value={supplierId} onChange={(e) => setSupplierId(e.target.value)} className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1.5">
                  <option value="">None</option>
                  {suppliers.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}
                </select>
              </div>

              {/* 3 Conditional Tracking Flags */}
              <div className="space-y-3 rounded-xl border border-[var(--border-subtle)] p-3 sm:col-span-2">
                <p className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                  Conditional Tracking Flags
                </p>

                <label className="flex items-center gap-2">
                  <input type="checkbox" checked={isBatch} onChange={(e) => setIsBatch(e.target.checked)} />
                  <span className="font-medium">Batch Tracked (<code>Batch = true</code>)</span>
                </label>
                {isBatch && (
                  <input
                    value={batchNumber}
                    onChange={(e) => setBatchNumber(e.target.value)}
                    placeholder="Batch Number (e.g. B26-12A) *"
                    className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-mono"
                  />
                )}

                <label className="flex items-center gap-2">
                  <input type="checkbox" checked={isPerishable} onChange={(e) => setIsPerishable(e.target.checked)} />
                  <span className="font-medium">Perishable Item (<code>perishable = true</code>)</span>
                </label>
                {isPerishable && (
                  <div className="grid grid-cols-2 gap-2">
                    <div>
                      <label className="mb-1 block text-[10px] text-[var(--text-muted)]">Manufacture Date *</label>
                      <input type="date" value={mfgDate} onChange={(e) => setMfgDate(e.target.value)} className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5" />
                    </div>
                    <div>
                      <label className="mb-1 block text-[10px] text-[var(--text-muted)]">Expired Date *</label>
                      <input type="date" value={expDate} onChange={(e) => setExpDate(e.target.value)} className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5" />
                    </div>
                  </div>
                )}

                <label className="flex items-center gap-2">
                  <input type="checkbox" checked={isSerialized} onChange={(e) => setIsSerialized(e.target.checked)} />
                  <span className="font-medium">Serialized Item (<code>serialized_item = true</code> — S/N tracking)</span>
                </label>
                {isSerialized && (
                  <textarea
                    rows={3}
                    value={serialsText}
                    onChange={(e) => setSerialsText(e.target.value)}
                    placeholder="Enter Serial Numbers (S/N), one per line or comma-separated (auto-sets stock qty)"
                    className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-mono text-xs"
                  />
                )}
              </div>
            </div>

            <div className="mt-4 flex justify-end gap-2">
              <button type="button" onClick={() => setModalOpen(false)} className="rounded-lg border border-[var(--border-subtle)] px-3 py-1.5 text-xs text-[var(--text-secondary)]">
                Cancel
              </button>
              <button type="button" onClick={() => void handleSaveItem()} className="rounded-lg bg-sky-500 px-4 py-1.5 text-xs font-semibold text-white hover:bg-sky-400">
                {editId ? "Save Changes" : "Create Item"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
