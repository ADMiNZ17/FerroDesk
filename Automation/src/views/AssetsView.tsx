import React, { useState } from "react";
import {
  Archive,
  Cpu,
  ExternalLink,
  HardDrive,
  Package,
  Plus,
  Trash2,
  Wrench,
} from "lucide-react";
import { deleteFixedAsset, formatRM, openWorkspaceFile } from "../lib/tauri";
import { AssetDisposeModal, AssetPurchaseModal } from "../components/AssetModals";
import type { DashboardSnapshot, FixedAssetRecord } from "../types/app";

interface AssetsViewProps {
  dashboard: DashboardSnapshot;
  onRefresh: () => void;
  onNotify: (msg: string, isError?: boolean) => void;
}

const SCHEDULE_3_RATES = [
  { name: "ICT / Computer Equipment", code: "ICT_COMPUTER", ia: "20%", aa: "40%", note: "Laptops, servers, workstations", icon: Cpu },
  { name: "General Plant & Tools", code: "GENERAL_PLANT", ia: "20%", aa: "14%", note: "Soldering stations, diagnostic gear", icon: Wrench },
  { name: "Office Equipment & Furniture", code: "OFFICE_EQUIPMENT", ia: "20%", aa: "10%", note: "Printers, desks, shelving", icon: HardDrive },
  { name: "Small Value Assets (≤ RM 2,000)", code: "SMALL_VALUE_ASSET", ia: "100%", aa: "—", note: "Immediate claim (RM 20k annual cap)", icon: Package },
];

