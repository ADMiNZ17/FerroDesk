import React, { useEffect, useState } from "react";
import {
  Calendar,
  Compass,
  Cpu,
  History,
  Layers,
  Sparkles,
  Wrench,
  X,
} from "lucide-react";
import {
  APP_RELEASES,
  CURRENT_APP_VERSION,
  VERSION_SCHEME_FORMULA,
  VERSION_SCHEME_LEGEND,
  type ReleaseCategory,
  type ReleaseEntry,
} from "../data/versions";

export type WhatsNewFilter = "all" | ReleaseCategory;

export interface WhatsNewModalProps {
  open?: boolean;
  currentVersion?: string;
  onClose: () => void;
  reducedMotion?: boolean;
}

const FILTER_TABS: {
  id: WhatsNewFilter;
  label: string;
  icon: React.ComponentType<{ className?: string }>;
}[] = [
  { id: "all", label: "All", icon: Sparkles },
  { id: "frameworks", label: "Frameworks", icon: Cpu },
  { id: "ui_ux", label: "UI & UX", icon: Layers },
  { id: "fixes_qos", label: "QoS & Fixes", icon: Wrench },
];

export const WhatsNewModal: React.FC<WhatsNewModalProps> = ({
  open = true,
  currentVersion = CURRENT_APP_VERSION,
  onClose,
  reducedMotion = false,
}) => {
  const [selectedVersion, setSelectedVersion] = useState<string>(
    APP_RELEASES[0]?.version ?? currentVersion
  );
  const [activeFilter, setActiveFilter] = useState<WhatsNewFilter>("all");

  useEffect(() => {
    if (!open) return;
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        onClose();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [open, onClose]);

  if (!open) return null;

  const normalizedInstalled = currentVersion.replace(/^v/i, "");
  const activeRelease: ReleaseEntry | undefined =
    APP_RELEASES.find((r) => r.version === selectedVersion) ?? APP_RELEASES[0];

  const showFrameworks =
    activeFilter === "all" || activeFilter === "frameworks";
  const showUiUx = activeFilter === "all" || activeFilter === "ui_ux";
  const showFixesQos = activeFilter === "all" || activeFilter === "fixes_qos";

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/60 p-4 backdrop-blur-sm"
      role="dialog"
      aria-modal="true"
      aria-labelledby="whats-new-modal-title"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        className={`glass-panel window-glass-chrome flex max-h-[88vh] w-full max-w-4xl flex-col overflow-hidden rounded-2xl shadow-2xl ${
          reducedMotion ? "" : "transition-all duration-200"
        }`}
      >
        {/* Modal Header */}
        <div className="flex items-start justify-between gap-4 border-b border-[var(--border-subtle)] px-6 py-4">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2.5">
              <div className="flex h-8 w-8 items-center justify-center rounded-xl bg-sky-500/15 text-sky-500 ring-1 ring-sky-500/30">
                <Sparkles className="h-4 w-4" />
              </div>
              <h2
                id="whats-new-modal-title"
                className="text-base font-semibold tracking-tight text-[var(--text-primary)]"
              >
                FerroDesk — What&apos;s New &amp; Release Notes
              </h2>
              <span className="font-mono-num rounded-full border border-sky-500/30 bg-sky-500/10 px-2.5 py-0.5 text-[11px] font-semibold text-sky-600 dark:text-sky-300">
                Installed v{normalizedInstalled}
              </span>
            </div>
            <p className="mt-1.5 text-xs text-[var(--text-muted)]">
              Systematic versioning:{" "}
              <span className="font-mono-num font-semibold text-[var(--text-secondary)]">
                {VERSION_SCHEME_FORMULA}
              </span>
            </p>
          </div>

          <button
            type="button"
            onClick={onClose}
            aria-label="Close What's New dialog"
            className="rounded-xl p-2 text-[var(--text-muted)] transition-colors hover:bg-[var(--bg-surface-elevated)] hover:text-[var(--text-primary)]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Systematic Version Scheme Legend */}
        <div className="flex flex-wrap items-center gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/60 px-6 py-2.5 text-[11px]">
          {VERSION_SCHEME_LEGEND.map((digit) => {
            const colorClass =
              digit.key === "frameworks"
                ? "border-indigo-500/30 bg-indigo-500/10 text-indigo-700 dark:text-indigo-300"
                : digit.key === "ui_ux"
                  ? "border-sky-500/30 bg-sky-500/10 text-sky-700 dark:text-sky-300"
                  : "border-emerald-500/30 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300";
            const Icon =
              digit.key === "frameworks"
                ? Cpu
                : digit.key === "ui_ux"
                  ? Layers
                  : Wrench;
            return (
              <span
                key={digit.key}
                title={digit.description}
                className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 font-semibold ${colorClass}`}
              >
                <Icon className="h-3 w-3" />
                {digit.position}: {digit.label}
              </span>
            );
          })}
        </div>

        {/* Body: Left Version Timeline + Right Filtered Notes */}
        <div className="flex min-h-0 flex-1 flex-col sm:flex-row">
          {/* Left Version Switcher */}
          <aside className="scroll-region-y shrink-0 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)]/40 p-3 sm:w-56 sm:border-r sm:border-b-0">
            <p className="mb-2 flex items-center gap-1.5 px-2 text-[10px] font-semibold uppercase tracking-widest text-[var(--text-muted)]">
              <History className="h-3 w-3" />
              Version Timeline
            </p>
            <div className="flex gap-1.5 overflow-x-auto sm:flex-col sm:overflow-visible">
              {APP_RELEASES.map((entry) => {
                const isSelected = activeRelease?.version === entry.version;
                const isCurrent = entry.version === normalizedInstalled;
                const isRoadmap = entry.status === "roadmap";
                return (
                  <button
                    key={entry.version}
                    type="button"
                    onClick={() => setSelectedVersion(entry.version)}
                    className={`flex shrink-0 flex-col items-start rounded-xl px-3 py-2.5 text-left transition-colors sm:w-full ${
                      isSelected
                        ? "bg-sky-500/15 text-sky-700 ring-1 ring-sky-500/35 dark:bg-sky-400/15 dark:text-sky-200"
                        : "text-[var(--text-secondary)] hover:bg-[var(--bg-surface-elevated)] hover:text-[var(--text-primary)]"
                    }`}
                  >
                    <div className="flex w-full items-center justify-between gap-2">
                      <span className="font-mono-num text-xs font-bold">
                        v{entry.version}
                      </span>
                      {isCurrent && (
                        <span className="rounded bg-emerald-500/15 px-1.5 py-0.5 text-[9px] font-semibold uppercase tracking-wide text-emerald-600 dark:text-emerald-300">
                          Current
                        </span>
                      )}
                      {isRoadmap && (
                        <span className="inline-flex items-center gap-1 rounded bg-indigo-500/15 px-1.5 py-0.5 text-[9px] font-semibold uppercase tracking-wide text-indigo-600 dark:text-indigo-300">
                          <Compass className="h-2.5 w-2.5" />
                          Roadmap
                        </span>
                      )}
                    </div>
                    <span className="mt-0.5 text-[10px] text-[var(--text-muted)]">
                      {entry.date}
                    </span>
                  </button>
                );
              })}
            </div>
          </aside>

          {/* Right Release Notes Details */}
          {activeRelease ? (
            <div className="scroll-region-y flex-1 space-y-5 p-6">
              <div>
                <div className="flex flex-wrap items-center gap-2">
                  <span
                    className={`font-mono-num rounded-lg px-2.5 py-1 text-xs font-bold text-white shadow-sm ${
                      activeRelease.status === "roadmap"
                        ? "bg-gradient-to-r from-indigo-500 to-violet-600"
                        : "bg-gradient-to-r from-sky-500 to-indigo-600"
                    }`}
                  >
                    v{activeRelease.version}
                  </span>
                  <span className="inline-flex items-center gap-1 text-xs text-[var(--text-muted)]">
                    <Calendar className="h-3.5 w-3.5" />
                    {activeRelease.date}
                  </span>
                  {activeRelease.status === "roadmap" && (
                    <span className="rounded-full border border-indigo-500/30 bg-indigo-500/10 px-2.5 py-0.5 text-[10px] font-semibold text-indigo-600 dark:text-indigo-300">
                      Upcoming Preview
                    </span>
                  )}
                </div>

                <h3 className="mt-2.5 text-base font-semibold text-[var(--text-primary)]">
                  {activeRelease.title}
                </h3>
                <p className="mt-1 text-xs leading-relaxed text-[var(--text-secondary)]">
                  {activeRelease.summary}
                </p>

                {activeRelease.stage && (
                  <p className="mt-2 inline-block rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-secondary)]">
                    {activeRelease.stage}
                  </p>
                )}
              </div>

              {/* Filter Tabs */}
              <div
                className="flex flex-wrap items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/60 p-1"
                role="tablist"
                aria-label="Filter release notes by category"
              >
                {FILTER_TABS.map((tab) => {
                  const Icon = tab.icon;
                  const isActive = activeFilter === tab.id;
                  const count =
                    tab.id === "all"
                      ? activeRelease.frameworks.length +
                        activeRelease.ui_ux.length +
                        activeRelease.fixes_qos.length
                      : activeRelease[tab.id].length;
                  return (
                    <button
                      key={tab.id}
                      type="button"
                      role="tab"
                      aria-selected={isActive}
                      onClick={() => setActiveFilter(tab.id)}
                      className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-semibold transition-colors ${
                        isActive
                          ? "bg-sky-600 text-white shadow-sm"
                          : "text-[var(--text-secondary)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)]"
                      }`}
                    >
                      <Icon className="h-3.5 w-3.5" />
                      <span>{tab.label}</span>
                      <span
                        className={`font-mono-num rounded-full px-1.5 py-0.2 text-[10px] ${
                          isActive
                            ? "bg-white/20 text-white"
                            : "bg-[var(--bg-surface)] text-[var(--text-muted)]"
                        }`}
                      >
                        {count}
                      </span>
                    </button>
                  );
                })}
              </div>

              {/* Frameworks / Integrations */}
              {showFrameworks && activeRelease.frameworks.length > 0 && (
                <section className="surface-card rounded-2xl p-4">
                  <div className="mb-2.5 flex items-center gap-2">
                    <span className="flex h-6 w-6 items-center justify-center rounded-lg bg-indigo-500/15 text-indigo-500">
                      <Cpu className="h-3.5 w-3.5" />
                    </span>
                    <h4 className="text-xs font-semibold uppercase tracking-wider text-indigo-600 dark:text-indigo-300">
                      Frameworks &amp; Integrations
                    </h4>
                  </div>
                  <ul className="space-y-2 text-xs leading-relaxed text-[var(--text-secondary)]">
                    {activeRelease.frameworks.map((item, idx) => (
                      <li key={idx} className="flex items-start gap-2.5">
                        <span className="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-indigo-500" />
                        <span>{item}</span>
                      </li>
                    ))}
                  </ul>
                </section>
              )}

              {/* Major UI / UX */}
              {showUiUx && activeRelease.ui_ux.length > 0 && (
                <section className="surface-card rounded-2xl p-4">
                  <div className="mb-2.5 flex items-center gap-2">
                    <span className="flex h-6 w-6 items-center justify-center rounded-lg bg-sky-500/15 text-sky-500">
                      <Layers className="h-3.5 w-3.5" />
                    </span>
                    <h4 className="text-xs font-semibold uppercase tracking-wider text-sky-600 dark:text-sky-300">
                      Major UI &amp; UX
                    </h4>
                  </div>
                  <ul className="space-y-2 text-xs leading-relaxed text-[var(--text-secondary)]">
                    {activeRelease.ui_ux.map((item, idx) => (
                      <li key={idx} className="flex items-start gap-2.5">
                        <span className="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-sky-500" />
                        <span>{item}</span>
                      </li>
                    ))}
                  </ul>
                </section>
              )}

              {/* Minor Fixes & QoS */}
              {showFixesQos && activeRelease.fixes_qos.length > 0 && (
                <section className="surface-card rounded-2xl p-4">
                  <div className="mb-2.5 flex items-center gap-2">
                    <span className="flex h-6 w-6 items-center justify-center rounded-lg bg-emerald-500/15 text-emerald-500">
                      <Wrench className="h-3.5 w-3.5" />
                    </span>
                    <h4 className="text-xs font-semibold uppercase tracking-wider text-emerald-600 dark:text-emerald-300">
                      QoS &amp; Fixes
                    </h4>
                  </div>
                  <ul className="space-y-2 text-xs leading-relaxed text-[var(--text-secondary)]">
                    {activeRelease.fixes_qos.map((item, idx) => (
                      <li key={idx} className="flex items-start gap-2.5">
                        <span className="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-emerald-500" />
                        <span>{item}</span>
                      </li>
                    ))}
                  </ul>
                </section>
              )}
            </div>
          ) : (
            <div className="flex flex-1 items-center justify-center p-8 text-xs text-[var(--text-muted)]">
              No release notes found.
            </div>
          )}
        </div>

        {/* Footer */}
        <div className="flex items-center justify-between border-t border-[var(--border-subtle)] px-6 py-3.5">
          <p className="text-[11px] text-[var(--text-muted)]">
            Press{" "}
            <kbd className="font-mono-num rounded border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-1.5 py-0.5 text-[10px]">
              Esc
            </kbd>{" "}
            to close
          </p>
          <button
            type="button"
            onClick={onClose}
            className="rounded-xl bg-sky-600 px-4 py-2 text-xs font-semibold text-white transition-colors hover:bg-sky-500"
          >
            Got it
          </button>
        </div>
      </div>
    </div>
  );
};
