import React from "react";
import {
  BarChart3,
  Boxes,
  Cpu,
  Database,
  FileSpreadsheet,
  HardDrive,
  LayoutDashboard,
  ReceiptText,
  Settings,
  ShieldCheck,
  Sparkles,
  Table2,
  Users,
} from "lucide-react";
import type { NavSection, QosMode } from "../types/app";

export type SidebarNavId = NavSection | "xlsx_studio";

export interface SidebarProps {
  activeSection: SidebarNavId;
  onSelect: (section: NavSection) => void;
  companyName: string;
  ssmRegNo: string;
  databaseMode: string;
  templatesLinked: number;
  templatesTotal: number;
  testingMode: boolean;
  qosMode: QosMode;
  /** Preferred logo data URL prop. */
  logoDataUrl?: string | null;
  /** Backwards-compatible alias for logoDataUrl. */
  companyLogoUrl?: string | null;
  appVersion?: string;
  onOpenWhatsNew?: () => void;
  /** Optional custom handler when XLSX Studio is clicked; defaults to onSelect("xlsx-studio"). */
  onOpenXlsxStudio?: () => void;
  isXlsxStudioActive?: boolean;
  /** Optional hardware summary shown in Developer / Testing Mode card. */
  hardwareSummary?: string;
  /** Optional accelerator status shown in Developer / Testing Mode card. */
  acceleratorStatus?: string;
}

interface NavItem {
  id: NavSection;
  label: string;
  icon: React.ComponentType<{ className?: string }>;
  badge?: string;
}

function deriveCompanyInitials(companyName: string): string {
  const cleaned = companyName.trim();
  if (!cleaned) return "FD";
  const words = cleaned
    .replace(/[^a-zA-Z0-9\s]/g, " ")
    .split(/\s+/)
    .filter(Boolean);
  if (words.length === 0) return "FD";
  if (words.length === 1) return words[0].slice(0, 2).toUpperCase();
  return `${words[0][0]}${words[1][0]}`.toUpperCase();
}