export const AssetsView: React.FC<AssetsViewProps> = ({
  dashboard,
  onRefresh,
  onNotify,
}) => {
  const [purchaseOpen, setPurchaseOpen] = useState(false);
  const [disposeTarget, setDisposeTarget] = useState<FixedAssetRecord | null>(null);

  const localOrders = dashboard.documents.filter((d) => d.doc_type === "LO");
  const totalCost = dashboard.fixed_assets.reduce((s, a) => s + a.purchase_cost_sen, 0);
  const totalCa = dashboard.fixed_assets.reduce((s, a) => s + a.accumulated_ca_sen, 0);
  const totalResidual = dashboard.fixed_assets
    .filter((a) => a.status === "ACTIVE")
    .reduce((s, a) => s + a.residual_exp_sen, 0);
  const netBalAdj = dashboard.fixed_assets.reduce(
    (s, a) => s + (a.balancing_adj_sen ?? 0),
    0
  );

  const handleDelete = async (asset: FixedAssetRecord) => {
    try {
      await deleteFixedAsset(asset.id);
      onNotify(`Deleted asset ${asset.asset_code}`);
      onRefresh();
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), true);
    }
  };

  return (
    <div className="space-y-6">
      {/* Header & KPIs */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h3 className="text-sm font-semibold text-[var(--text-primary)]">
            Fixed Asset Purchase & Disposal Register
          </h3>
          <p className="text-xs text-[var(--text-muted)]">
            Automatic Malaysia LHDN Schedule 3 Capital Allowance & Balancing Charge / Allowance
          </p>
        </div>
        <button
          type="button"
          onClick={() => setPurchaseOpen(true)}
          className="inline-flex items-center gap-1.5 rounded-xl bg-indigo-600 px-3.5 py-2 text-xs font-semibold text-white shadow-sm hover:bg-indigo-500"
        >
          <Plus className="h-3.5 w-3.5" />
          Purchase Asset
        </button>
      </div>

      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-4">
        <div className="surface-card rounded-2xl p-4">
          <p className="text-xs text-[var(--text-muted)]">Total Asset Cost</p>
          <p className="font-mono-num mt-1.5 text-xl font-bold text-[var(--text-primary)]">
            {formatRM(totalCost)}
          </p>
        </div>
        <div className="surface-card rounded-2xl p-4">
          <p className="text-xs text-[var(--text-muted)]">Accumulated CA Claimed</p>
          <p className="font-mono-num mt-1.5 text-xl font-bold text-sky-400">
            {formatRM(totalCa)}
          </p>
        </div>
        <div className="surface-card rounded-2xl p-4">
          <p className="text-xs text-[var(--text-muted)]">Active Residual Exp. (TWDV)</p>
          <p className="font-mono-num mt-1.5 text-xl font-bold text-emerald-500">
            {formatRM(totalResidual)}
          </p>
        </div>
        <div className="surface-card rounded-2xl p-4">
          <p className="text-xs text-[var(--text-muted)]">Net Balancing Adj.</p>
          <p
            className={`font-mono-num mt-1.5 text-xl font-bold ${
              netBalAdj > 0
                ? "text-amber-400"
                : netBalAdj < 0
                  ? "text-emerald-500"
                  : "text-[var(--text-primary)]"
            }`}
          >
            {netBalAdj > 0 ? "+" : ""}
            {formatRM(netBalAdj)}
          </p>
        </div>
      </div>

      {/* Fixed Asset Register Table */}
      <div className="surface-card overflow-hidden rounded-2xl">
        <div className="border-b border-[var(--border-subtle)] px-5 py-4">
          <h3 className="text-sm font-semibold text-[var(--text-primary)]">
            Asset Records ({dashboard.fixed_assets.length})
          </h3>
        </div>

        {dashboard.fixed_assets.length === 0 ? (
          <div className="flex flex-col items-center justify-center px-6 py-12 text-center">
            <HardDrive className="h-7 w-7 text-[var(--text-muted)]" />
            <p className="mt-2.5 text-sm font-semibold text-[var(--text-primary)]">
              No fixed assets recorded yet
            </p>
            <p className="mt-1 max-w-md text-xs text-[var(--text-muted)]">
              Click <strong>Purchase Asset</strong> to log tools, laptops, or equipment with automatic Schedule 3 IA/AA tracking.
            </p>
          </div>
        ) : (
          <div className="scroll-region-x">
            <table className="w-full text-left text-xs">
              <thead className="bg-[var(--bg-surface-elevated)] text-[11px] uppercase tracking-wider text-[var(--text-muted)]">
                <tr>
                  <th className="px-4 py-3 font-semibold">Code</th>
                  <th className="px-4 py-3 font-semibold">Asset Name</th>
                  <th className="px-4 py-3 font-semibold">Class (IA/AA)</th>
                  <th className="px-4 py-3 font-semibold">Purchased</th>
                  <th className="px-4 py-3 text-right font-semibold">Cost</th>
                  <th className="px-4 py-3 text-right font-semibold">Claimed CA</th>
                  <th className="px-4 py-3 text-right font-semibold">Residual</th>
                  <th className="px-4 py-3 font-semibold">Status</th>
                  <th className="px-4 py-3 text-right font-semibold">Actions</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--border-subtle)]">
                {dashboard.fixed_assets.map((asset) => (
                  <tr
                    key={asset.id}
                    className="transition-colors hover:bg-[var(--bg-surface-elevated)]/60"
                  >
                    <td className="font-mono-num whitespace-nowrap px-4 py-3 font-semibold text-[var(--text-primary)]">
                      {asset.asset_code}
                    </td>
                    <td className="whitespace-nowrap px-4 py-3 font-medium text-[var(--text-primary)]">
                      {asset.asset_name}
                    </td>
                    <td className="whitespace-nowrap px-4 py-3 text-[var(--text-secondary)]">
                      {asset.asset_class} ({asset.initial_allowance_pct}%/{asset.annual_allowance_pct}%)
                    </td>
                    <td className="font-mono-num whitespace-nowrap px-4 py-3 text-[var(--text-secondary)]">
                      {asset.purchase_date}
                    </td>
                    <td className="font-mono-num whitespace-nowrap px-4 py-3 text-right font-semibold text-[var(--text-primary)]">
                      {formatRM(asset.purchase_cost_sen)}
                    </td>
                    <td className="font-mono-num whitespace-nowrap px-4 py-3 text-right text-sky-400">
                      {formatRM(asset.accumulated_ca_sen)}
                    </td>
                    <td className="font-mono-num whitespace-nowrap px-4 py-3 text-right text-emerald-500">
                      {formatRM(asset.residual_exp_sen)}
                    </td>
                    <td className="whitespace-nowrap px-4 py-3">
                      <span
                        className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                          asset.status === "ACTIVE"
                            ? "bg-emerald-500/15 text-emerald-500"
                            : "bg-amber-500/15 text-amber-400"
                        }`}
                      >
                        {asset.status}
                      </span>
                    </td>
                    <td className="whitespace-nowrap px-4 py-3 text-right">
                      <div className="inline-flex items-center gap-1.5">
                        {asset.receipt_path && (
                          <button
                            type="button"
                            onClick={() =>
                              void openWorkspaceFile(asset.receipt_path!).catch((err) =>
                                onNotify(String(err), true)
                              )
                            }
                            className="rounded bg-emerald-500/15 p-1 text-emerald-400 hover:bg-emerald-500/25"
                            title="Open receipt"
                          >
                            <ExternalLink className="h-3.5 w-3.5" />
                          </button>
                        )}
                        {asset.status === "ACTIVE" && (
                          <button
                            type="button"
                            onClick={() => setDisposeTarget(asset)}
                            className="inline-flex items-center gap-1 rounded bg-amber-500/15 px-2 py-1 text-[10px] font-semibold text-amber-400 hover:bg-amber-500/25"
                          >
                            <Archive className="h-3 w-3" />
                            Dispose
                          </button>
                        )}
                        <button
                          type="button"
                          onClick={() => void handleDelete(asset)}
                          className="rounded p-1 text-[var(--text-muted)] hover:bg-rose-500/15 hover:text-rose-500"
                          title="Delete asset"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>

      {/* Schedule 3 Reference Cards */}
      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-4">
        {SCHEDULE_3_RATES.map((item) => {
          const Icon = item.icon;
          return (
            <div key={item.code} className="surface-card rounded-2xl p-4">
              <div className="flex items-center gap-2.5">
                <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-indigo-500/15 text-indigo-400">
                  <Icon className="h-4 w-4" />
                </div>
                <p className="text-xs font-semibold text-[var(--text-primary)]">
                  {item.name}
                </p>
              </div>
              <div className="font-mono-num mt-3 flex items-center gap-3 text-sm font-bold text-[var(--text-primary)]">
                <span>IA: {item.ia}</span>
                <span className="text-[var(--text-muted)]">|</span>
                <span className="text-sky-400">AA: {item.aa}</span>
              </div>
              <p className="mt-1.5 text-[11px] text-[var(--text-muted)]">
                {item.note}
              </p>
            </div>
          );
        })}
      </div>

      <AssetPurchaseModal
        open={purchaseOpen}
        onClose={() => setPurchaseOpen(false)}
        contacts={dashboard.contacts}
        localOrders={localOrders}
        onSaved={(asset) => {
          onNotify(`Added asset ${asset.asset_code}: ${asset.asset_name}`);
          onRefresh();
        }}
      />

      <AssetDisposeModal
        asset={disposeTarget}
        onClose={() => setDisposeTarget(null)}
        onDisposed={(asset) => {
          onNotify(`${asset.asset_code} marked ${asset.status}`);
          onRefresh();
        }}
      />
    </div>
  );
};
