import React, { useCallback, useEffect, useRef, useState } from "react";
import { AlertTriangle, CheckCircle2, ShieldAlert, Trash2, X } from "lucide-react";
import { discardDraftDocument, formatRM } from "../lib/tauri";
import type { DocumentSummary, HumanVerificationTelemetry } from "../types/app";

interface DiscardDraftModalProps {
  doc: DocumentSummary | null;
  onClose: () => void;
  onDiscarded: (message: string) => void;
}

type ChallengePhase = "idle" | "holding" | "release_window" | "verified";

interface RandomCurve {
  totalMs: number;
  releaseWindowMs: number;
  knots: { t: number; p: number }[];
  accentHue: number;
}

function secureRand01(): number {
  const arr = new Uint32Array(1);
  crypto.getRandomValues(arr);
  return arr[0] / 4294967295;
}

/** Generates a fresh randomized non-linear hold curve so bots cannot sync timing linearly. */
function generateRandomCurve(): RandomCurve {
  const totalMs = Math.round(1700 + secureRand01() * 1400); // 1.7s .. 3.1s
  const releaseWindowMs = 1500;
  const s1 = 0.22 + secureRand01() * 0.14;
  const s2 = s1 + 0.18 + secureRand01() * 0.16;
  const s3 = s2 + 0.16 + secureRand01() * 0.14;

  // Non-linear progress with a slight slowdown/hesitation middle band
  const p1 = 0.16 + secureRand01() * 0.24;
  const p2 = Math.min(0.72, p1 + 0.08 + secureRand01() * 0.2);
  const p3 = Math.min(0.92, p2 + 0.14 + secureRand01() * 0.16);
  const accentHue = Math.round(190 + secureRand01() * 45); // cyan -> sky -> blue

  return {
    totalMs,
    releaseWindowMs,
    knots: [
      { t: 0, p: 0 },
      { t: s1, p: p1 },
      { t: s2, p: p2 },
      { t: s3, p: p3 },
      { t: 1, p: 1 },
    ],
    accentHue,
  };
}

function evalCurve(curve: RandomCurve, normT: number): number {
  if (normT <= 0) return 0;
  if (normT >= 1) return 1;
  const k = curve.knots;
  for (let i = 0; i < k.length - 1; i++) {
    if (normT >= k[i].t && normT <= k[i + 1].t) {
      const span = k[i + 1].t - k[i].t || 1;
      const local = (normT - k[i].t) / span;
      return k[i].p + (k[i + 1].p - k[i].p) * local;
    }
  }
  return 1;
}

