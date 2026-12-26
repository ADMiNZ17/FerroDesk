import React, { useEffect, useState } from "react";
import {
  Bar,
  BarChart,
  CartesianGrid,
  PolarAngleAxis,
  PolarGrid,
  PolarRadiusAxis,
  Radar,
  RadarChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import { Cloud, Cpu, Play, Sparkles, Zap } from "lucide-react";
import {
  fetchAiSettings,
  fetchNpuStatus,
  getCudaRuntimeStatus,
  LOCAL_AGENT_PROFILES,
} from "../lib/tauri";
import {
  classifyGpus,
  getFrameworkUiProfile,
  hasRealNpu,
  type FrameworkUiProfile,
} from "../lib/hardwareUi";
import { BusinessChatPanel } from "../components/BusinessChatPanel";
import type {
  ActivityState,
  AiSettingsView,
  CudaRuntimeStatus,
  DashboardSnapshot,
  NpuStatusInfo,
  QosMode,
  SystemHardwareReport,
  ThemeMode,
  WorkspaceStatus,
} from "../types/app";

interface AnalyticsAiViewProps {
  workspace: WorkspaceStatus;
  dashboard: DashboardSnapshot;
  theme: ThemeMode;
  activityState: ActivityState;
  testingMode: boolean;
  qosMode: QosMode;
  reducedMotion: boolean;
  aiSettingsVersion: number;
  hardwareReport?: SystemHardwareReport | null;
  activeAiFramework?: string;
  onTriggerTest: (jobType: string, accelerator: string) => void;
  onOpenSettings: () => void;
  onNotify: (msg: string, isError?: boolean) => void;
}

type AiEngineId = "IGPU_780M" | "NPU_XDNA1" | "CLOUD_GEMINI";

const RUNTIME_CHAIN_KEY = "ferrodesk_runtime_chain_v1";
const LEGACY_RUNTIME_CHAIN_KEY = "admnz_ssm_runtime_chain_v1";

function buildRuntimePresets(
  fw: FrameworkUiProfile
): { label: string; cleanLabel: string; engines: AiEngineId[] }[] {
  if (fw.usesCuda) {
    return [
      { label: "CUDA dGPU Only", cleanLabel: "Local AI", engines: ["IGPU_780M"] },
      { label: "CUDA Worker Only", cleanLabel: "Instant Mode", engines: ["NPU_XDNA1"] },
      { label: "CUDA dGPU + Worker", cleanLabel: "Local AI + Instant", engines: ["IGPU_780M", "NPU_XDNA1"] },
      { label: "CUDA dGPU + Cloud", cleanLabel: "Local AI + Cloud", engines: ["IGPU_780M", "CLOUD_GEMINI"] },
      { label: "Cloud + CUDA Hybrid", cleanLabel: "Cloud + Local (Hybrid)", engines: ["CLOUD_GEMINI", "NPU_XDNA1", "IGPU_780M"] },
    ];
  }
  if (fw.usesOpenVino) {
    return [
      { label: "OpenVINO GPU", cleanLabel: "Local AI", engines: ["IGPU_780M"] },
      { label: "OpenVINO NPU", cleanLabel: "Instant Mode", engines: ["NPU_XDNA1"] },
      { label: "NPU 1st + GPU 2nd", cleanLabel: "Instant + Local AI", engines: ["NPU_XDNA1", "IGPU_780M"] },
      { label: "GPU 1st + NPU 2nd", cleanLabel: "Local AI + Instant", engines: ["IGPU_780M", "NPU_XDNA1"] },
      { label: "Cloud + OpenVINO", cleanLabel: "Cloud + Local (Hybrid)", engines: ["CLOUD_GEMINI", "NPU_XDNA1", "IGPU_780M"] },
    ];
  }
  return [
    { label: "iGPU Only", cleanLabel: "Local AI", engines: ["IGPU_780M"] },
    { label: "NPU Only", cleanLabel: "Instant Mode", engines: ["NPU_XDNA1"] },
    { label: "NPU 1st + iGPU 2nd", cleanLabel: "Instant + Local AI", engines: ["NPU_XDNA1", "IGPU_780M"] },
    { label: "iGPU 1st + NPU 2nd", cleanLabel: "Local AI + Instant", engines: ["IGPU_780M", "NPU_XDNA1"] },
    { label: "Cloud Main + NPU + iGPU", cleanLabel: "Cloud + Local (Hybrid)", engines: ["CLOUD_GEMINI", "NPU_XDNA1", "IGPU_780M"] },
  ];
}

function isEngineId(v: string): v is AiEngineId {
  return v === "IGPU_780M" || v === "NPU_XDNA1" || v === "CLOUD_GEMINI";
}

function loadSavedRuntimeChain(): AiEngineId[] | null {
  try {
    const raw =
      window.localStorage.getItem(RUNTIME_CHAIN_KEY) ??
      window.localStorage.getItem(LEGACY_RUNTIME_CHAIN_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw);
    if (Array.isArray(parsed)) {
      const valid = parsed.filter((x): x is AiEngineId => typeof x === "string" && isEngineId(x));
      if (valid.length > 0) return Array.from(new Set(valid));
    }
  } catch {
    // ignore storage errors
  }
  return null;
}

function serializeRuntimeChain(engines: AiEngineId[]): string {
  if (engines.length >= 3) {
    return "CLOUD_GEMINI+NPU_XDNA1+IGPU_780M";
  }
  return engines.join("+");
}

function shortName(
  id: AiEngineId,
  testingMode: boolean,
  fw: FrameworkUiProfile
): string {
  if (!testingMode) {
    if (id === "IGPU_780M") return "Local AI";
    if (id === "NPU_XDNA1") return "Instant Mode";
    return "Cloud";
  }
  if (fw.usesCuda) {
    if (id === "IGPU_780M") return "CUDA dGPU";
    if (id === "NPU_XDNA1") return "CUDA Worker";
    return "Cloud";
  }
  if (fw.usesOpenVino) {
    if (id === "IGPU_780M") return "OpenVINO GPU";
    if (id === "NPU_XDNA1") return "OpenVINO NPU";
    return "Cloud";
  }
  if (id === "IGPU_780M") return "iGPU";
  if (id === "NPU_XDNA1") return "NPU";
  return "Cloud";
}

function getEngineRoleBadge(
  id: AiEngineId,
  selected: AiEngineId[]
): { label: string; style: string } | null {
  const idx = selected.indexOf(id);
  if (idx === -1) return null;

  if (selected.length === 1) {
    return {
      label: "Standalone",
      style: "bg-sky-500/20 text-sky-300 ring-1 ring-sky-400/40",
    };
  }

  if (selected.length >= 3) {
    if (id === "CLOUD_GEMINI") {
      return {
        label: "Main • Internet",
        style: "bg-indigo-500/25 text-indigo-300 ring-1 ring-indigo-400/45",
      };
    }
    if (id === "NPU_XDNA1") {
      return {
        label: "1st • Filter",
        style: "bg-emerald-500/25 text-emerald-300 ring-1 ring-emerald-400/45",
      };
    }
    return {
      label: "2nd • Decoder",
      style: "bg-sky-500/25 text-sky-300 ring-1 ring-sky-400/45",
    };
  }

  // Exactly 2 engines selected
  if (idx === 0) {
    return {
      label: id === "NPU_XDNA1" ? "1st • Filter" : "1st • Primary",
      style:
        id === "NPU_XDNA1"
          ? "bg-emerald-500/25 text-emerald-300 ring-1 ring-emerald-400/45"
          : "bg-sky-500/25 text-sky-300 ring-1 ring-sky-400/45",
    };
  }

  const firstIsNpu = selected[0] === "NPU_XDNA1";
  return {
    label: firstIsNpu ? "2nd • Active Agent" : "2nd • Fallback",
    style: firstIsNpu
      ? "bg-indigo-500/25 text-indigo-300 ring-1 ring-indigo-400/45"
      : "bg-amber-500/20 text-amber-300 ring-1 ring-amber-400/40",
  };
}

function buildPipelineSummary(
  selected: AiEngineId[],
  testingMode: boolean,
  fw: FrameworkUiProfile
): string {
  if (!testingMode) {
    if (selected.length === 1) {
      return `${shortName(selected[0], false, fw)} (Active)`;
    }
    if (selected.length >= 3) {
      return "Cloud + Instant Mode + Local AI";
    }
    return `${shortName(selected[0], false, fw)} → ${shortName(selected[1], false, fw)}`;
  }
  if (selected.length === 1) {
    return `${shortName(selected[0], true, fw)} (Standalone)`;
  }
  if (selected.length >= 3) {
    return `Cloud (Main) + ${shortName("NPU_XDNA1", true, fw)} (1st Filter) + ${shortName("IGPU_780M", true, fw)} (2nd Decoder)`;
  }
  if (selected[0] === "NPU_XDNA1") {
    return `${shortName("NPU_XDNA1", true, fw)} (1st Filter) → ${shortName(selected[1], true, fw)} (2nd Active Agent)`;
  }
  return `${shortName(selected[0], true, fw)} (1st Primary) → ${shortName(selected[1], true, fw)} (2nd Fallback)`;
}

function arraysEqual(a: AiEngineId[], b: AiEngineId[]): boolean {
  return a.length === b.length && a.every((v, i) => v === b[i]);
}

export const AnalyticsAiView: React.FC<AnalyticsAiViewProps> = ({
  workspace,
  dashboard,
  theme,
  activityState,
  testingMode,
  qosMode,
  reducedMotion,
  aiSettingsVersion,
  hardwareReport,
  activeAiFramework,
  onTriggerTest,
  onOpenSettings,
  onNotify,
}) => {
  const [selectedEngines, setSelectedEngines] = useState<AiEngineId[]>(
    () => loadSavedRuntimeChain() ?? ["IGPU_780M"]
  );
  const [settings, setSettings] = useState<AiSettingsView | null>(null);
  const [npuStatus, setNpuStatus] = useState<NpuStatusInfo | null>(null);
  const [cudaRuntime, setCudaRuntime] = useState<CudaRuntimeStatus | null>(null);

  const fwProfile = getFrameworkUiProfile(activeAiFramework, hardwareReport);
  const gpuInventory = classifyGpus(hardwareReport);
  const npuDetected = hasRealNpu(hardwareReport);
  const runtimePresets = buildRuntimePresets(fwProfile);

  const isDark = theme === "dark";
  const isBusy = activityState !== "idle";
  const serializedChain = serializeRuntimeChain(selectedEngines);
  const displayAcceleratorChain = selectedEngines
    .map((e) => {
      if (e === "IGPU_780M") return fwProfile.primaryAcceleratorTag;
      if (e === "NPU_XDNA1") return fwProfile.usesCuda ? "CUDA_WORKER" : "NPU_XDNA1";
      return "CLOUD_GEMINI";
    })
    .join("+");
  const pipelineLabel = buildPipelineSummary(selectedEngines, testingMode, fwProfile);

  useEffect(() => {
    try {
      window.localStorage.setItem(RUNTIME_CHAIN_KEY, JSON.stringify(selectedEngines));
    } catch {
      // ignore storage errors
    }
  }, [selectedEngines]);

  useEffect(() => {
    void fetchNpuStatus().then(setNpuStatus).catch(() => {});
    if (fwProfile.usesCuda) {
      void getCudaRuntimeStatus().then(setCudaRuntime).catch(() => {});
    }
    void fetchAiSettings()
      .then((s) => {
        setSettings(s);
        if (!loadSavedRuntimeChain()) {
          const parts = s.active_engine
            .split("+")
            .map((p) => p.trim())
            .filter(isEngineId);
          if (parts.length > 0) {
            setSelectedEngines(Array.from(new Set(parts)));
          }
        }
      })
      .catch(() => {});
  }, [aiSettingsVersion, fwProfile.usesCuda]);

  const toggleEngine = (id: AiEngineId) => {
    setSelectedEngines((prev) => {
      if (prev.includes(id)) {
        if (prev.length === 1) return prev; // Keep at least one runtime active
        return prev.filter((item) => item !== id);
      }
      return [...prev, id];
    });
  };

  const isCudaServerRunning = Boolean(
    fwProfile.usesCuda &&
      cudaRuntime?.llama_server_running &&
      cudaRuntime.running_model_id
  );
  const effectiveModelId = isCudaServerRunning
    ? cudaRuntime!.running_model_id!
    : settings?.local_agent_id;

  const activeAgent =
    LOCAL_AGENT_PROFILES.find((a) => a.id === effectiveModelId) ??
    LOCAL_AGENT_PROFILES[0];

  const cudaGpuDisplayName = (
    cudaRuntime?.gpu_name ||
    gpuInventory.dedicatedGpu?.name ||
    gpuInventory.primary?.name ||
    "CUDA GPU"
  ).replace(/^NVIDIA\s+GeForce\s+/i, "");

  const spiderPreview = [
    { axis: "Speed", score: activeAgent.ratings.speed },
    { axis: "Reason", score: activeAgent.ratings.reasoning },
    { axis: "Finance", score: activeAgent.ratings.finance },
    { axis: "Low CPU", score: activeAgent.ratings.efficiency },
    { axis: "Tools", score: activeAgent.ratings.tools },
    { axis: "MY/EN", score: activeAgent.ratings.malayEn },
  ];

  // Aggregate real cashflow breakdown by category from SQLite
  const catMap = new Map<string, { category: string; inflow: number; outflow: number }>();
  for (const e of dashboard.cashflow_entries) {
    const existing = catMap.get(e.tax_category_name) ?? {
      category: e.tax_category_name,
      inflow: 0,
      outflow: 0,
    };
    if (e.flow_type === "INFLOW") existing.inflow += e.amount_sen / 100;
    else existing.outflow += e.amount_sen / 100;
    catMap.set(e.tax_category_name, existing);
  }
  const categoryChartData = Array.from(catMap.values()).slice(0, 6);

  const engines: {
    id: AiEngineId;
    name: string;
    subtitle: string;
    detail: string;
    badge: string;
    icon: React.ComponentType<{ className?: string }>;
  }[] = [
    {
      id: "IGPU_780M",
      name: testingMode ? fwProfile.primaryEngineCardTitle : "Local AI Assistant",
      subtitle: testingMode
        ? fwProfile.usesCuda && cudaRuntime?.llama_server_running
          ? `${cudaRuntime.endpoint} • Online`
          : (settings?.local_endpoint ?? fwProfile.defaultEndpoint)
        : "Private On-Device Assistant",
      detail: testingMode
        ? fwProfile.usesCuda &&
          cudaRuntime?.llama_server_running &&
          cudaRuntime.running_model_id
          ? `Running: ${cudaRuntime.running_model_id}`
          : `Active Agent: ${activeAgent.name} (${activeAgent.overallRating}/10)`
        : `Active Model: ${activeAgent.name}`,
      badge: testingMode
        ? fwProfile.usesCuda && cudaRuntime && cudaRuntime.vram_total_mb > 0
          ? `${cudaRuntime.llama_server_running ? "Online" : "CUDA"} • ${(
              cudaRuntime.vram_free_mb / 1024
            ).toFixed(1)}/${(cudaRuntime.vram_total_mb / 1024).toFixed(1)} GB Free`
          : fwProfile.primaryEngineCardBadge
        : "Local AI",
      icon: Cpu,
    },
    {
      id: "NPU_XDNA1",
      name: testingMode ? fwProfile.secondaryEngineCardTitle : "Instant Business Engine",
      subtitle: testingMode
        ? fwProfile.usesCuda
          ? cudaRuntime?.cuda_worker_online
            ? `${cudaRuntime.cuda_worker_provider} (:13306 Online)`
            : "PyTorch cu126 • ONNX Runtime GPU (:13306)"
          : npuStatus?.online
            ? npuStatus.npu_hardware_active
              ? "VitisAI EP • XDNA 1 NPU Active"
              : "ONNX INT8 (0% GPU • Low RAM)"
            : fwProfile.usesOpenVino
              ? "OpenVINO Runtime (AUTO:NPU,GPU,CPU)"
              : "ONNX Runtime (VitisAI EP Ready)"
        : "Fast Offline Assistant Ready",
      detail: testingMode
        ? fwProfile.usesCuda
          ? gpuInventory.hasDualPhysicalGpu
            ? `Dual GPU: ${gpuInventory.physical.map((g) => g.name).join(" + ")}`
            : (cudaRuntime?.gpu_name || gpuInventory.primary?.name || "NVIDIA CUDA GPU")
          : npuStatus?.online
            ? "multilingual-e5-small • Intent + LHDN Classifier"
            : npuDetected
              ? (hardwareReport?.npu_name ?? workspace.hardware.npu)
              : "No dedicated NPU detected"
        : "Instant Ledger Insights",
      badge: testingMode
        ? fwProfile.usesCuda
          ? cudaRuntime?.cuda_worker_online
            ? "CUDA Worker Live"
            : fwProfile.secondaryEngineCardBadge
          : npuStatus?.npu_hardware_active
            ? "NPU 0 Live"
            : fwProfile.secondaryEngineCardBadge
        : "Instant Mode",
      icon: Zap,
    },
    {
      id: "CLOUD_GEMINI",
      name: testingMode ? "Cloud AI API (Pluggable)" : "Cloud AI Assistant",
      subtitle: testingMode
        ? settings
          ? `${settings.cloud_provider} • ${settings.cloud_model}`
          : "Gemini / OpenAI"
        : "Online Search & Analysis",
      detail: settings?.has_api_token
        ? testingMode
          ? `Token stored: ${settings.masked_token_dots}`
          : "Connected & Ready"
        : "Configure token in Workspace → Settings",
      badge: "Web Grounding",
      icon: Cloud,
    },
  ];

  return (
    <div className="space-y-6">
      {/* Multi-Select Priority Runtime Bar + Preset Pills */}
      <div className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2.5">
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="mr-1 text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
              Presets:
            </span>
            {runtimePresets.map((preset) => {
              const isMatch = arraysEqual(selectedEngines, preset.engines);
              return (
                <button
                  key={preset.label}
                  type="button"
                  onClick={() => setSelectedEngines(preset.engines)}
                  className={`rounded-full px-3 py-1 text-[11px] font-semibold transition-colors ${
                    isMatch
                      ? "bg-sky-500/20 text-sky-400 ring-1 ring-sky-400/45"
                      : "bg-[var(--bg-surface-elevated)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  }`}
                >
                  {testingMode ? preset.label : preset.cleanLabel}
                </button>
              );
            })}
          </div>
          <span className="font-mono-num text-[11px] text-[var(--text-muted)]">
            Active:{" "}
            <strong className="font-semibold text-[var(--text-primary)]">
              {pipelineLabel}
            </strong>
          </span>
        </div>

        {/* Hybrid AI Accelerator Cards (Click-Order Priority Multi-Select) */}
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-3">
          {engines.map((eng) => {
            const Icon = eng.icon;
            const roleBadge = getEngineRoleBadge(eng.id, selectedEngines);
            const active = roleBadge !== null;
            return (
              <button
                key={eng.id}
                type="button"
                onClick={() => toggleEngine(eng.id)}
                className={`surface-card relative overflow-hidden rounded-2xl p-5 text-left transition-colors ${
                  active
                    ? "border-[var(--border-active)] ring-1 ring-sky-500/35"
                    : "opacity-80 hover:border-[var(--border-active)] hover:opacity-100"
                }`}
              >
                {active && isBusy && qosMode !== "eco" && !reducedMotion && (
                  <div
                    className="animate-aurora pointer-events-none absolute inset-0 opacity-20"
                    style={{ background: "var(--aurora-gradient)" }}
                  />
                )}
                <div className="relative">
                  <div className="flex items-start justify-between gap-2">
                    <div
                      className={`flex h-9 w-9 items-center justify-center rounded-xl ${
                        active
                          ? "bg-sky-500/20 text-sky-400"
                          : "bg-[var(--bg-surface-elevated)] text-[var(--text-muted)]"
                      }`}
                    >
                      <Icon className="h-4 w-4" />
                    </div>
                    <div className="flex flex-col items-end gap-1">
                      {roleBadge ? (
                        <span
                          className={`rounded-full px-2.5 py-0.5 text-[10px] font-bold ${roleBadge.style}`}
                        >
                          {roleBadge.label}
                        </span>
                      ) : (
                        <span className="rounded-full bg-[var(--bg-surface-elevated)] px-2.5 py-0.5 text-[10px] font-semibold text-[var(--text-muted)]">
                          Click to add
                        </span>
                      )}
                      <span className="text-[10px] text-[var(--text-muted)]">
                        {eng.badge}
                      </span>
                    </div>
                  </div>
                  <h4 className="mt-3 text-sm font-semibold text-[var(--text-primary)]">
                    {eng.name}
                  </h4>
                  <p className="mt-0.5 truncate text-xs text-[var(--accent-primary)]">
                    {eng.subtitle}
                  </p>
                  <p className="mt-2 font-mono-num truncate text-[11px] text-[var(--text-muted)]">
                    {eng.detail}
                  </p>
                </div>
              </button>
            );
          })}
        </div>
      </div>

      {/* Collapsible Dual-Language Business Intelligence ChatBot */}
      <BusinessChatPanel
        activeEngine={serializedChain}
        activePipelineLabel={pipelineLabel}
        qosMode={qosMode}
        reducedMotion={reducedMotion}
        testingMode={testingMode}
        onNotify={onNotify}
      />

      {/* Testing Mode Only: Run AI Pipeline Simulation */}
      {testingMode && (
        <div className="surface-card flex flex-wrap items-center justify-between gap-4 rounded-2xl border-amber-500/30 p-5">
          <div className="flex items-center gap-3">
            <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-emerald-500/15 text-emerald-500">
              <Sparkles className="h-5 w-5" />
            </div>
            <div>
              <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                Run AI Pipeline Simulation ({displayAcceleratorChain})
              </h3>
              <p className="text-xs text-[var(--text-muted)]">
                [Testing Mode] Emits real Rust background events driving the Aurora ribbon, pill progress & SQLite job log
              </p>
            </div>
          </div>
          <button
            type="button"
            disabled={isBusy}
            onClick={() => onTriggerTest("AI_ANALYSIS", displayAcceleratorChain)}
            className="inline-flex items-center gap-2 rounded-xl bg-emerald-600 px-4 py-2 text-xs font-semibold text-white shadow-sm transition-colors hover:bg-emerald-500 disabled:opacity-50"
          >
            <Play className="h-3.5 w-3.5" />
            {isBusy ? "Running Job..." : "Run Demo Analysis"}
          </button>
        </div>
      )}

      {/* Live Cashflow Category Breakdown (+ optional Spider Chart Guide in Testing Mode) */}
      <div className="grid grid-cols-1 gap-6 xl:grid-cols-3">
        <div
          className={`surface-card rounded-2xl p-5 ${
            testingMode ? "xl:col-span-2" : "xl:col-span-3"
          }`}
        >
          <div className="mb-4">
            <h3 className="text-sm font-semibold text-[var(--text-primary)]">
              Cashflow Breakdown by LHDN Category (Live SQLite)
            </h3>
            <p className="text-xs text-[var(--text-muted)]">
              Updates automatically as invoices are paid or expenses recorded
            </p>
          </div>
          {categoryChartData.length === 0 ? (
            <div className="flex h-64 flex-col items-center justify-center text-center text-xs text-[var(--text-muted)]">
              <p className="font-semibold text-[var(--text-secondary)]">
                No cashflow ledger entries yet
              </p>
              <p className="mt-1">
                Mark an Invoice as Paid or add entries in Cashflow & TCC to populate real charts here.
              </p>
            </div>
          ) : (
            <div className="h-64 w-full">
              <ResponsiveContainer width="100%" height="100%">
                <BarChart data={categoryChartData}>
                  <CartesianGrid
                    strokeDasharray="3 3"
                    stroke={isDark ? "rgba(148,163,184,0.12)" : "#e2e8f0"}
                  />
                  <XAxis
                    dataKey="category"
                    stroke={isDark ? "#94a3b8" : "#64748b"}
                    fontSize={11}
                  />
                  <YAxis stroke={isDark ? "#94a3b8" : "#64748b"} fontSize={12} />
                  <Tooltip
                    contentStyle={{
                      backgroundColor: isDark ? "#0f172a" : "#ffffff",
                      borderColor: isDark ? "rgba(148,163,184,0.2)" : "#cbd5e1",
                      borderRadius: "12px",
                      fontSize: "12px",
                      color: isDark ? "#f8fafc" : "#0f172a",
                    }}
                  />
                  <Bar dataKey="inflow" name="Inflow (RM)" fill="#34d399" radius={[6, 6, 0, 0]} />
                  <Bar dataKey="outflow" name="Outflow (RM)" fill="#818cf8" radius={[6, 6, 0, 0]} />
                </BarChart>
              </ResponsiveContainer>
            </div>
          )}
        </div>

        {/* Testing Mode Only: Community Rating Spider Chart Preview */}
        {testingMode && (
          <div className="surface-card flex flex-col justify-between rounded-2xl border-amber-500/30 p-5">
            <div className="flex items-start justify-between gap-2">
              <div className="min-w-0">
                <h3 className="truncate text-sm font-semibold text-[var(--text-primary)]">
                  {activeAgent.name}
                </h3>
                <div className="mt-1 flex flex-wrap items-center gap-1.5">
                  <span
                    className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                      isCudaServerRunning
                        ? "bg-emerald-500/15 text-emerald-400"
                        : "bg-slate-500/15 text-[var(--text-secondary)]"
                    }`}
                  >
                    {isCudaServerRunning && (
                      <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
                    )}
                    {isCudaServerRunning
                      ? testingMode
                        ? `Running on ${cudaGpuDisplayName}`
                        : "Active Model"
                      : "Selected Model"}
                  </span>
                  <span className="text-[10px] text-[var(--text-muted)]">
                    Spider Chart [Guide]
                  </span>
                </div>
              </div>
              <span className="font-mono-num shrink-0 rounded-full bg-sky-500/15 px-2.5 py-0.5 text-xs font-bold text-sky-400">
                {activeAgent.overallRating}/10
              </span>
            </div>

            <div className="my-2 h-52 w-full">
              <ResponsiveContainer width="100%" height="100%">
                <RadarChart cx="50%" cy="50%" outerRadius="72%" data={spiderPreview}>
                  <PolarGrid stroke={isDark ? "rgba(148,163,184,0.2)" : "#cbd5e1"} />
                  <PolarAngleAxis
                    dataKey="axis"
                    tick={{ fill: isDark ? "#94a3b8" : "#334155", fontSize: 10 }}
                  />
                  <PolarRadiusAxis angle={30} domain={[0, 10]} tick={false} axisLine={false} />
                  <Radar
                    name={activeAgent.name}
                    dataKey="score"
                    stroke="#38bdf8"
                    fill="#38bdf8"
                    fillOpacity={0.35}
                    strokeWidth={2}
                  />
                </RadarChart>
              </ResponsiveContainer>
            </div>

            <button
              type="button"
              onClick={onOpenSettings}
              className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] py-2 text-xs font-semibold text-[var(--text-primary)] hover:border-sky-500/50"
            >
              Open Workspace Settings
            </button>
          </div>
        )}
      </div>
    </div>
  );
};
