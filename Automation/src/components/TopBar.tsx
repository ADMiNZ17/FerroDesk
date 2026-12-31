import React from "react";
import { Plus, RefreshCw } from "lucide-react";
import type {
  ActivityState,
  JobProgressEvent,
  NavSection,
  QosMode,
} from "../types/app";

export type TopBarSectionId = NavSection | "xlsx_studio";

export interface TopBarProps {
  activeSection: TopBarSectionId;
  activityState: ActivityState;
  activeJob: JobProgressEvent | null;
  onOpenJobs: () => void;
  onSyncDatabase: () => void;
  syncing: boolean;
  onNewFiling: () => void;
  qosMode: QosMode;
  testingMode: boolean;
  /** Optional short company name for breadcrumb; defaults to "FerroDesk". */
  companyShortName?: string;
}

const XLSX_STUDIO_META = {
  title: "GridCraft Spreadsheet Studio",
  subtitle: "Powered by GridCraft architecture (MIT/Apache-2.0), direct Excel launch & SQLite sync",
};

const SECTION_META: Record<TopBarSectionId, { title: string; subtitle: string }> = {
  overview: {
    title: "Executive Overview",
    subtitle: "Workspace health, revenue snapshot & TCC compliance readiness",
  },
  filings: {
    title: "Business Filings",
    subtitle: "Linked Excel templates (QT, INV, LO, SO Itemized, SO Package & Claim Form)",
  },
  claims: {
    title: "Expense Claims & PDF Tally",
    subtitle: "Auto-detect submitted claim_form.pdf, verify math tallies & post to LHDN TCC",
  },
  warehouse: {
    title: "Warehouse & Stock Inventory",
    subtitle: "Components, materials, photos, Batch tracking, Perishable Mfg/Exp & Serial S/N",
  },
  "xlsx-studio": XLSX_STUDIO_META,
  xlsx_studio: XLSX_STUDIO_META,
  cashflow: {
    title: "Cashflow & Malaysia TCC",
    subtitle: "LHDN Form B ledger, Section 33 allowable expenses & 7-year audit trail",
  },
  assets: {
    title: "Fixed Asset Register",
    subtitle: "Purchases, disposals & LHDN Schedule 3 Capital Allowance tracking",
  },
  customers: {
    title: "Customers & Suppliers",
    subtitle: "Directory with MyInvois TIN/BRN & payment term readiness",
  },
  analytics: {
    title: "Analytics & Hybrid AI",
    subtitle: "Multi-vendor Local AI (OpenVINO / CUDA / Lemonade) & Cloud AI engine",
  },
  settings: {
    title: "Settings",
    subtitle: "Accessibility, App QoS, AI models & Testing Mode",
  },
};

/** Friendly, jargon-free overrides shown when Testing Mode is OFF (non-IT users). */
const SECTION_META_FRIENDLY: Partial<
  Record<TopBarSectionId, { title: string; subtitle: string }>
> = {
  analytics: {
    title: "Analytics & AI Assistant",
    subtitle: "Business insights, charts & your smart AI helper",
  },
  settings: {
    title: "Settings",
    subtitle: "Appearance, accessibility, window view & AI assistant",
  },
};

function getRibbonBackground(state: ActivityState): string {
  switch (state) {
    case "aiRunningLocal":
      return "var(--aurora-ribbon-local)";
    case "aiRunningCloud":
      return "var(--aurora-ribbon-cloud)";
    case "documentGenerating":
      return "var(--aurora-ribbon-doc)";
    case "databaseSyncOrBackup":
      return "var(--aurora-ribbon-db)";
    default:
      return "transparent";
  }
}

function getPillLabel(
  state: ActivityState,
  job: JobProgressEvent | null,
  testingMode: boolean
): string {
  if (state === "idle" || !job) {
    return testingMode ? "System Ready • Local AI Idle" : "System Ready";
  }
  switch (state) {
    case "aiRunningLocal":
      return testingMode
        ? `AI Running (${job.accelerator})`
        : "AI Assistant Working...";
    case "aiRunningCloud":
      return testingMode
        ? `AI Deep Analysis (Cloud API)`
        : "AI Assistant Working...";
    case "documentGenerating":
      return `Generating .xlsx & PDF...`;
    case "databaseSyncOrBackup":
      return `Syncing Database / Backup...`;
  }
}

