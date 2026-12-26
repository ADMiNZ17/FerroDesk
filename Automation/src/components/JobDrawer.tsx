import React from "react";
import {
  CheckCircle2,
  Cloud,
  Cpu,
  Database,
  FileSpreadsheet,
  Loader2,
  Sparkles,
  X,
  XCircle,
} from "lucide-react";
import type { BackgroundJobRecord, JobProgressEvent } from "../types/app";

interface JobDrawerProps {
  open: boolean;
  onClose: () => void;
  activeJob: JobProgressEvent | null;
  recentJobs: BackgroundJobRecord[];
  testingMode: boolean;
  localAcceleratorTag?: string;
  onTriggerTest: (jobType: string, accelerator: string) => void;
}

export const JobDrawer: React.FC<JobDrawerProps> = ({
  open,
  onClose,
  activeJob,
  recentJobs,
  testingMode,
  localAcceleratorTag = "CUDA_GPU",
  onTriggerTest,
}) => {
  if (!open) return null;

  const isRunning = activeJob !== null && activeJob.status === "RUNNING";

  return (
    <div className="fixed inset-0 z-50 flex justify-end">
      {/* Backdrop */}
      <button
        type="button"
        aria-label="Close jobs drawer"
        onClick={onClose}
        className="fixed inset-0 bg-black/40 backdrop-blur-[2px]"
      />

      {/* Drawer Panel */}
      <aside className="surface-card relative z-10 flex h-full w-full max-w-md flex-col border-y-0 border-r-0 shadow-2xl">
        <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-5 py-4">
          <div>
            <h3 className="text-sm font-semibold text-[var(--text-primary)]">
              Background Jobs & Accelerators
            </h3>
            <p className="text-xs text-[var(--text-muted)]">
              GPU-composited animations auto-pause when idle (&lt;1% CPU)
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1.5 text-[var(--text-muted)] hover:bg-[var(--bg-surface-elevated)] hover:text-[var(--text-primary)]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="scroll-region-y flex-1 space-y-5 p-5">
          {/* Active Job Live Banner */}
          {isRunning && activeJob && (
            <div className="relative overflow-hidden rounded-xl border border-sky-500/35 bg-[var(--bg-surface-elevated)] p-4">
              <div
                className="animate-aurora pointer-events-none absolute inset-0 opacity-25"
                style={{ background: "var(--aurora-gradient)" }}
              />
              <div className="relative space-y-2.5">
                <div className="flex items-center justify-between">
                  <span className="inline-flex items-center gap-2 text-xs font-semibold text-[var(--text-primary)]">
                    <Loader2 className="h-3.5 w-3.5 animate-spin text-sky-400" />
                    {activeJob.job_type}
                  </span>
                  <span className="font-mono-num text-xs font-semibold text-sky-500">
                    {activeJob.progress_pct}%
                  </span>
                </div>
                <p className="text-xs text-[var(--text-secondary)]">
                  {activeJob.message}
                </p>
                <div className="h-1.5 w-full overflow-hidden rounded-full bg-slate-500/20">
                  <div
                    className="h-full rounded-full bg-gradient-to-r from-sky-400 to-emerald-400 transition-all duration-300"
                    style={{ width: `${activeJob.progress_pct}%` }}
                  />
                </div>
                <p className="text-[11px] font-medium text-[var(--text-muted)]">
                  Accelerator: {activeJob.accelerator}
                </p>
              </div>
            </div>
          )}

          {/* Test Animation Triggers (Testing Mode Only) */}
          {testingMode && (
          <div>
            <p className="mb-2.5 text-[11px] font-semibold uppercase tracking-wider text-amber-400">
              Test Background Animations [Testing Mode]
            </p>
            <div className="grid grid-cols-2 gap-2.5">
              <button
                type="button"
                disabled={isRunning}
                onClick={() => onTriggerTest("AI_ANALYSIS", localAcceleratorTag)}
                className="surface-elevated flex flex-col items-start gap-1.5 rounded-xl p-3 text-left transition-colors hover:border-emerald-500/50 disabled:opacity-50"
              >
                <div className="flex items-center gap-1.5 text-emerald-500">
                  <Sparkles className="h-3.5 w-3.5" />
                  <span className="text-[11px] font-semibold">Aurora Local</span>
                </div>
                <span className="text-[11px] text-[var(--text-secondary)]">
                  Local AI Accelerator
                </span>
              </button>

              <button
                type="button"
                disabled={isRunning}
                onClick={() => onTriggerTest("AI_ANALYSIS", "CLOUD_GEMINI")}
                className="surface-elevated flex flex-col items-start gap-1.5 rounded-xl p-3 text-left transition-colors hover:border-indigo-500/50 disabled:opacity-50"
              >
                <div className="flex items-center gap-1.5 text-indigo-400">
                  <Cloud className="h-3.5 w-3.5" />
                  <span className="text-[11px] font-semibold">Aurora Cloud</span>
                </div>
                <span className="text-[11px] text-[var(--text-secondary)]">
                  Gemini / OpenAI API
                </span>
              </button>

              <button
                type="button"
                disabled={isRunning}
                onClick={() => onTriggerTest("EXCEL_GEN", "RUST_CPU")}
                className="surface-elevated flex flex-col items-start gap-1.5 rounded-xl p-3 text-left transition-colors hover:border-sky-500/50 disabled:opacity-50"
              >
                <div className="flex items-center gap-1.5 text-sky-400">
                  <FileSpreadsheet className="h-3.5 w-3.5" />
                  <span className="text-[11px] font-semibold">Orbital Spin</span>
                </div>
                <span className="text-[11px] text-[var(--text-secondary)]">
                  .xlsx & PDF Export
                </span>
              </button>

              <button
                type="button"
                disabled={isRunning}
                onClick={() => onTriggerTest("DB_BACKUP", "SQLITE_WAL")}
                className="surface-elevated flex flex-col items-start gap-1.5 rounded-xl p-3 text-left transition-colors hover:border-amber-500/50 disabled:opacity-50"
              >
                <div className="flex items-center gap-1.5 text-amber-400">
                  <Database className="h-3.5 w-3.5" />
                  <span className="text-[11px] font-semibold">Glow Pulse</span>
                </div>
                <span className="text-[11px] text-[var(--text-secondary)]">
                  SQLite Sync / Backup
                </span>
              </button>
            </div>
          </div>
          )}

          {/* Recent Job History */}
          <div>
            <p className="mb-2.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              Recent Job History
            </p>
            {recentJobs.length === 0 ? (
              <div className="surface-elevated rounded-xl p-4 text-center text-xs text-[var(--text-muted)]">
                No background jobs logged yet. Trigger a test above to verify live Rust → React IPC events.
              </div>
            ) : (
              <div className="space-y-2">
                {recentJobs.map((job) => (
                  <div
                    key={job.id}
                    className="surface-elevated flex items-start justify-between gap-3 rounded-xl p-3"
                  >
                    <div className="min-w-0">
                      <div className="flex items-center gap-1.5">
                        {job.status === "SUCCEEDED" ? (
                          <CheckCircle2 className="h-3.5 w-3.5 shrink-0 text-emerald-500" />
                        ) : job.status === "FAILED" ? (
                          <XCircle className="h-3.5 w-3.5 shrink-0 text-rose-500" />
                        ) : (
                          <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin text-sky-400" />
                        )}
                        <span className="truncate text-xs font-semibold text-[var(--text-primary)]">
                          {job.job_type}
                        </span>
                      </div>
                      <p className="mt-1 truncate text-[11px] text-[var(--text-secondary)]">
                        {job.message ?? "Completed"}
                      </p>
                      <div className="mt-1 flex items-center gap-2 text-[10px] text-[var(--text-muted)]">
                        <span className="inline-flex items-center gap-1">
                          <Cpu className="h-3 w-3" />
                          {job.accelerator}
                        </span>
                        <span>•</span>
                        <span className="font-mono-num">{job.progress_pct}%</span>
                      </div>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>
        </div>
      </aside>
    </div>
  );
};
