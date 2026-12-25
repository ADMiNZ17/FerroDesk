import React, { useCallback, useEffect, useState } from "react";
import {
  PolarAngleAxis,
  PolarGrid,
  PolarRadiusAxis,
  Radar,
  RadarChart,
  ResponsiveContainer,
  Tooltip,
} from "recharts";
import {
  CheckCircle2,
  Cpu,
  Download,
  HardDrive,
  KeyRound,
  Loader2,
  Radio,
  Save,
  Settings,
  Trash2,
  WifiOff,
  X,
} from "lucide-react";
import {
  deleteLemonadeModel,
  listLemonadeModels,
  LOCAL_AGENT_PROFILES,
  probeLemonadeServer,
  pullLemonadeModel,
  saveAiSettings,
  subscribeLemonadeModelProgress,
} from "../lib/tauri";
import type {
  AiSettingsView,
  LemonadeModelProgressEvent,
  LemonadeModelStatus,
  LemonadeProbeResult,
  ThemeMode,
} from "../types/app";

interface AiSettingsModalProps {
  open: boolean;
  onClose: () => void;
  settings: AiSettingsView | null;
  theme: ThemeMode;
  onSaved: (next: AiSettingsView) => void;
}

const BASELINE_RATINGS = {
  speed: 8.0,
  reasoning: 8.0,
  finance: 8.0,
  efficiency: 8.0,
  tools: 8.0,
  malayEn: 8.0,
};

