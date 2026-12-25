import React, { useEffect, useState } from "react";
import { Loader2, ShieldCheck } from "lucide-react";

export interface SplashScreenProps {
  /** Controls visibility with smooth fade-out transition. Defaults to true. */
  visible?: boolean;
  /** Live boot stage label shown above the progress bar. */
  stageLabel?: string;
  /** Backwards-compatible alias for stageLabel. */
  stage?: string;
  /** Loading completion percentage (0..100). */
  progressPct: number;
  /** Optional configured company name; falls back to FerroDesk. */
  companyName?: string;
  /** Optional uploaded company logo data URL. */
  logoDataUrl?: string | null;
  /** App version badge (e.g. "0.1.0"). */
  version?: string;
  /** Backwards-compatible alias for version. */
  appVersion?: string;
  /** Respects user QoS / reduced-motion preference. */
  reducedMotion?: boolean;
}

function deriveMonogram(companyName?: string): string {
  const cleaned = (companyName ?? "").trim();
  if (!cleaned) return "FD";
  const words = cleaned
    .replace(/[^a-zA-Z0-9\s]/g, " ")
    .split(/\s+/)
    .filter(Boolean);
  if (words.length === 0) return "FD";
  if (words.length === 1) {
    return words[0].slice(0, 2).toUpperCase();
  }
  return `${words[0][0]}${words[1][0]}`.toUpperCase();
}

export const SplashScreen: React.FC<SplashScreenProps> = ({
  visible = true,
  stageLabel,
  stage,
  progressPct,
  companyName,
  logoDataUrl,
  version,
  appVersion,
  reducedMotion = false,
}) => {
  const [rendered, setRendered] = useState(visible);

  useEffect(() => {
    if (visible) {
      setRendered(true);
      return;
    }
    if (reducedMotion) {
      setRendered(false);
      return;
    }
    const timer = window.setTimeout(() => setRendered(false), 320);
    return () => window.clearTimeout(timer);
  }, [visible, reducedMotion]);

  if (!rendered) return null;

  const clampedPct = Math.max(0, Math.min(100, Math.round(progressPct)));
  const trimmedCompany = companyName?.trim();
  const displayTitle = trimmedCompany || "FerroDesk";
  const displayVersion = (version ?? appVersion ?? "0.1.0").replace(/^v/i, "");
  const activeStage = stageLabel ?? stage ?? "Resolving workspace...";
  const monogram = deriveMonogram(trimmedCompany);
  const isReady = clampedPct >= 100;

  return (
    <div
      className={`fixed inset-0 z-50 flex flex-col items-center justify-center overflow-hidden bg-[var(--bg-canvas)] px-6 select-none ${
        reducedMotion ? "" : "transition-opacity duration-300 ease-out"
      } ${visible ? "opacity-100" : "pointer-events-none opacity-0"}`}
      role="status"
      aria-live="polite"
      aria-label="FerroDesk application loading"
    >
      {/* Subtle static / CSS-only ambient glow (never a heavy GPU canvas loop) */}
      {!reducedMotion && (
        <div className="pointer-events-none absolute inset-0 overflow-hidden">
          <div
            className="animate-aurora absolute -top-28 left-1/2 h-96 w-[44rem] -translate-x-1/2 rounded-full opacity-35 blur-3xl"
            style={{ background: "var(--aurora-gradient)" }}
          />
          <div
            className="animate-glow-pulse absolute -bottom-32 left-1/2 h-72 w-[32rem] -translate-x-1/2 rounded-full opacity-20 blur-3xl"
            style={{
              background:
                "radial-gradient(circle, rgba(56,189,248,0.28) 0%, rgba(99,102,241,0.18) 45%, transparent 75%)",
            }}
          />
        </div>
      )}

      {/* Main Glassmorphic Splash Card */}
      <div className="glass-panel window-glass-chrome relative z-10 w-full max-w-md rounded-3xl p-8 shadow-2xl">
        {/* Emblem / Uploaded Company Logo + Version Badge */}
        <div className="flex flex-col items-center text-center">
          <div className="relative mb-5 flex h-20 w-20 items-center justify-center overflow-hidden rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] shadow-lg shadow-sky-500/15">
            {logoDataUrl ? (
              <img
                src={logoDataUrl}
                alt={`${displayTitle} logo`}
                className="h-full w-full bg-white/95 object-contain p-2 dark:bg-slate-900/90"
              />
            ) : (
              <div className="flex h-full w-full items-center justify-center bg-gradient-to-br from-sky-500 via-indigo-500 to-indigo-600 text-2xl font-bold tracking-tight text-white">
                {monogram}
              </div>
            )}
          </div>

          <div className="mb-1.5 inline-flex items-center gap-2 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-0.5">
            <span
              className={`h-1.5 w-1.5 rounded-full ${
                isReady ? "bg-emerald-500" : "bg-sky-500"
              }`}
            />
            <span className="text-[11px] font-semibold tracking-wide text-[var(--text-secondary)]">
              FerroDesk
            </span>
            <span className="text-[var(--text-muted)]">•</span>
            <span className="font-mono-num text-[11px] font-semibold tracking-wide text-[var(--text-primary)]">
              v{displayVersion}
            </span>
          </div>

          <h1 className="mt-1 line-clamp-2 text-lg font-semibold tracking-tight text-[var(--text-primary)]">
            {displayTitle}
          </h1>
          <p className="mt-1 text-xs font-medium text-[var(--text-muted)]">
            {trimmedCompany
              ? "FerroDesk — Business Automation Suite"
              : "Business Automation Suite"}
          </p>
        </div>

        {/* Progress Bar & Live Boot Stage */}
        <div className="mt-7 space-y-2.5">
          <div className="flex items-center justify-between gap-3 text-xs">
            <span className="flex min-w-0 items-center gap-2 text-[var(--text-secondary)]">
              {isReady ? (
                <span className="h-2.5 w-2.5 shrink-0 rounded-full bg-emerald-500" />
              ) : (
                <Loader2
                  className={`h-3.5 w-3.5 shrink-0 text-sky-500 ${
                    reducedMotion ? "" : "animate-spin"
                  }`}
                />
              )}
              <span className="truncate font-medium">{activeStage}</span>
            </span>
            <span className="font-mono-num shrink-0 text-[11px] font-semibold text-[var(--text-muted)]">
              {clampedPct}%
            </span>
          </div>

          <div
            className="h-2 w-full overflow-hidden rounded-full bg-[var(--bg-surface-elevated)] ring-1 ring-inset ring-[var(--border-subtle)]"
            role="progressbar"
            aria-valuenow={clampedPct}
            aria-valuemin={0}
            aria-valuemax={100}
          >
            <div
              className={`h-full rounded-full bg-gradient-to-r from-sky-500 via-indigo-500 to-emerald-500 ${
                reducedMotion ? "" : "transition-[width] duration-300 ease-out"
              }`}
              style={{ width: `${clampedPct}%` }}
            />
          </div>
        </div>

        {/* Local-First Sovereignty Badge */}
        <div className="mt-6 flex justify-center">
          <div className="inline-flex items-center gap-2 rounded-full border border-emerald-500/25 bg-emerald-500/10 px-3.5 py-1.5 text-[11px] font-medium text-emerald-700 dark:text-emerald-300">
            <ShieldCheck className="h-3.5 w-3.5 shrink-0 text-emerald-500" />
            <span>Offline-first • Local Data Sovereignty</span>
          </div>
        </div>
      </div>
    </div>
  );
};
