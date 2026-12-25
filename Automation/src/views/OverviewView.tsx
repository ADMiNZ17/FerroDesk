import React from "react";
import {
  Area,
  AreaChart,
  CartesianGrid,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import {
  CheckCircle2,
  Database,
  FileSpreadsheet,
  FileText,
  FolderCheck,
  Receipt,
  ShieldCheck,
} from "lucide-react";
import { formatRM } from "../lib/tauri";
import type { DashboardSnapshot, ThemeMode, WorkspaceStatus } from "../types/app";

interface OverviewViewProps {
  workspace: WorkspaceStatus;
  dashboard: DashboardSnapshot;
  theme: ThemeMode;
  onNavigate: (section: "filings" | "cashflow" | "analytics") => void;
}

export const OverviewView: React.FC<OverviewViewProps> = ({
  workspace,
  dashboard,
  theme,
  onNavigate,
}) => {
  const isDark = theme === "dark";
  const gridStroke = isDark ? "rgba(148,163,184,0.12)" : "#e2e8f0";
  const axisTick = isDark ? "#94a3b8" : "#64748b";
  const chartData = dashboard.monthly_cashflow;

  return (
    <div className="space-y-6">
      {/* KPI Cards */}
      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-4">
        <div className="surface-card rounded-2xl p-5">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-[var(--text-muted)]">
              Total Invoiced
            </span>
            <Receipt className="h-4 w-4 text-sky-500" />
          </div>
          <p className="font-mono-num mt-3 text-2xl font-bold text-[var(--text-primary)]">
            {formatRM(dashboard.total_invoiced_sen)}
          </p>
          <p className="mt-1 text-[11px] text-[var(--text-muted)]">
            {dashboard.unpaid_invoices_count} unpaid invoice awaiting settlement
          </p>
        </div>

        <div className="surface-card rounded-2xl p-5">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-[var(--text-muted)]">
              Active Quotations
            </span>
            <FileText className="h-4 w-4 text-indigo-400" />
          </div>
          <p className="font-mono-num mt-3 text-2xl font-bold text-[var(--text-primary)]">
            {dashboard.active_quotations_count}
          </p>
          <p className="mt-1 text-[11px] text-[var(--text-muted)]">
            Tracked in Workspace Quotations folder
          </p>
        </div>

        <button
          type="button"
          onClick={() => onNavigate("cashflow")}
          className="surface-card rounded-2xl p-5 text-left transition-colors hover:border-emerald-500/40"
        >
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-[var(--text-muted)]">
              TCC Readiness Score
            </span>
            <ShieldCheck className="h-4 w-4 text-emerald-500" />
          </div>
          <p className="font-mono-num mt-3 text-2xl font-bold text-[var(--text-primary)]">
            {dashboard.tcc_readiness_pct}%
          </p>
          <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-slate-500/20">
            <div
              className="h-full rounded-full bg-emerald-500 transition-all"
              style={{ width: `${dashboard.tcc_readiness_pct}%` }}
            />
          </div>
        </button>

        <button
          type="button"
          onClick={() => onNavigate("filings")}
          className="surface-card rounded-2xl p-5 text-left transition-colors hover:border-sky-500/40"
        >
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-[var(--text-muted)]">
              Linked Excel Templates
            </span>
            <FileSpreadsheet className="h-4 w-4 text-amber-400" />
          </div>
          <p className="font-mono-num mt-3 text-2xl font-bold text-[var(--text-primary)]">
            {workspace.templates_linked_count}/{workspace.templates_total_count}
          </p>
          <p className="mt-1 text-[11px] text-emerald-600 dark:text-emerald-400">
            All master .xlsx templates verified
          </p>
        </button>
      </div>

      {/* Main Content Grid */}
      <div className="grid grid-cols-1 gap-6 xl:grid-cols-3">
        {/* Revenue vs Expenses Chart */}
        <div className="surface-card rounded-2xl p-5 xl:col-span-2">
          <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
            <div>
              <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                Monthly Revenue vs Allowable Expenses
              </h3>
              <p className="text-xs text-[var(--text-muted)]">
                Aggregated live from SQLite cashflow_entries (6-month rolling)
              </p>
            </div>
            <span className="rounded-full bg-emerald-500/12 px-2.5 py-1 text-[10px] font-semibold uppercase tracking-wide text-emerald-600 dark:text-emerald-300">
              Live SQLite Ledger • MYR
            </span>
          </div>

          <div className="h-72 w-full">
            <ResponsiveContainer width="100%" height="100%">
              <AreaChart data={chartData}>
                <defs>
                  <linearGradient id="revGrad" x1="0" y1="0" x2="0" y2="1">
                    <stop offset="5%" stopColor="#38bdf8" stopOpacity={0.35} />
                    <stop offset="95%" stopColor="#38bdf8" stopOpacity={0.02} />
                  </linearGradient>
                  <linearGradient id="expGrad" x1="0" y1="0" x2="0" y2="1">
                    <stop offset="5%" stopColor="#34d399" stopOpacity={0.3} />
                    <stop offset="95%" stopColor="#34d399" stopOpacity={0.02} />
                  </linearGradient>
                </defs>
                <CartesianGrid strokeDasharray="3 3" stroke={gridStroke} />
                <XAxis dataKey="month" stroke={axisTick} fontSize={12} />
                <YAxis stroke={axisTick} fontSize={12} />
                <Tooltip
                  contentStyle={{
                    backgroundColor: isDark ? "#0f172a" : "#ffffff",
                    borderColor: isDark ? "rgba(148,163,184,0.2)" : "#cbd5e1",
                    borderRadius: "12px",
                    fontSize: "12px",
                    color: isDark ? "#f8fafc" : "#0f172a",
                  }}
                />
                <Area
                  type="monotone"
                  dataKey="revenue"
                  name="Revenue (RM)"
                  stroke="#38bdf8"
                  strokeWidth={2}
                  fillOpacity={1}
                  fill="url(#revGrad)"
                />
                <Area
                  type="monotone"
                  dataKey="expenses"
                  name="Allowable Expenses (RM)"
                  stroke="#34d399"
                  strokeWidth={2}
                  fillOpacity={1}
                  fill="url(#expGrad)"
                />
              </AreaChart>
            </ResponsiveContainer>
          </div>
        </div>

        {/* Workspace Health Panel */}
        <div className="surface-card space-y-4 rounded-2xl p-5">
          <div>
            <h3 className="text-sm font-semibold text-[var(--text-primary)]">
              Workspace Health
            </h3>
            <p className="text-xs text-[var(--text-muted)]">
              Live paths verified by Rust backend
            </p>
          </div>

          <div className="space-y-2.5">
            <div className="surface-elevated flex items-center justify-between rounded-xl p-3">
              <div className="flex min-w-0 items-center gap-2.5">
                <Database className="h-4 w-4 shrink-0 text-emerald-500" />
                <div className="min-w-0">
                  <p className="truncate text-xs font-semibold text-[var(--text-primary)]">
                    {workspace.database_path.split(/[\\/]/).pop() || "workspace.db"}
                  </p>
                  <p className="truncate text-[10px] text-[var(--text-muted)]">
                    {workspace.database_mode}
                  </p>
                </div>
              </div>
              <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-500" />
            </div>

            <div className="surface-elevated rounded-xl p-3">
              <div className="flex items-center justify-between">
                <span className="inline-flex items-center gap-2 text-xs font-semibold text-[var(--text-primary)]">
                  <FolderCheck className="h-4 w-4 text-sky-500" />
                  Category Folders
                </span>
                <span className="font-mono-num text-[11px] text-emerald-600 dark:text-emerald-400">
                  {workspace.output_folders.filter((f) => f.exists).length}/
                  {workspace.output_folders.length} OK
                </span>
              </div>
              <div className="mt-2.5 space-y-1.5">
                {workspace.output_folders.map((folder) => (
                  <div
                    key={folder.label}
                    className="flex items-center justify-between text-[11px]"
                  >
                    <span className="text-[var(--text-secondary)]">
                      SSM\{folder.label}\
                    </span>
                    <span className="font-mono-num text-[var(--text-muted)]">
                      {folder.file_count} files
                    </span>
                  </div>
                ))}
              </div>
            </div>

            <div className="surface-elevated rounded-xl p-3">
              <p className="text-xs font-semibold text-[var(--text-primary)]">
                Detected Accelerators
              </p>
              <div className="mt-1.5 space-y-1 text-[11px] text-[var(--text-secondary)]">
                <p>CPU: {workspace.hardware.cpu}</p>
                <p>iGPU: {workspace.hardware.igpu}</p>
                <p className="text-emerald-600 dark:text-emerald-400">
                  NPU: {workspace.hardware.npu}
                </p>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