export const TopBar: React.FC<TopBarProps> = ({
  activeSection,
  activityState,
  activeJob,
  onOpenJobs,
  onSyncDatabase,
  syncing,
  onNewFiling,
  qosMode,
  testingMode,
  companyShortName,
}) => {
  const meta =
    (!testingMode && SECTION_META_FRIENDLY[activeSection]) ||
    SECTION_META[activeSection] ||
    SECTION_META.overview;
  const isGlass = qosMode === "full";
  const isRunning = activityState !== "idle" && activeJob !== null;
  const brandLabel = companyShortName?.trim() || "FerroDesk";

  return (
    <header
      className={`relative z-20 shrink-0 ${
        isGlass
          ? "window-glass-chrome overflow-hidden rounded-2xl"
          : "glass-panel border-x-0 border-t-0"
      }`}
    >
      {/* GPU-Composited Aurora Top Ribbon — Only animates while a job is running */}
      <div className="pointer-events-none absolute inset-x-0 top-0 h-[3px] overflow-hidden">
        {isRunning && (
          <div
            className="animate-aurora h-full w-[180%]"
            style={{ background: getRibbonBackground(activityState) }}
          />
        )}
      </div>

      <div className="flex items-center justify-between gap-4 px-6 py-3.5">
        {/* Title & Breadcrumb */}
        <div className="min-w-0">
          <div className="flex items-center gap-2 text-[11px] font-medium text-[var(--text-muted)]">
            <span className="truncate">{brandLabel}</span>
            <span>/</span>
            <span className="text-[var(--accent-primary)]">{meta.title}</span>
          </div>
          <h2 className="truncate text-lg font-semibold tracking-tight text-[var(--text-primary)]">
            {meta.title}
          </h2>
        </div>

        {/* Right Controls */}
        <div className="flex shrink-0 items-center gap-2.5">
          {/* Live Background Activity Pill */}
          <button
            type="button"
            onClick={onOpenJobs}
            className={`relative flex items-center gap-2.5 overflow-hidden rounded-full border px-3.5 py-1.5 text-xs font-medium transition-colors ${
              isRunning
                ? activityState === "aiRunningLocal"
                  ? "border-emerald-500/45 bg-emerald-500/10 text-emerald-600 dark:text-emerald-300"
                  : activityState === "aiRunningCloud"
                    ? "border-indigo-500/45 bg-indigo-500/10 text-indigo-600 dark:text-indigo-300"
                    : activityState === "documentGenerating"
                      ? "border-sky-500/45 bg-sky-500/10 text-sky-600 dark:text-sky-300"
                      : "border-amber-500/45 bg-amber-500/10 text-amber-600 dark:text-amber-300"
                : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] text-[var(--text-secondary)] hover:border-[var(--border-active)]"
            }`}
            title={
              testingMode
                ? "View background jobs & test animations"
                : "View background tasks"
            }
          >
            {/* Indicator graphic */}
            {!isRunning && (
              <span className="h-2 w-2 rounded-full bg-emerald-500" />
            )}

            {isRunning && activityState === "documentGenerating" && (
              <span className="relative flex h-4 w-4 items-center justify-center">
                <span className="animate-orbit absolute inset-0 rounded-full border-2 border-sky-400/30 border-t-sky-400" />
                <span className="animate-orbit-reverse absolute inset-1 rounded-full border-2 border-indigo-400/30 border-b-indigo-400" />
              </span>
            )}

            {isRunning && activityState === "databaseSyncOrBackup" && (
              <span className="relative flex h-3 w-3 items-center justify-center">
                <span className="animate-glow-pulse absolute inset-0 rounded-full bg-amber-400/60" />
                <span className="relative h-1.5 w-1.5 rounded-full bg-amber-500" />
              </span>
            )}

            {isRunning &&
              (activityState === "aiRunningLocal" ||
                activityState === "aiRunningCloud") && (
                <span className="relative flex h-3 w-3 items-center justify-center">
                  <span
                    className={`animate-glow-pulse absolute -inset-1 rounded-full ${
                      activityState === "aiRunningLocal"
                        ? "bg-emerald-400/50"
                        : "bg-indigo-400/50"
                    }`}
                  />
                  <span
                    className={`relative h-2 w-2 rounded-full ${
                      activityState === "aiRunningLocal"
                        ? "bg-emerald-400"
                        : "bg-indigo-400"
                    }`}
                  />
                </span>
              )}

            <span className="whitespace-nowrap">
              {getPillLabel(activityState, activeJob, testingMode)}
            </span>

            {isRunning && activeJob && (
              <span className="font-mono-num rounded-full bg-black/15 px-1.5 py-0.5 text-[10px] font-semibold dark:bg-white/15">
                {activeJob.progress_pct}%
              </span>
            )}
          </button>

          {/* Database Refresh / Sync & Tally Button */}
          <button
            type="button"
            disabled={syncing}
            onClick={onSyncDatabase}
            className="flex h-9 w-9 items-center justify-center rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] text-[var(--text-secondary)] transition-colors hover:border-amber-500/45 hover:text-amber-400 disabled:opacity-50"
            aria-label="Sync and check database integrity"
            title={
              testingMode
                ? "Refresh, verify SQLite & tally workspace files"
                : "Refresh and sync workspace files"
            }
          >
            <RefreshCw className={`h-4 w-4 ${syncing ? "animate-spin text-amber-400" : ""}`} />
          </button>

          {/* Quick + New Filing CTA */}
          <button
            type="button"
            onClick={onNewFiling}
            className="inline-flex items-center gap-1.5 rounded-xl bg-sky-600 px-3.5 py-2 text-xs font-semibold text-white shadow-sm shadow-sky-600/25 transition-colors hover:bg-sky-500"
          >
            <Plus className="h-3.5 w-3.5" />
            New Filing
          </button>
        </div>
      </div>
    </header>
  );
};