export const AiSettingsModal: React.FC<AiSettingsModalProps> = ({
  open,
  onClose,
  settings,
  theme,
  onSaved,
}) => {
  const [activeEngine, setActiveEngine] = useState("IGPU_780M");
  const [localEndpoint, setLocalEndpoint] = useState("http://localhost:13305/v1");
  const [localAgentId, setLocalAgentId] = useState("Qwen3-4B-Instruct-2507-GGUF");
  const [cloudProvider, setCloudProvider] = useState("gemini");
  const [cloudModel, setCloudModel] = useState("gemini-2.5-flash");
  const [newToken, setNewToken] = useState("");
  const [clearToken, setClearToken] = useState(false);

  const [probe, setProbe] = useState<LemonadeProbeResult | null>(null);
  const [probing, setProbing] = useState(false);
  const [saving, setSaving] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [infoMsg, setInfoMsg] = useState<string | null>(null);

  // Live Lemonade local model storage state
  const [catalogMap, setCatalogMap] = useState<Record<string, LemonadeModelStatus>>({});
  const [catalogOnline, setCatalogOnline] = useState(false);
  const [catalogLoading, setCatalogLoading] = useState(false);
  const [downloadingId, setDownloadingId] = useState<string | null>(null);
  const [downloadProgress, setDownloadProgress] =
    useState<LemonadeModelProgressEvent | null>(null);
  const [deletingId, setDeletingId] = useState<string | null>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);

  const refreshCatalog = useCallback(async (endpointUrl: string) => {
    setCatalogLoading(true);
    try {
      const list = await listLemonadeModels(endpointUrl);
      const map: Record<string, LemonadeModelStatus> = {};
      for (const m of list) {
        map[m.id] = m;
      }
      setCatalogMap(map);
      setCatalogOnline(true);
    } catch {
      setCatalogOnline(false);
    } finally {
      setCatalogLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!open || !settings) return;
    setActiveEngine(settings.active_engine);
    setLocalEndpoint(settings.local_endpoint);
    setLocalAgentId(settings.local_agent_id);
    setCloudProvider(settings.cloud_provider);
    setCloudModel(settings.cloud_model);
    setNewToken("");
    setClearToken(false);
    setProbe(null);
    setErr(null);
    setInfoMsg(null);
    setConfirmDeleteId(null);
    void refreshCatalog(settings.local_endpoint);
  }, [open, settings, refreshCatalog]);

  useEffect(() => {
    if (!open) return;
    let unlisten: (() => void) | undefined;
    void subscribeLemonadeModelProgress((ev) => {
      setDownloadProgress(ev);
      if (ev.status === "SUCCEEDED") {
        setDownloadingId(null);
      } else if (ev.status === "FAILED") {
        setDownloadingId(null);
        setErr(ev.detail);
      }
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, [open]);

  if (!open) return null;

  const isDark = theme === "dark";
  const selectedAgent =
    LOCAL_AGENT_PROFILES.find((a) => a.id === localAgentId) ??
    LOCAL_AGENT_PROFILES[0];

  const spiderData = [
    { axis: "Speed", agent: selectedAgent.ratings.speed, baseline: BASELINE_RATINGS.speed },
    { axis: "Reasoning", agent: selectedAgent.ratings.reasoning, baseline: BASELINE_RATINGS.reasoning },
    { axis: "Finance/Math", agent: selectedAgent.ratings.finance, baseline: BASELINE_RATINGS.finance },
    { axis: "Low RAM/CPU", agent: selectedAgent.ratings.efficiency, baseline: BASELINE_RATINGS.efficiency },
    { axis: "JSON/Tools", agent: selectedAgent.ratings.tools, baseline: BASELINE_RATINGS.tools },
    { axis: "Malay/EN", agent: selectedAgent.ratings.malayEn, baseline: BASELINE_RATINGS.malayEn },
  ];

  const totalStorageGb = LOCAL_AGENT_PROFILES.reduce((sum, agent) => {
    const info = catalogMap[agent.id];
    return info?.downloaded ? sum + info.size_gb : sum;
  }, 0);

  const handleProbe = async () => {
    setProbing(true);
    setErr(null);
    try {
      const res = await probeLemonadeServer(localEndpoint);
      setProbe(res);
      await refreshCatalog(localEndpoint);
    } finally {
      setProbing(false);
    }
  };

  const handleDownloadModel = async (modelId: string) => {
    if (downloadingId) return;
    setErr(null);
    setInfoMsg(null);
    setConfirmDeleteId(null);
    setDownloadingId(modelId);
    setDownloadProgress({
      model_id: modelId,
      status: "DOWNLOADING",
      progress_pct: 1,
      detail: `Starting download for ${modelId}...`,
    });
    try {
      const msg = await pullLemonadeModel(modelId);
      setInfoMsg(msg);
      await refreshCatalog(localEndpoint);
    } catch (error) {
      setErr(error instanceof Error ? error.message : String(error));
    } finally {
      setDownloadingId(null);
    }
  };

  const handleDeleteModel = async (modelId: string) => {
    if (confirmDeleteId !== modelId) {
      setConfirmDeleteId(modelId);
      return;
    }
    setConfirmDeleteId(null);
    setDeletingId(modelId);
    setErr(null);
    setInfoMsg(null);
    try {
      const msg = await deleteLemonadeModel(modelId);
      setInfoMsg(msg);
      await refreshCatalog(localEndpoint);
    } catch (error) {
      setErr(error instanceof Error ? error.message : String(error));
    } finally {
      setDeletingId(null);
    }
  };

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    setErr(null);
    try {
      const saved = await saveAiSettings({
        active_engine: activeEngine,
        local_endpoint: localEndpoint.trim(),
        local_agent_id: localAgentId,
        cloud_provider: cloudProvider,
        cloud_model: cloudModel.trim(),
        new_api_token: newToken.trim() ? newToken.trim() : null,
        clear_api_token: clearToken,
      });
      setNewToken("");
      onSaved(saved);
      onClose();
    } catch (error) {
      setErr(error instanceof Error ? error.message : String(error));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-4">
      <button
        type="button"
        aria-label="Close AI settings"
        onClick={onClose}
        className="fixed inset-0 bg-black/60 backdrop-blur-[2px]"
      />
      <form
        onSubmit={(e) => void handleSave(e)}
        className="surface-card relative z-10 flex max-h-[92vh] w-full max-w-4xl flex-col overflow-hidden rounded-2xl shadow-2xl"
      >
        {/* Header */}
        <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-6 py-4">
          <div className="flex items-center gap-3">
            <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-sky-500/15 text-sky-400">
              <Settings className="h-4 w-4" />
            </div>
            <div>
              <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                AI Engine & Local Agent Settings
              </h3>
              <p className="text-[11px] text-[var(--text-muted)]">
                Download, select, or delete Lemonade local models & manage your API token
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1.5 text-[var(--text-muted)] hover:bg-[var(--bg-surface-elevated)]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Body */}
        <div className="scroll-region-y flex-1 space-y-6 p-6 text-xs">
          {err && (
            <div className="rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-2.5 text-rose-400">
              {err}
            </div>
          )}
          {infoMsg && (
            <div className="rounded-xl border border-emerald-500/40 bg-emerald-500/10 px-4 py-2.5 text-emerald-400">
              {infoMsg}
            </div>
          )}

          {/* Section 1: Local Agent Storage Manager + Community Spider Chart */}
          <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
            <div className="space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="inline-flex items-center gap-1.5 font-semibold text-[var(--text-primary)]">
                  <Cpu className="h-4 w-4 text-emerald-500" />
                  Local AI Models
                </span>
                <span className="font-mono-num inline-flex items-center gap-1 rounded-full bg-sky-500/15 px-2.5 py-0.5 text-[10px] font-semibold text-sky-400">
                  <HardDrive className="h-3 w-3" />
                  {catalogOnline
                    ? `Storage: ${totalStorageGb.toFixed(2)} GB`
                    : catalogLoading
                      ? "Checking..."
                      : "Server Offline"}
                </span>
              </div>

              <div className="space-y-2.5">
                {LOCAL_AGENT_PROFILES.map((agent) => {
                  const isSelected = agent.id === localAgentId;
                  const status = catalogMap[agent.id];
                  const isDownloaded = Boolean(status?.downloaded);
                  const displaySize = status
                    ? `${status.size_gb.toFixed(2)} GB`
                    : agent.sizeLabel;
                  const isPullingThis = downloadingId === agent.id;
                  const isDeletingThis = deletingId === agent.id;
                  const isConfirmingDel = confirmDeleteId === agent.id;

                  return (
                    <div
                      key={agent.id}
                      role="button"
                      tabIndex={0}
                      onClick={() => setLocalAgentId(agent.id)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" || e.key === " ") {
                          e.preventDefault();
                          setLocalAgentId(agent.id);
                        }
                      }}
                      className={`cursor-pointer rounded-xl border p-3 transition-colors ${
                        isSelected
                          ? "border-sky-500 bg-sky-500/12 ring-1 ring-sky-500/30"
                          : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] hover:border-[var(--border-active)]"
                      }`}
                    >
                      <div className="flex items-start justify-between gap-2">
                        <div className="min-w-0">
                          <div className="flex flex-wrap items-center gap-1.5">
                            <p className="truncate font-semibold text-[var(--text-primary)]">
                              {agent.name}
                            </p>
                            {isDownloaded ? (
                              <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-[9px] font-semibold text-emerald-400">
                                Downloaded • {displaySize}
                              </span>
                            ) : (
                              <span className="rounded-full bg-slate-500/15 px-2 py-0.5 text-[9px] font-medium text-[var(--text-muted)]">
                                {catalogOnline
                                  ? `Not Installed • ${displaySize}`
                                  : displaySize}
                              </span>
                            )}
                          </div>
                          <p className="mt-0.5 truncate text-[10px] text-[var(--text-muted)]">
                            {agent.family} •{" "}
                            <span className="font-mono-num">{agent.id}</span>
                          </p>
                        </div>
                        <span className="font-mono-num shrink-0 rounded-md bg-black/15 px-2 py-0.5 text-[11px] font-bold text-emerald-500 dark:bg-white/10">
                          {agent.overallRating.toFixed(1)}
                        </span>
                      </div>

                      {/* Download Progress Bar */}
                      {isPullingThis && downloadProgress && (
                        <div className="mt-2.5 space-y-1">
                          <div className="flex items-center justify-between text-[10px] text-sky-400">
                            <span className="truncate pr-2">
                              {downloadProgress.detail}
                            </span>
                            <span className="font-mono-num shrink-0 font-semibold">
                              {downloadProgress.progress_pct}%
                            </span>
                          </div>
                          <div className="h-1.5 w-full overflow-hidden rounded-full bg-slate-700/50">
                            <div
                              className="h-full rounded-full bg-gradient-to-r from-sky-400 to-emerald-400 transition-all duration-300"
                              style={{
                                width: `${Math.max(2, downloadProgress.progress_pct)}%`,
                              }}
                            />
                          </div>
                        </div>
                      )}

                      {/* Action Row: Select / Download / Delete */}
                      <div
                        className="mt-2.5 flex flex-wrap items-center gap-1.5"
                        onClick={(e) => e.stopPropagation()}
                      >
                        <button
                          type="button"
                          onClick={() => setLocalAgentId(agent.id)}
                          className={`inline-flex items-center gap-1 rounded-lg px-2.5 py-1 text-[10px] font-semibold transition-colors ${
                            isSelected
                              ? "bg-sky-600 text-white"
                              : "border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:border-sky-500/45 hover:text-sky-400"
                          }`}
                        >
                          {isSelected ? (
                            <>
                              <CheckCircle2 className="h-3 w-3" />
                              Selected
                            </>
                          ) : (
                            "Select (Use)"
                          )}
                        </button>

                        {!isDownloaded && (
                          <button
                            type="button"
                            disabled={!catalogOnline || Boolean(downloadingId)}
                            onClick={() => void handleDownloadModel(agent.id)}
                            className="inline-flex items-center gap-1 rounded-lg border border-emerald-500/40 bg-emerald-500/12 px-2.5 py-1 text-[10px] font-semibold text-emerald-400 hover:bg-emerald-500/20 disabled:opacity-40"
                            title={
                              !catalogOnline
                                ? "Start Lemonade Server to download models"
                                : `Download ${agent.id}`
                            }
                          >
                            {isPullingThis ? (
                              <>
                                <Loader2 className="h-3 w-3 animate-spin" />
                                Downloading...
                              </>
                            ) : (
                              <>
                                <Download className="h-3 w-3" />
                                Download
                              </>
                            )}
                          </button>
                        )}

                        {isDownloaded && (
                          <button
                            type="button"
                            disabled={isDeletingThis || Boolean(downloadingId)}
                            onClick={() => void handleDeleteModel(agent.id)}
                            onBlur={() => {
                              if (isConfirmingDel) {
                                window.setTimeout(
                                  () =>
                                    setConfirmDeleteId((cur) =>
                                      cur === agent.id ? null : cur
                                    ),
                                  180
                                );
                              }
                            }}
                            className={`inline-flex items-center gap-1 rounded-lg border px-2.5 py-1 text-[10px] font-semibold transition-colors disabled:opacity-40 ${
                              isConfirmingDel
                                ? "border-rose-500 bg-rose-600 text-white hover:bg-rose-500"
                                : "border-rose-500/35 bg-rose-500/10 text-rose-400 hover:bg-rose-500/20"
                            }`}
                            title={`Delete ${agent.id} to free disk space`}
                          >
                            {isDeletingThis ? (
                              <>
                                <Loader2 className="h-3 w-3 animate-spin" />
                                Deleting...
                              </>
                            ) : (
                              <>
                                <Trash2 className="h-3 w-3" />
                                {isConfirmingDel ? "Confirm?" : "Delete"}
                              </>
                            )}
                          </button>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>

            {/* Spider (Radar) Chart Panel */}
            <div className="surface-elevated flex flex-col justify-between rounded-2xl p-4">
              <div>
                <div className="flex items-center justify-between">
                  <h4 className="text-xs font-semibold text-[var(--text-primary)]">
                    Community Benchmark Spider Chart
                  </h4>
                  <span className="text-[10px] text-[var(--text-muted)]">
                    Scale: 0–10 vs Ryzen Baseline
                  </span>
                </div>
                <p className="mt-1 text-[11px] text-[var(--text-secondary)]">
                  {selectedAgent.summary}
                </p>
              </div>

              <div className="my-2 h-64 w-full">
                <ResponsiveContainer width="100%" height="100%">
                  <RadarChart cx="50%" cy="50%" outerRadius="74%" data={spiderData}>
                    <PolarGrid
                      stroke={isDark ? "rgba(148,163,184,0.22)" : "#cbd5e1"}
                    />
                    <PolarAngleAxis
                      dataKey="axis"
                      tick={{ fill: isDark ? "#cbd5e1" : "#334155", fontSize: 11 }}
                    />
                    <PolarRadiusAxis
                      angle={30}
                      domain={[0, 10]}
                      tick={{ fill: isDark ? "#64748b" : "#94a3b8", fontSize: 9 }}
                    />
                    <Radar
                      name="Balanced Baseline"
                      dataKey="baseline"
                      stroke="#64748b"
                      fill="#64748b"
                      fillOpacity={0.14}
                      strokeDasharray="4 4"
                    />
                    <Radar
                      name={selectedAgent.name}
                      dataKey="agent"
                      stroke="#38bdf8"
                      fill="#38bdf8"
                      fillOpacity={0.35}
                      strokeWidth={2}
                    />
                    <Tooltip
                      contentStyle={{
                        backgroundColor: isDark ? "#0f172a" : "#ffffff",
                        borderColor: isDark ? "rgba(148,163,184,0.25)" : "#cbd5e1",
                        borderRadius: "10px",
                        fontSize: "11px",
                        color: isDark ? "#f8fafc" : "#0f172a",
                      }}
                    />
                  </RadarChart>
                </ResponsiveContainer>
              </div>

              <div className="space-y-1 rounded-lg bg-black/15 px-3 py-2 text-[10px] dark:bg-slate-950/60">
                <p className="text-[var(--text-muted)]">
                  Backend:{" "}
                  <span className="text-[var(--text-primary)]">
                    {selectedAgent.backend}
                  </span>
                </p>
                <p className="text-[var(--text-muted)]">
                  Community Rating:{" "}
                  <span className="font-mono-num font-semibold text-emerald-400">
                    {selectedAgent.overallRating.toFixed(1)} / 10
                  </span>
                </p>
                <p className="font-mono-num truncate text-sky-400">
                  {selectedAgent.pullCommand}
                </p>
              </div>
            </div>
          </div>

          {/* Section 2: Local Lemonade Server Connection */}
          <div className="surface-elevated space-y-3 rounded-2xl p-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="inline-flex items-center gap-1.5 font-semibold text-[var(--text-primary)]">
                <Radio className="h-4 w-4 text-sky-400" />
                Local AMD Lemonade Server Endpoint
              </span>
              <button
                type="button"
                disabled={probing}
                onClick={() => void handleProbe()}
                className="inline-flex items-center gap-1.5 rounded-lg bg-sky-600 px-3 py-1.5 text-[11px] font-semibold text-white hover:bg-sky-500 disabled:opacity-50"
              >
                {probing ? "Probing..." : "Test Connection"}
              </button>
            </div>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
              <input
                type="text"
                value={localEndpoint}
                onChange={(e) => setLocalEndpoint(e.target.value)}
                placeholder="http://localhost:13305/v1"
                className="font-mono-num rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500 sm:col-span-2"
              />
              <select
                value={activeEngine}
                onChange={(e) => setActiveEngine(e.target.value)}
                className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
              >
                <option value="IGPU_780M">Lemonade (Local GPU)</option>
                <option value="NPU_XDNA1">ONNX (Local NPU)</option>
                <option value="CLOUD_GEMINI">Cloud API</option>
              </select>
            </div>

            {probe && (
              <div
                className={`flex items-start gap-2 rounded-lg px-3 py-2 text-[11px] ${
                  probe.online
                    ? "border border-emerald-500/35 bg-emerald-500/10 text-emerald-500"
                    : "border border-amber-500/35 bg-amber-500/10 text-amber-400"
                }`}
              >
                {probe.online ? (
                  <CheckCircle2 className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                ) : (
                  <WifiOff className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                )}
                <div>
                  <p className="font-semibold">{probe.message}</p>
                  {probe.models.length > 0 && (
                    <p className="font-mono-num mt-0.5 text-[10px] opacity-85">
                      Models: {probe.models.join(", ")}
                    </p>
                  )}
                </div>
              </div>
            )}

            <p className="text-[11px] text-[var(--text-muted)]">
              Tip: Only download the models you actively need — use <strong>Delete</strong> above anytime to free SSD space.
            </p>
          </div>

          {/* Section 3: AI Token Key (Ubuntu-Style Password Dots) */}
          <div className="surface-elevated space-y-3 rounded-2xl p-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="inline-flex items-center gap-1.5 font-semibold text-[var(--text-primary)]">
                <KeyRound className="h-4 w-4 text-indigo-400" />
                AI API Token Key (Masked Input)
              </span>
              {settings?.has_api_token && !clearToken && (
                <span className="font-mono-num inline-flex items-center gap-1.5 rounded-full bg-emerald-500/15 px-2.5 py-0.5 text-[10px] font-semibold text-emerald-500">
                  Saved: {settings.masked_token_dots}
                </span>
              )}
            </div>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div>
                <label className="mb-1 block font-medium text-[var(--text-muted)]">
                  Cloud Provider
                </label>
                <select
                  value={cloudProvider}
                  onChange={(e) => {
                    const p = e.target.value;
                    setCloudProvider(p);
                    if (p === "gemini") setCloudModel("gemini-2.5-flash");
                    else if (p === "openai") setCloudModel("gpt-4o-mini");
                    else setCloudModel("qwen/qwen-2.5-7b-instruct");
                  }}
                  className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
                >
                  <option value="gemini">Google Gemini API</option>
                  <option value="openai">OpenAI API</option>
                  <option value="openrouter">OpenRouter / Custom</option>
                </select>
              </div>
              <div>
                <label className="mb-1 block font-medium text-[var(--text-muted)]">
                  Model Name
                </label>
                <input
                  type="text"
                  value={cloudModel}
                  onChange={(e) => setCloudModel(e.target.value)}
                  className="font-mono-num w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
                />
              </div>
            </div>

            <div className="flex items-center gap-2">
              <input
                type="password"
                autoComplete="new-password"
                spellCheck={false}
                value={newToken}
                onChange={(e) => {
                  setNewToken(e.target.value);
                  if (clearToken) setClearToken(false);
                }}
                placeholder={
                  settings?.has_api_token && !clearToken
                    ? "•••••••••••• (paste new key to replace)"
                    : "Paste API token here (hidden as dots)..."
                }
                className="font-mono-num flex-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 tracking-widest text-[var(--text-primary)] outline-none focus:border-indigo-500"
              />
              {settings?.has_api_token && (
                <button
                  type="button"
                  onClick={() => {
                    setClearToken(true);
                    setNewToken("");
                  }}
                  className="inline-flex shrink-0 items-center gap-1 rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-2 text-[11px] font-semibold text-rose-400 hover:bg-rose-500/20"
                  title="Remove stored API token"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                  Clear
                </button>
              )}
            </div>
            <p className="text-[10px] text-[var(--text-muted)]">
              Tokens render strictly as masked password dots (no plaintext reveal) and are stored locally in <code>Workspace\Database\workspace.db</code>. Never returned in plaintext to the UI.
            </p>
          </div>
        </div>

        {/* Footer */}
        <div className="flex items-center justify-end gap-2.5 border-t border-[var(--border-subtle)] px-6 py-4">
          <button
            type="button"
            onClick={onClose}
            className="rounded-xl border border-[var(--border-subtle)] px-4 py-2 text-xs font-semibold text-[var(--text-secondary)] hover:bg-[var(--bg-surface-elevated)]"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={saving}
            className="inline-flex items-center gap-1.5 rounded-xl bg-sky-600 px-5 py-2 text-xs font-semibold text-white shadow-sm hover:bg-sky-500 disabled:opacity-50"
          >
            <Save className="h-3.5 w-3.5" />
            {saving ? "Saving..." : "Save AI Settings"}
          </button>
        </div>
      </form>
    </div>
  );
};