export const Sidebar: React.FC<SidebarProps> = ({
  activeSection,
  onSelect,
  companyName,
  ssmRegNo,
  databaseMode,
  templatesLinked,
  templatesTotal,
  testingMode,
  qosMode,
  logoDataUrl,
  companyLogoUrl,
  appVersion = "1.1.1",
  onOpenWhatsNew,
  onOpenXlsxStudio,
  isXlsxStudioActive = false,
  hardwareSummary,
  acceleratorStatus,
}) => {
  const isGlass = qosMode === "full";
  const resolvedLogo = logoDataUrl ?? companyLogoUrl ?? null;
  const trimmedCompany = companyName.trim();
  const displayCompany = trimmedCompany || "FerroDesk";
  const companyInitials = deriveCompanyInitials(trimmedCompany);
  const displayVersion = appVersion.replace(/^v/i, "");

  const navItems: NavItem[] = [
    { id: "overview", label: "Overview", icon: LayoutDashboard },
    {
      id: "filings",
      label: "Business Filings",
      icon: FileSpreadsheet,
      badge: `${templatesLinked}/${templatesTotal}`,
    },
    {
      id: "claims",
      label: "Expense Claims",
      icon: ReceiptText,
      badge: "PDF",
    },
    {
      id: "warehouse",
      label: "Warehouse & Stock",
      icon: Boxes,
    },
    {
      id: "xlsx_studio",
      label: "GridCraft",
      icon: Table2,
      badge: "PRO",
    },
    { id: "cashflow", label: "Cashflow & TCC", icon: ShieldCheck, badge: "LHDN" },
    { id: "assets", label: "Fixed Assets", icon: HardDrive },
    { id: "customers", label: "Customers", icon: Users },
    {
      id: "analytics",
      label: "Analytics & AI",
      icon: BarChart3,
      badge: testingMode ? "AI" : undefined,
    },
    {
      id: "settings",
      label: "Settings",
      icon: Settings,
      badge: testingMode ? "DEV" : undefined,
    },
  ];

  const isStudioSelected =
    isXlsxStudioActive ||
    activeSection === "xlsx-studio" ||
    activeSection === "xlsx_studio";

  const handleNavClick = (id: NavSection) => {
    if ((id === "xlsx_studio" || id === "xlsx-studio") && onOpenXlsxStudio) {
      onOpenXlsxStudio();
      return;
    }
    onSelect(id);
  };

  return (
    <aside
      className={`relative z-10 flex h-full w-64 shrink-0 flex-col overflow-hidden select-none ${
        isGlass
          ? "window-glass-chrome rounded-2xl"
          : "glass-panel border-y-0 border-l-0"
      }`}
    >
      {/* Brand Header */}
      <div className="border-b border-[var(--border-subtle)] px-5 py-5">
        <div className="flex items-center gap-3">
          {resolvedLogo ? (
            <div className="flex h-10 w-10 shrink-0 items-center justify-center overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-white/95 p-1 shadow-lg shadow-sky-500/10 dark:bg-slate-900/90">
              <img
                src={resolvedLogo}
                alt={`${displayCompany} logo`}
                className="h-full w-full object-contain"
              />
            </div>
          ) : (
            <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-gradient-to-br from-sky-500 to-indigo-600 text-sm font-bold text-white shadow-lg shadow-sky-500/20">
              {companyInitials}
            </div>
          )}
          <div className="min-w-0">
            <h1 className="truncate text-sm font-semibold tracking-tight text-[var(--text-primary)]">
              FerroDesk
            </h1>
            <p className="truncate text-[11px] font-medium text-[var(--text-muted)]">
              Business Automation
            </p>
          </div>
        </div>
        <div className="mt-3 rounded-lg bg-[var(--bg-surface-elevated)] px-2.5 py-1.5">
          <p className="truncate text-[10px] font-medium uppercase tracking-wider text-[var(--text-muted)]">
            {displayCompany}
          </p>
          <p className="font-mono-num truncate text-[11px] text-[var(--text-secondary)]">
            {ssmRegNo.trim() || "Local Workspace"}
          </p>
        </div>
      </div>

      {/* Navigation */}
      <nav className="scroll-region-y flex-1 space-y-1 px-3 py-4">
        <p className="mb-2 px-2.5 text-[10px] font-semibold uppercase tracking-widest text-[var(--text-muted)]">
          Workspace
        </p>
        {navItems.map((item) => {
          const Icon = item.icon;
          const isActive =
            item.id === "xlsx_studio" || item.id === "xlsx-studio"
              ? isStudioSelected
              : !isStudioSelected && activeSection === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => handleNavClick(item.id)}
              className={`group flex w-full items-center justify-between rounded-xl px-3 py-2.5 text-left text-sm font-medium transition-colors ${
                isActive
                  ? "bg-sky-500/15 text-sky-600 ring-1 ring-sky-500/35 dark:bg-sky-400/12 dark:text-sky-300"
                  : "text-[var(--text-secondary)] hover:bg-[var(--bg-surface-elevated)] hover:text-[var(--text-primary)]"
              }`}
            >
              <span className="flex items-center gap-3">
                <Icon
                  className={`h-4 w-4 transition-colors ${
                    isActive
                      ? "text-sky-600 dark:text-sky-400"
                      : "text-[var(--text-muted)] group-hover:text-[var(--text-primary)]"
                  }`}
                />
                {item.label}
              </span>
              {item.badge && (
                <span
                  className={`rounded-md px-1.5 py-0.5 text-[10px] font-semibold tracking-wide ${
                    isActive
                      ? "bg-sky-500/20 text-sky-700 dark:text-sky-200"
                      : "bg-[var(--bg-surface-elevated)] text-[var(--text-muted)]"
                  }`}
                >
                  {item.badge}
                </span>
              )}
            </button>
          );
        })}
      </nav>

      {/* Bottom Status — full hardware card in Testing Mode, friendly pill otherwise */}
      <div className="space-y-2.5 border-t border-[var(--border-subtle)] p-3.5">
        {testingMode ? (
          <div className="surface-elevated space-y-2 rounded-xl p-3">
            <div className="flex items-center gap-2">
              <Database className="h-3.5 w-3.5 text-emerald-500" />
              <span className="truncate text-[11px] font-medium text-[var(--text-primary)]">
                {databaseMode}
              </span>
            </div>
            <div className="flex items-center gap-2">
              <Cpu className="h-3.5 w-3.5 text-sky-500" />
              <span className="truncate text-[11px] text-[var(--text-secondary)]">
                {hardwareSummary || "Hardware Probe Active"}
              </span>
            </div>
            <div className="flex items-center justify-between pt-0.5">
              <span className="inline-flex items-center gap-1.5 text-[10px] font-semibold text-emerald-600 dark:text-emerald-400">
                <span className="h-1.5 w-1.5 rounded-full bg-emerald-500" />
                {acceleratorStatus || "AI Runtime Ready"}
              </span>
              <span className="font-mono-num rounded bg-amber-500/20 px-1.5 py-0.5 text-[10px] font-semibold text-amber-600 dark:text-amber-400">
                DEV
              </span>
            </div>
          </div>
        ) : (
          <div
            className="flex items-center gap-2 rounded-full border border-emerald-500/30 bg-emerald-500/10 px-3 py-2"
            title="Your business data is saved safely on this computer"
          >
            <span className="h-2 w-2 shrink-0 rounded-full bg-emerald-500 shadow-[0_0_6px_rgba(16,185,129,0.7)]" />
            <span className="truncate text-[11px] font-semibold text-emerald-700 dark:text-emerald-300">
              Local Storage Connected
            </span>
          </div>
        )}

        {/* Clickable v1.1.1 • What's New Footer Pill */}
        <button
          type="button"
          onClick={() => onOpenWhatsNew?.()}
          title="View FerroDesk What's New & Release Notes"
          className="flex w-full items-center justify-between rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/70 px-3 py-1.5 text-[11px] font-medium text-[var(--text-secondary)] transition-colors hover:border-sky-500/35 hover:bg-sky-500/10 hover:text-sky-700 dark:hover:text-sky-300"
        >
          <span className="inline-flex items-center gap-1.5">
            <Sparkles className="h-3 w-3 text-sky-500" />
            <span className="font-mono-num font-semibold text-[var(--text-primary)]">
              v{displayVersion}
            </span>
            <span className="text-[var(--text-muted)]">•</span>
            <span>What&apos;s New</span>
          </span>
        </button>
      </div>
    </aside>
  );
};