export const DiscardDraftModal: React.FC<DiscardDraftModalProps> = ({
  doc,
  onClose,
  onDiscarded,
}) => {
  const [confirmText, setConfirmText] = useState("");
  const [phase, setPhase] = useState<ChallengePhase>("idle");
  const [progress, setProgress] = useState(0);
  const [hint, setHint] = useState("Click & hold the checkbox until the ring turns green, then release.");
  const [curve, setCurve] = useState<RandomCurve>(() => generateRandomCurve());
  const [telemetry, setTelemetry] = useState<HumanVerificationTelemetry | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  const openedAtRef = useRef<number>(Date.now());
  const holdStartRef = useRef<number>(0);
  const releaseStartRef = useRef<number>(0);
  const rafRef = useRef<number | null>(null);
  const lastPosRef = useRef<{ x: number; y: number } | null>(null);
  const samplesRef = useRef<number>(0);
  const distRef = useRef<number>(0);
  const curveRef = useRef<RandomCurve>(curve);
  const phaseRef = useRef<ChallengePhase>("idle");

  curveRef.current = curve;
  phaseRef.current = phase;

  const stopLoop = useCallback(() => {
    if (rafRef.current !== null) {
      cancelAnimationFrame(rafRef.current);
      rafRef.current = null;
    }
  }, []);

  const resetChallenge = useCallback(
    (msg?: string) => {
      stopLoop();
      const next = generateRandomCurve();
      setCurve(next);
      curveRef.current = next;
      setPhase("idle");
      phaseRef.current = "idle";
      setProgress(0);
      setTelemetry(null);
      if (msg) setHint(msg);
    },
    [stopLoop]
  );

  useEffect(() => {
    if (!doc) return;
    openedAtRef.current = Date.now();
    samplesRef.current = 0;
    distRef.current = 0;
    lastPosRef.current = null;
    setConfirmText("");
    setErr(null);
    resetChallenge("Click & hold the checkbox until the ring turns green, then release.");
    return () => stopLoop();
  }, [doc, resetChallenge, stopLoop]);

  if (!doc) return null;

  const handleTrackPointerMove = (e: React.PointerEvent) => {
    if (phaseRef.current === "verified") return;
    samplesRef.current += 1;
    if (lastPosRef.current) {
      const dx = e.clientX - lastPosRef.current.x;
      const dy = e.clientY - lastPosRef.current.y;
      distRef.current += Math.hypot(dx, dy);
    }
    lastPosRef.current = { x: e.clientX, y: e.clientY };
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLButtonElement>) => {
    if (phaseRef.current === "verified") return;
    e.currentTarget.setPointerCapture(e.pointerId);
    handleTrackPointerMove(e);
    holdStartRef.current = performance.now();
    setPhase("holding");
    phaseRef.current = "holding";
    setProgress(0);
    setHint("Keep holding steady — randomized speed curve active...");

    const tick = () => {
      const elapsed = performance.now() - holdStartRef.current;
      const activeCurve = curveRef.current;
      if (elapsed < activeCurve.totalMs) {
        const p = evalCurve(activeCurve, elapsed / activeCurve.totalMs);
        setProgress(p);
        rafRef.current = requestAnimationFrame(tick);
      } else {
        setProgress(1);
        if (phaseRef.current === "holding") {
          phaseRef.current = "release_window";
          setPhase("release_window");
          releaseStartRef.current = performance.now();
          setHint("RELEASE NOW!");
        }
        const releaseElapsed = performance.now() - releaseStartRef.current;
        if (releaseElapsed > activeCurve.releaseWindowMs) {
          resetChallenge("Held too long — new randomized timing generated. Try again.");
          return;
        }
        rafRef.current = requestAnimationFrame(tick);
      }
    };

    rafRef.current = requestAnimationFrame(tick);
  };

  const handlePointerUp = () => {
    if (phaseRef.current === "verified" || phaseRef.current === "idle") return;
    stopLoop();
    const holdMs = Math.round(performance.now() - holdStartRef.current);
    const reactionMs = Math.round(Date.now() - openedAtRef.current);

    if (phaseRef.current === "release_window" && holdMs >= 1400) {
      if (reactionMs < 150) {
        resetChallenge("Reaction speed looked automated — please try again manually.");
        return;
      }
      const captured: HumanVerificationTelemetry = {
        hold_duration_ms: holdMs,
        reaction_ms: reactionMs,
        pointer_samples: Math.max(1, samplesRef.current),
        path_distance_px: Math.round(distRef.current * 10) / 10,
      };
      setTelemetry(captured);
      setPhase("verified");
      phaseRef.current = "verified";
      setProgress(1);
      setHint("Human verification passed.");
    } else {
      resetChallenge("Released too early — new randomized timing generated. Try again.");
    }
  };

  const handleDiscard = async () => {
    if (confirmText !== "CONFIRM" || !telemetry) return;
    setSubmitting(true);
    setErr(null);
    try {
      const msg = await discardDraftDocument(doc.id, confirmText, telemetry);
      onDiscarded(msg);
      onClose();
    } catch (error) {
      setErr(error instanceof Error ? error.message : String(error));
    } finally {
      setSubmitting(false);
    }
  };

  const radius = 26;
  const circumference = 2 * Math.PI * radius;
  const dashOffset = circumference * (1 - progress);
  const canDelete = confirmText === "CONFIRM" && telemetry !== null && !submitting;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center p-4"
      onPointerMove={handleTrackPointerMove}
    >
      <button
        type="button"
        aria-label="Close discard dialog"
        onClick={onClose}
        className="fixed inset-0 bg-black/60 backdrop-blur-[2px]"
      />

      <div className="surface-card relative z-10 w-full max-w-md overflow-hidden rounded-2xl border-rose-500/40 shadow-2xl">
        {/* Header */}
        <div className="flex items-center justify-between border-b border-rose-500/20 bg-rose-500/10 px-5 py-4">
          <div className="flex items-center gap-2.5">
            <AlertTriangle className="h-5 w-5 text-rose-500" />
            <div>
              <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                Discard Draft Document
              </h3>
              <p className="text-[11px] text-rose-400">
                Permanent deletion of SQLite record & generated files
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1 text-[var(--text-muted)] hover:bg-white/10"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Body */}
        <div className="space-y-4 p-5 text-xs">
          {err && (
            <div className="rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-2 text-rose-500">
              {err}
            </div>
          )}

          {/* Target Summary */}
          <div className="surface-elevated space-y-1 rounded-xl p-3.5">
            <div className="flex items-center justify-between">
              <span className="font-mono-num text-sm font-bold text-[var(--text-primary)]">
                {doc.doc_no}
              </span>
              <span className="font-mono-num font-semibold text-rose-400">
                {formatRM(doc.total_sen)}
              </span>
            </div>
            <p className="text-[11px] text-[var(--text-secondary)]">
              {doc.contact_name ?? "—"} • {doc.issue_date}
            </p>
            {doc.xlsx_path && (
              <p className="truncate font-mono-num text-[10px] text-[var(--text-muted)]">
                Deletes: SSM/{doc.xlsx_path}
                {doc.pdf_path ? ` + PDF` : ""}
              </p>
            )}
          </div>

          {/* Step 1: Type CONFIRM (paste blocked) */}
          <div>
            <label className="mb-1.5 block font-medium text-[var(--text-secondary)]">
              Type <span className="font-mono-num font-bold text-rose-400">CONFIRM</span> (exact uppercase, paste disabled)
            </label>
            <input
              type="text"
              autoComplete="off"
              spellCheck={false}
              value={confirmText}
              onPaste={(e) => e.preventDefault()}
              onChange={(e) => setConfirmText(e.target.value)}
              placeholder="CONFIRM"
              className="font-mono-num w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-2 text-sm font-semibold tracking-wider text-[var(--text-primary)] outline-none focus:border-rose-500"
            />
          </div>

          {/* Step 2: Anti-Bot Behavioral Checkbox -> Circular Progress Hold Ring */}
          <div className="surface-elevated rounded-xl p-4">
            <div className="mb-2 flex items-center justify-between">
              <span className="inline-flex items-center gap-1.5 font-semibold text-[var(--text-primary)]">
                <ShieldAlert className="h-3.5 w-3.5 text-amber-400" />
                Anti-Bot Human Hold Verification
              </span>
              <span className="font-mono-num text-[10px] text-[var(--text-muted)]">
                {phase === "verified" ? "LOCKED" : `Target ~${(curve.totalMs / 1000).toFixed(1)}s`}
              </span>
            </div>

            <div className="flex items-center gap-4">
              {/* Interactive Morphing Checkbox / Ring Button */}
              <button
                type="button"
                onPointerDown={handlePointerDown}
                onPointerUp={handlePointerUp}
                onPointerCancel={handlePointerUp}
                onPointerLeave={handlePointerUp}
                className={`relative flex h-16 w-16 shrink-0 select-none touch-none items-center justify-center rounded-full transition-transform active:scale-95 ${
                  phase === "verified"
                    ? "cursor-default bg-emerald-500/15"
                    : phase === "release_window"
                      ? "bg-emerald-500/20 ring-2 ring-emerald-400"
                      : "cursor-pointer bg-[var(--bg-surface)] hover:ring-1 hover:ring-sky-400/50"
                }`}
                aria-label="Hold to verify human control"
              >
                {phase === "idle" && (
                  <div className="flex h-7 w-7 items-center justify-center rounded-md border-2 border-slate-400 bg-transparent transition-colors">
                    <span className="h-2 w-2 rounded-sm bg-sky-400/40" />
                  </div>
                )}

                {(phase === "holding" || phase === "release_window") && (
                  <>
                    <svg className="h-16 w-16 -rotate-90" viewBox="0 0 64 64">
                      <circle
                        cx="32"
                        cy="32"
                        r={radius}
                        strokeWidth="5"
                        stroke="rgba(148,163,184,0.22)"
                        fill="none"
                      />
                      <circle
                        cx="32"
                        cy="32"
                        r={radius}
                        strokeWidth="5"
                        strokeLinecap="round"
                        fill="none"
                        stroke={
                          phase === "release_window"
                            ? "#10b981"
                            : `hsl(${curve.accentHue}, 90%, 60%)`
                        }
                        strokeDasharray={circumference}
                        strokeDashoffset={dashOffset}
                      />
                    </svg>
                    <span className="font-mono-num absolute text-[11px] font-bold text-[var(--text-primary)]">
                      {phase === "release_window"
                        ? "UP!"
                        : `${Math.round(progress * 100)}%`}
                    </span>
                  </>
                )}

                {phase === "verified" && (
                  <CheckCircle2 className="h-9 w-9 text-emerald-500" />
                )}
              </button>

              <div className="min-w-0 flex-1 space-y-1">
                <p
                  className={`text-xs font-semibold ${
                    phase === "verified" || phase === "release_window"
                      ? "text-emerald-500"
                      : "text-[var(--text-primary)]"
                  }`}
                >
                  {phase === "idle" && "Press & Hold to Verify"}
                  {phase === "holding" && "Hold Steady..."}
                  {phase === "release_window" && "Green! Release Now!"}
                  {phase === "verified" && "Human Verified ✓"}
                </p>
                <p className="text-[11px] leading-snug text-[var(--text-muted)]">
                  {hint}
                </p>
                {telemetry && (
                  <p className="font-mono-num rounded bg-emerald-500/10 px-2 py-1 text-[10px] text-emerald-500">
                    React: {telemetry.reaction_ms}ms • Hold:{" "}
                    {(telemetry.hold_duration_ms / 1000).toFixed(2)}s • Path:{" "}
                    {telemetry.path_distance_px}px ({telemetry.pointer_samples} pts)
                  </p>
                )}
              </div>
            </div>
          </div>
        </div>

        {/* Footer */}
        <div className="flex items-center justify-end gap-2.5 border-t border-[var(--border-subtle)] px-5 py-3.5">
          <button
            type="button"
            onClick={onClose}
            className="rounded-xl border border-[var(--border-subtle)] px-4 py-2 text-xs font-semibold text-[var(--text-secondary)] hover:bg-[var(--bg-surface-elevated)]"
          >
            Cancel
          </button>
          <button
            type="button"
            disabled={!canDelete}
            onClick={() => void handleDiscard()}
            className="inline-flex items-center gap-1.5 rounded-xl bg-rose-600 px-4 py-2 text-xs font-semibold text-white transition-colors hover:bg-rose-500 disabled:cursor-not-allowed disabled:opacity-40"
          >
            <Trash2 className="h-3.5 w-3.5" />
            {submitting ? "Discarding..." : "Permanently Discard Draft"}
          </button>
        </div>
      </div>
    </div>
  );
};
