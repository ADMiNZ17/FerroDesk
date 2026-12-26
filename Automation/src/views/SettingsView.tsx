import React, { useCallback, useEffect, useRef, useState } from "react";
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
  BatteryCharging,
  Building2,
  CheckCircle2,
  Clock,
  Cloud,
  CloudLightning,
  CloudRain,
  Cpu,
  Download,
  Eye,
  Flame,
  FlaskConical,
  Gauge,
  HardDrive,
  HelpCircle,
  KeyRound,
  LampDesk,
  Loader2,
  MapPin,
  Moon,
  Palette,
  Play,
  Radio,
  RefreshCw,
  Save,
  Search,
  SlidersHorizontal,
  Sparkles,
  Square,
  Sun,
  Sunrise,
  Sunset,
  Trash2,
  Type,
  WifiOff,
  Zap,
} from "lucide-react";
import {
  deleteLemonadeModel,
  ensureCudaLlamaServerBinary,
  fetchAiSettings,
  fetchNpuStatus,
  getCompiledAiFrameworks,
  getCudaRuntimeStatus,
  listLemonadeModels,
  LOCAL_AGENT_PROFILES,
  probeAiFramework,
  probeLemonadeServer,
  pullLemonadeModel,
  runCudaWorkerBenchmark,
  runNpuBenchmark,
  saveAiSettings,
  startCudaLlamaServer,
  stopCudaLlamaServer,
  subscribeLemonadeModelProgress,
} from "../lib/tauri";
import {
  classifyGpus,
  getCompiledFrameworkIds,
  getFrameworkUiProfile,
  getModelHardwareMeta,
  hasRealNpu,
  resolveEffectiveFramework,
} from "../lib/hardwareUi";
import {
  fetchLiveWeatherAndTime,
  PRESET_CITIES,
  searchCityLocation,
  type CityLocation,
  type LiveWeatherState,
} from "../lib/weatherScene";
import type {
  AccentPalette,
  AiFrameworkStatus,
  AiSettingsView,
  AppPreferences,
  CudaRuntimeStatus,
  CurtainColor,
  FontSizeScale,
  LemonadeModelProgressEvent,
  LemonadeModelStatus,
  LemonadeProbeResult,
  NpuBenchmarkResult,
  NpuStatusInfo,
  OfficeLighting,
  QosMode,
  SceneTimeMode,
  SceneWeatherMode,
  SystemHardwareReport,
  WindowSceneryPrefs,
  WindowTint,
} from "../types/app";

interface SettingsViewProps {
  preferences: AppPreferences;
  onUpdatePreferences: (patch: Partial<AppPreferences>) => void;
  onAiSettingsSaved?: (next: AiSettingsView) => void;
  onNotify: (msg: string, isError?: boolean) => void;
  onOpenCompanySetup?: () => void;
  onOpenWhatsNew?: () => void;
  hardwareReport?: SystemHardwareReport | null;
  onRescanHardware?: () => Promise<void>;
  activeAiFramework?: string;
  onFrameworkChange?: (framework: string) => void | Promise<void>;
  appVersion?: string;
}

const AI_FRAMEWORK_CHOICES: {
  id: "OPENVINO_INTEL" | "CUDA_NVIDIA" | "LEMONADE_AMD" | "CLOUD_ONLY";
  label: string;
  hint: string;
}[] = [
  { id: "OPENVINO_INTEL", label: "OpenVINO (Intel)", hint: "Core Ultra NPU / Arc / Iris" },
  { id: "CUDA_NVIDIA", label: "CUDA (NVIDIA)", hint: "NVIDIA RTX / GTX GPU" },
  { id: "LEMONADE_AMD", label: "Lemonade (AMD)", hint: "Radeon iGPU / Ryzen AI NPU" },
  { id: "CLOUD_ONLY", label: "Cloud-Only", hint: "Cloud API, zero local VRAM" },
];

const FONT_OPTIONS: { id: FontSizeScale; label: string; sample: string; pct: string }[] = [
  { id: "sm", label: "Small", sample: "Aa", pct: "90%" },
  { id: "md", label: "Default", sample: "Aa", pct: "100%" },
  { id: "lg", label: "Large", sample: "Aa", pct: "112%" },
  { id: "xl", label: "Extra Large", sample: "Aa", pct: "125%" },
];

const ACCENT_OPTIONS: { id: AccentPalette; label: string; swatch: string }[] = [
  { id: "sky", label: "Ocean Sky", swatch: "bg-sky-500" },
  { id: "emerald", label: "Emerald", swatch: "bg-emerald-500" },
  { id: "indigo", label: "Indigo", swatch: "bg-indigo-500" },
  { id: "amber", label: "Amber", swatch: "bg-amber-500" },
];

const QOS_OPTIONS: {
  id: QosMode;
  title: string;
  badge: string;
  description: string;
  icon: React.ComponentType<{ className?: string }>;
}[] = [
  {
    id: "full",
    title: "Full Quality",
    badge: "Best Visuals",
    description: "RGB TV Backlight halo, Aurora ribbons & glass blur enabled during active jobs.",
    icon: Sparkles,
  },
  {
    id: "balanced",
    title: "Balanced",
    badge: "Recommended",
    description: "Clean animations with lighter glass blur and reduced ambient GPU compositing.",
    icon: Gauge,
  },
  {
    id: "eco",
    title: "Eco Battery Saver",
    badge: "Lowest CPU/GPU",
    description: "Pauses RGB backlight, Aurora sweeps & backdrop blur for maximum laptop battery life.",
    icon: BatteryCharging,
  },
];

const WINDOW_TINT_OPTIONS: { id: WindowTint; label: string; swatch: string }[] = [
  { id: "clear", label: "Clear", swatch: "bg-slate-100 border border-slate-400/60" },
  { id: "cool-blue", label: "Cool Blue", swatch: "bg-sky-400" },
  { id: "smoke", label: "Smoke Slate", swatch: "bg-slate-600" },
  { id: "emerald", label: "Emerald Tint", swatch: "bg-emerald-500" },
  { id: "warm-amber", label: "Warm Amber", swatch: "bg-amber-400" },
];

const CURTAIN_COLOR_OPTIONS: { id: CurtainColor; label: string; swatch: string }[] = [
  { id: "charcoal", label: "Charcoal", swatch: "bg-zinc-800 border border-zinc-600" },
  { id: "ivory", label: "Ivory Linen", swatch: "bg-stone-200 border border-stone-400/70" },
  { id: "navy", label: "Navy Velvet", swatch: "bg-blue-950 border border-blue-700/60" },
  { id: "sage", label: "Sage", swatch: "bg-emerald-700" },
  { id: "taupe", label: "Warm Taupe", swatch: "bg-stone-500" },
];

const OFFICE_LIGHTING_OPTIONS: { id: OfficeLighting; label: string; swatch: string }[] = [
  { id: "warm-desk", label: "Warm Studio", swatch: "bg-amber-400" },
  { id: "cool-daylight", label: "Cool Daylight", swatch: "bg-sky-300" },
  { id: "sunset-ambient", label: "Amber Lounge", swatch: "bg-orange-400" },
  { id: "dim-focus", label: "Dim Focus", swatch: "bg-indigo-500" },
  { id: "off", label: "Off", swatch: "bg-slate-700" },
];

const TIME_OF_DAY_OPTIONS: {
  id: SceneTimeMode;
  label: string;
  icon: React.ComponentType<{ className?: string }>;
}[] = [
  { id: "auto", label: "Auto (Live)", icon: Clock },
  { id: "morning", label: "Morning", icon: Sunrise },
  { id: "day", label: "Day", icon: Sun },
  { id: "evening", label: "Evening", icon: Sunset },
  { id: "night", label: "Night", icon: Moon },
];

const WEATHER_OPTIONS: {
  id: SceneWeatherMode;
  label: string;
  icon: React.ComponentType<{ className?: string }>;
}[] = [
  { id: "auto", label: "Auto (Live)", icon: Sparkles },
  { id: "clear", label: "Clear", icon: Sun },
  { id: "hot", label: "Hot", icon: Flame },
  { id: "cloudy", label: "Cloudy", icon: Cloud },
  { id: "rain", label: "Rain", icon: CloudRain },
  { id: "thunder", label: "Thunder", icon: CloudLightning },
];

const BASELINE_RATINGS = {
  speed: 8.0,
  reasoning: 8.0,
  finance: 8.0,
  efficiency: 8.0,
  tools: 8.0,
  malayEn: 8.0,
};

export const SettingsView: React.FC<SettingsViewProps> = ({
  preferences,
  onUpdatePreferences,
  onAiSettingsSaved,
  onNotify,
  onOpenCompanySetup,
  onOpenWhatsNew,
  hardwareReport,
  onRescanHardware,
  activeAiFramework,
  onFrameworkChange,
  appVersion = "1.1.1",
}) => {
  const isDark = preferences.theme === "dark";
  const isDev = preferences.testingMode;
  const [rescanningHw, setRescanningHw] = useState(false);
  const [selectedFramework, setSelectedFramework] = useState<string>(() =>
    resolveEffectiveFramework(activeAiFramework, hardwareReport)
  );
  const [compiledFrameworks, setCompiledFrameworks] = useState<string[]>([]);
  const [frameworkProbe, setFrameworkProbe] = useState<AiFrameworkStatus | null>(
    null
  );
  const [probingFramework, setProbingFramework] = useState(false);

  useEffect(() => {
    setSelectedFramework(
      resolveEffectiveFramework(activeAiFramework, hardwareReport)
    );
  }, [activeAiFramework, hardwareReport]);

  useEffect(() => {
    void getCompiledAiFrameworks()
      .then((list) => setCompiledFrameworks(list))
      .catch(() => {});
  }, []);

  const handleRescanHardware = async () => {
    if (!onRescanHardware || rescanningHw) return;
    setRescanningHw(true);
    try {
      await onRescanHardware();
      onNotify(
        isDev
          ? "Hardware & AI runtime check updated."
          : "AI readiness check updated."
      );
    } catch (error) {
      onNotify(error instanceof Error ? error.message : String(error), true);
    } finally {
      setRescanningHw(false);
    }
  };

  const handleProbeFramework = async (fwId: string) => {
    setProbingFramework(true);
    setSelectedFramework(fwId);
    try {
      const res = await probeAiFramework(fwId);
      setFrameworkProbe(res);
      if (fwId === "CUDA_NVIDIA") {
        await refreshCudaRuntime();
      }
      onNotify(res.message, !res.online && fwId !== "CLOUD_ONLY");
    } catch (error) {
      onNotify(error instanceof Error ? error.message : String(error), true);
    } finally {
      setProbingFramework(false);
    }
  };

  // AI Engine & Storage State
  const [settings, setSettings] = useState<AiSettingsView | null>(null);
  const [activeEngine, setActiveEngine] = useState("IGPU_780M");
  const [localEndpoint, setLocalEndpoint] = useState("http://localhost:13305/v1");
  const [localAgentId, setLocalAgentId] = useState("Qwen3-4B-Instruct-2507-GGUF");
  const [cloudProvider, setCloudProvider] = useState("gemini");
  const [cloudModel, setCloudModel] = useState("gemini-2.5-flash");
  const [newToken, setNewToken] = useState("");
  const [clearToken, setClearToken] = useState(false);

  const [probe, setProbe] = useState<LemonadeProbeResult | null>(null);
  const [probing, setProbing] = useState(false);
  const [savingAi, setSavingAi] = useState(false);

  // Race-free model selection & serialized save refs
  const selectSeqRef = useRef(0);
  const pendingModelRef = useRef<string | null>(null);
  const lastRequestedModelRef = useRef<string | null>(null);
  const saveChainRef = useRef<Promise<void>>(Promise.resolve());

  const [catalogMap, setCatalogMap] = useState<Record<string, LemonadeModelStatus>>({});
  const [catalogOnline, setCatalogOnline] = useState(false);
  const [catalogLoading, setCatalogLoading] = useState(false);
  const [downloadingId, setDownloadingId] = useState<string | null>(null);
  const [downloadProgress, setDownloadProgress] =
    useState<LemonadeModelProgressEvent | null>(null);
  const [deletingId, setDeletingId] = useState<string | null>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);

  // XDNA 1 NPU ONNX Engine state
  const [npuStatus, setNpuStatus] = useState<NpuStatusInfo | null>(null);
  const [npuBench, setNpuBench] = useState<NpuBenchmarkResult | null>(null);
  const [npuTesting, setNpuTesting] = useState(false);

  // Phase 2: Managed NVIDIA CUDA Runtime state
  const [cudaRuntime, setCudaRuntime] = useState<CudaRuntimeStatus | null>(null);
  const [cudaEngineBusy, setCudaEngineBusy] = useState<
    "installing" | "starting" | "stopping" | null
  >(null);
  const [runtimeProgress, setRuntimeProgress] =
    useState<LemonadeModelProgressEvent | null>(null);
  const [cudaBench, setCudaBench] = useState<NpuBenchmarkResult | null>(null);
  const [cudaTesting, setCudaTesting] = useState(false);
  const [cleanHealthResult, setCleanHealthResult] = useState<{
    ok: boolean;
    text: string;
  } | null>(null);

  // Live City Scenery & Custom City Search state
  const scenery = preferences.windowScenery;
  const [cityQuery, setCityQuery] = useState("");
  const [citySearching, setCitySearching] = useState(false);
  const [cityResults, setCityResults] = useState<CityLocation[]>([]);
  const [citySearchedOnce, setCitySearchedOnce] = useState(false);
  const [liveWeather, setLiveWeather] = useState<LiveWeatherState | null>(null);

  const updateScenery = useCallback(
    (patch: Partial<WindowSceneryPrefs>) => {
      onUpdatePreferences({
        windowScenery: {
          ...preferences.windowScenery,
          ...patch,
        },
      });
    },
    [onUpdatePreferences, preferences.windowScenery]
  );

  useEffect(() => {
    let cancelled = false;
    void fetchLiveWeatherAndTime(scenery.latitude, scenery.longitude)
      .then((state) => {
        if (!cancelled) setLiveWeather(state);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [scenery.latitude, scenery.longitude]);

  const handleCitySearch = async () => {
    const q = cityQuery.trim();
    if (q.length < 2) {
      setCityResults([]);
      setCitySearchedOnce(false);
      return;
    }
    setCitySearching(true);
    setCitySearchedOnce(true);
    try {
      const matches = await searchCityLocation(q);
      setCityResults(matches);
    } finally {
      setCitySearching(false);
    }
  };

  const refreshNpu = useCallback(async () => {
    try {
      const s = await fetchNpuStatus();
      setNpuStatus(s);
    } catch {
      // Keep quiet on preview
    }
  }, []);

  const refreshCudaRuntime = useCallback(async () => {
    try {
      const status = await getCudaRuntimeStatus();
      setCudaRuntime(status);
      if (status.llama_server_running) {
        setCatalogOnline(true);
      }
    } catch {
      // Keep quiet if command unavailable on non-CUDA builds
    }
  }, []);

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

  const persistSelectedModel = useCallback(
    (
      modelId: string,
      base: {
        active_engine: string;
        local_endpoint: string;
        cloud_provider: string;
        cloud_model: string;
      }
    ): Promise<void> => {
      const reqId = ++selectSeqRef.current;
      const next = saveChainRef.current.then(async () => {
        if (reqId !== selectSeqRef.current) return;
        try {
          const saved = await saveAiSettings({
            active_engine: base.active_engine,
            local_endpoint: base.local_endpoint,
            local_agent_id: modelId,
            cloud_provider: base.cloud_provider,
            cloud_model: base.cloud_model,
            new_api_token: null,
            clear_api_token: false,
          });
          if (reqId !== selectSeqRef.current) return;
          setSettings(saved);
          onAiSettingsSaved?.(saved);
        } catch (error) {
          if (reqId === selectSeqRef.current) {
            lastRequestedModelRef.current = null;
            onNotify(
              error instanceof Error ? error.message : String(error),
              true
            );
          }
        }
      });
      saveChainRef.current = next.catch(() => {});
      return next;
    },
    [onAiSettingsSaved, onNotify]
  );

  useEffect(() => {
    let cancelled = false;
    void refreshNpu();
    void fetchAiSettings()
      .then((s) => {
        if (cancelled) return;
        setSettings(s);
        setActiveEngine(s.active_engine);
        setLocalEndpoint(s.local_endpoint);
        setCloudProvider(s.cloud_provider);
        setCloudModel(s.cloud_model);
        void refreshCatalog(s.local_endpoint);

        const preMountPick = pendingModelRef.current;
        if (preMountPick) {
          pendingModelRef.current = null;
          setLocalAgentId(preMountPick);
          lastRequestedModelRef.current = preMountPick;
          if (preMountPick !== s.local_agent_id) {
            void persistSelectedModel(preMountPick, {
              active_engine: s.active_engine,
              local_endpoint: s.local_endpoint,
              cloud_provider: s.cloud_provider,
              cloud_model: s.cloud_model,
            });
          }
        } else {
          setLocalAgentId(s.local_agent_id);
          lastRequestedModelRef.current = s.local_agent_id;
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [persistSelectedModel, refreshCatalog, refreshNpu]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void subscribeLemonadeModelProgress((ev) => {
      if (ev.model_id === "__cuda_runtime__") {
        setRuntimeProgress(ev);
        if (ev.status === "SUCCEEDED") {
          setCudaEngineBusy(null);
          void refreshCudaRuntime();
        } else if (ev.status === "FAILED") {
          setCudaEngineBusy(null);
          onNotify(ev.detail, true);
        }
        return;
      }
      setDownloadProgress(ev);
      if (ev.status === "SUCCEEDED") {
        setDownloadingId(null);
      } else if (ev.status === "FAILED") {
        setDownloadingId(null);
        onNotify(ev.detail, true);
      }
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, [onNotify, refreshCudaRuntime]);

  const selectedAgent =
    LOCAL_AGENT_PROFILES.find((a) => a.id === localAgentId) ??
    LOCAL_AGENT_PROFILES[0];

  const gpuInventory = classifyGpus(hardwareReport);
  const fwProfile = getFrameworkUiProfile(selectedFramework, hardwareReport);
  const selectedModelMeta = getModelHardwareMeta(
    selectedAgent,
    selectedFramework,
    hardwareReport
  );
  const npuDetected = hasRealNpu(hardwareReport);

  useEffect(() => {
    if (fwProfile.usesCuda) {
      void refreshCudaRuntime();
      void refreshCatalog(settings?.local_endpoint ?? fwProfile.defaultEndpoint);
    }
  }, [fwProfile.usesCuda, fwProfile.defaultEndpoint, settings?.local_endpoint, refreshCudaRuntime, refreshCatalog]);

  const spiderData = [
    { axis: "Speed", agent: selectedAgent.ratings.speed, baseline: BASELINE_RATINGS.speed },
    { axis: "Reasoning", agent: selectedAgent.ratings.reasoning, baseline: BASELINE_RATINGS.reasoning },
    { axis: "Finance", agent: selectedAgent.ratings.finance, baseline: BASELINE_RATINGS.finance },
    { axis: "Low CPU", agent: selectedAgent.ratings.efficiency, baseline: BASELINE_RATINGS.efficiency },
    { axis: "Tools", agent: selectedAgent.ratings.tools, baseline: BASELINE_RATINGS.tools },
    { axis: "Malay/EN", agent: selectedAgent.ratings.malayEn, baseline: BASELINE_RATINGS.malayEn },
  ];

  const totalStorageGb = LOCAL_AGENT_PROFILES.reduce((sum, agent) => {
    const info = catalogMap[agent.id];
    return info?.downloaded ? sum + info.size_gb : sum;
  }, 0);

  const handleProbe = async () => {
    setProbing(true);
    try {
      if (fwProfile.usesCuda || fwProfile.usesOpenVino) {
        const fwRes = await probeAiFramework(selectedFramework, localEndpoint);
        setFrameworkProbe(fwRes);
        setProbe({
          online: fwRes.online,
          endpoint: fwRes.endpoint,
          models: fwRes.models,
          message: fwRes.message,
        });
        setCatalogOnline(fwRes.online);
        await refreshCatalog(localEndpoint);
        if (fwProfile.usesCuda) {
          await refreshCudaRuntime();
        }
      } else {
        const res = await probeLemonadeServer(localEndpoint);
        setProbe(res);
        await refreshCatalog(localEndpoint);
      }
    } finally {
      setProbing(false);
    }
  };

  const handleDownloadModel = async (modelId: string) => {
    if (downloadingId) return;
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
      onNotify(msg);
      await refreshCatalog(localEndpoint);
      if (fwProfile.usesCuda) {
        await refreshCudaRuntime();
      }
    } catch (error) {
      onNotify(error instanceof Error ? error.message : String(error), true);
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
    try {
      const msg = await deleteLemonadeModel(modelId);
      onNotify(msg);
      await refreshCatalog(localEndpoint);
      if (fwProfile.usesCuda) {
        await refreshCudaRuntime();
      }
    } catch (error) {
      onNotify(error instanceof Error ? error.message : String(error), true);
    } finally {
      setDeletingId(null);
    }
  };

  const handleCleanHealthCheck = async () => {
    setProbing(true);
    try {
      let isOnline = false;
      if (fwProfile.usesCuda) {
        const [fwRes, rt] = await Promise.all([
          probeAiFramework(selectedFramework, localEndpoint),
          getCudaRuntimeStatus().catch(() => null),
        ]);
        if (rt) setCudaRuntime(rt);
        isOnline = fwRes.online || Boolean(rt?.llama_server_running);
        await refreshCatalog(localEndpoint);
      } else if (fwProfile.id !== "CLOUD_ONLY") {
        const res = await probeLemonadeServer(localEndpoint);
        isOnline = res.online;
        await refreshCatalog(localEndpoint);
      }
      if (fwProfile.id === "CLOUD_ONLY") {
        setCleanHealthResult({
          ok: true,
          text: "Cloud AI mode is ready. Add your API token below to start chatting.",
        });
      } else if (isOnline) {
        setCleanHealthResult({
          ok: true,
          text: "Local AI is active and responding normally.",
        });
      } else if (totalStorageGb > 0) {
        setCleanHealthResult({
          ok: false,
          text: "Local AI model is ready — click Start Local AI to activate it.",
        });
      } else {
        setCleanHealthResult({
          ok: false,
          text: "Local AI is currently offline. Download a Recommended model above to begin.",
        });
      }
    } catch {
      setCleanHealthResult({
        ok: false,
        text: "Local AI is currently offline. Download a model above or add a Cloud API token.",
      });
    } finally {
      setProbing(false);
    }
  };

  const handleInstallCudaEngine = async () => {
    if (cudaEngineBusy) return;
    setCudaEngineBusy("installing");
    setRuntimeProgress({
      model_id: "__cuda_runtime__",
      status: "DOWNLOADING",
      progress_pct: 2,
      detail: isDev
        ? "Downloading NVIDIA CUDA llama-server engine..."
        : "Setting up Local AI Engine...",
    });
    try {
      const msg = await ensureCudaLlamaServerBinary();
      onNotify(isDev ? msg : "Local AI Engine is installed and ready.");
      await refreshCudaRuntime();
    } catch (error) {
      onNotify(error instanceof Error ? error.message : String(error), true);
    } finally {
      setCudaEngineBusy(null);
    }
  };

  const handleSelectModel = (modelId: string) => {
    setLocalAgentId(modelId);
    if (!settings) {
      pendingModelRef.current = modelId;
      lastRequestedModelRef.current = modelId;
      return;
    }
    if (lastRequestedModelRef.current === modelId) return;
    lastRequestedModelRef.current = modelId;
    void persistSelectedModel(modelId, {
      active_engine: activeEngine,
      local_endpoint: localEndpoint.trim() || settings.local_endpoint,
      cloud_provider: cloudProvider,
      cloud_model: cloudModel.trim() || settings.cloud_model,
    });
  };

  const handleStartCudaServer = async () => {
    if (cudaEngineBusy) return;
    const hasCatalogEntries = Object.keys(catalogMap).length > 0;
    if (hasCatalogEntries && !catalogMap[localAgentId]?.downloaded) {
      onNotify(
        `Model "${selectedAgent.name}" is not downloaded yet. Click Download on the model card first.`,
        true
      );
      return;
    }
    setCudaEngineBusy("starting");
    try {
      const status = await startCudaLlamaServer(localAgentId);
      setCudaRuntime(status);
      lastRequestedModelRef.current = localAgentId;
      await persistSelectedModel(localAgentId, {
        active_engine: activeEngine,
        local_endpoint:
          localEndpoint.trim() ||
          settings?.local_endpoint ||
          fwProfile.defaultEndpoint,
        cloud_provider: cloudProvider,
        cloud_model:
          cloudModel.trim() || settings?.cloud_model || "gemini-2.5-flash",
      });
      onNotify(
        isDev
          ? status.message || `CUDA Server started with ${localAgentId}.`
          : `Local AI started with ${selectedAgent.name}.`
      );
      await refreshCatalog(localEndpoint);
      await refreshCudaRuntime();
    } catch (error) {
      onNotify(error instanceof Error ? error.message : String(error), true);
    } finally {
      setCudaEngineBusy(null);
    }
  };

  const handleStopCudaServer = async () => {
    if (cudaEngineBusy) return;
    setCudaEngineBusy("stopping");
    try {
      const status = await stopCudaLlamaServer();
      setCudaRuntime(status);
      onNotify(
        isDev ? status.message || "CUDA Server stopped." : "Local AI stopped."
      );
      await refreshCatalog(localEndpoint);
      await refreshCudaRuntime();
    } catch (error) {
      onNotify(error instanceof Error ? error.message : String(error), true);
    } finally {
      setCudaEngineBusy(null);
    }
  };

  const handleCudaBenchmark = async () => {
    setCudaTesting(true);
    try {
      const res = await runCudaWorkerBenchmark();
      setCudaBench(res);
      await refreshCudaRuntime();
      onNotify(res.message);
    } catch (error) {
      onNotify(error instanceof Error ? error.message : String(error), true);
    } finally {
      setCudaTesting(false);
    }
  };

  const handleNpuBenchmark = async () => {
    setNpuTesting(true);
    try {
      const res = await runNpuBenchmark();
      setNpuBench(res);
      await refreshNpu();
      onNotify(res.message);
    } catch (error) {
      onNotify(error instanceof Error ? error.message : String(error), true);
    } finally {
      setNpuTesting(false);
    }
  };

  const handleSaveAi = async (e: React.FormEvent) => {
    e.preventDefault();
    setSavingAi(true);
    const reqId = ++selectSeqRef.current;
    lastRequestedModelRef.current = localAgentId;
    const payload = {
      active_engine: activeEngine,
      local_endpoint: localEndpoint.trim(),
      local_agent_id: localAgentId,
      cloud_provider: cloudProvider,
      cloud_model: cloudModel.trim(),
      new_api_token: newToken.trim() ? newToken.trim() : null,
      clear_api_token: clearToken,
    };
    const next = saveChainRef.current.then(async () => {
      try {
        const saved = await saveAiSettings(payload);
        if (reqId === selectSeqRef.current) {
          setSettings(saved);
          onAiSettingsSaved?.(saved);
        }
        setNewToken("");
        setClearToken(false);
        onNotify("AI settings saved securely to SQLite.");
      } catch (error) {
        onNotify(error instanceof Error ? error.message : String(error), true);
      } finally {
        setSavingAi(false);
      }
    });
    saveChainRef.current = next.catch(() => {});
    await next;
  };

  return (
    <div className="space-y-6 pb-8">
      {/* 0. App Setup, Hardware & Version */}
      <section className="surface-card space-y-4 rounded-2xl p-6">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-3">
            <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-indigo-500/15 text-indigo-400">
              <Building2 className="h-4 w-4" />
            </div>
            <div>
              <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                {isDev ? "App Setup, Hardware & Version" : "App Setup & Version"}
              </h3>
              <p className="text-xs text-[var(--text-muted)]">
                {isDev
                  ? "Re-open company branding setup, inspect live hardware recommendations, or review release notes"
                  : "Re-open company branding setup, check AI readiness, or review release notes"}
              </p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {onOpenCompanySetup && (
              <button
                type="button"
                onClick={onOpenCompanySetup}
                className="inline-flex items-center gap-1.5 rounded-xl bg-sky-600 px-3.5 py-2 text-xs font-semibold text-white shadow-sm shadow-sky-600/20 transition-colors hover:bg-sky-500"
              >
                <Building2 className="h-3.5 w-3.5" />
                Company Setup &amp; Logo Wizard
              </button>
            )}
            {onOpenWhatsNew && (
              <button
                type="button"
                onClick={onOpenWhatsNew}
                className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3.5 py-2 text-xs font-semibold text-[var(--text-primary)] transition-colors hover:border-sky-500/40 hover:bg-sky-500/10"
              >
                <Sparkles className="h-3.5 w-3.5 text-sky-400" />
                <span>What&apos;s New</span>
                <span className="font-mono-num rounded bg-[var(--bg-surface)] px-1.5 py-0.5 text-[10px] text-[var(--text-secondary)]">
                  v{appVersion}
                </span>
              </button>
            )}
          </div>
        </div>

        {/* Clean Non-IT AI Readiness vs Developer Hardware Check & AI Framework Summary */}
        {!isDev ? (
          <div className="surface-elevated flex flex-wrap items-center justify-between gap-3 rounded-xl p-4">
            <div className="space-y-1">
              <div className="flex flex-wrap items-center gap-2">
                <span className="inline-flex items-center gap-1.5 text-xs font-semibold text-[var(--text-primary)]">
                  <Sparkles className="h-3.5 w-3.5 text-emerald-400" />
                  AI Readiness
                </span>
                <span
                  className={`rounded-full border px-2.5 py-0.5 text-[10px] font-semibold ${
                    fwProfile.id !== "CLOUD_ONLY"
                      ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-600 dark:text-emerald-300"
                      : "border-indigo-500/30 bg-indigo-500/10 text-indigo-600 dark:text-indigo-300"
                  }`}
                >
                  {fwProfile.id !== "CLOUD_ONLY"
                    ? "Local AI Ready"
                    : "Cloud AI Mode"}
                </span>
              </div>
              <p className="text-[11px] text-[var(--text-muted)]">
                {fwProfile.id !== "CLOUD_ONLY"
                  ? "Your computer is ready to run private, offline AI models locally with zero cloud fees."
                  : "Cloud AI mode is active. Connect an API token below to use the AI Assistant."}
              </p>
            </div>
            {onRescanHardware && (
              <button
                type="button"
                disabled={rescanningHw}
                onClick={() => void handleRescanHardware()}
                className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-1.5 text-[11px] font-semibold text-[var(--text-secondary)] transition-colors hover:border-[var(--border-active)] hover:text-[var(--text-primary)] disabled:opacity-50"
              >
                <RefreshCw
                  className={`h-3 w-3 ${
                    rescanningHw && !preferences.reducedMotion
                      ? "animate-spin"
                      : ""
                  }`}
                />
                {rescanningHw ? "Checking..." : "Re-Scan"}
              </button>
            )}
          </div>
        ) : (
        <div className="surface-elevated space-y-3 rounded-xl p-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-2">
              <span className="inline-flex items-center gap-1.5 text-xs font-semibold text-[var(--text-primary)]">
                <Cpu className="h-3.5 w-3.5 text-emerald-400" />
                Hardware Check &amp; AI Framework Summary
              </span>
              {hardwareReport && (
                <>
                  <span className="font-mono-num rounded-full border border-sky-500/30 bg-sky-500/10 px-2.5 py-0.5 text-[10px] font-semibold text-sky-600 dark:text-sky-300">
                    Recommended: {hardwareReport.recommended_framework}
                  </span>
                  <span className="font-mono-num rounded-full border border-emerald-500/30 bg-emerald-500/10 px-2.5 py-0.5 text-[10px] font-semibold text-emerald-600 dark:text-emerald-300">
                    Model Tier: {hardwareReport.recommended_model_tier}
                  </span>
                </>
              )}
            </div>

            {onRescanHardware && (
              <button
                type="button"
                disabled={rescanningHw}
                onClick={() => void handleRescanHardware()}
                className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-1.5 text-[11px] font-semibold text-[var(--text-secondary)] transition-colors hover:border-[var(--border-active)] hover:text-[var(--text-primary)] disabled:opacity-50"
              >
                <RefreshCw
                  className={`h-3 w-3 ${
                    rescanningHw && !preferences.reducedMotion
                      ? "animate-spin"
                      : ""
                  }`}
                />
                {rescanningHw ? "Scanning..." : "Re-Scan Hardware"}
              </button>
            )}
          </div>

          {hardwareReport ? (
            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-4">
              <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2">
                <p className="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                  CPU
                </p>
                <p
                  className="mt-0.5 truncate text-xs font-semibold text-[var(--text-primary)]"
                  title={hardwareReport.cpu_name}
                >
                  {hardwareReport.cpu_name || "Unknown CPU"}
                </p>
                <p className="font-mono-num text-[10px] text-[var(--text-muted)]">
                  {hardwareReport.cpu_cores} Cores
                </p>
              </div>
              <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2">
                <div className="flex items-center justify-between gap-1">
                  <p className="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                    GPU{gpuInventory.physical.length > 1 ? ` (${gpuInventory.physical.length})` : ""}
                  </p>
                  {gpuInventory.all.length > 0 && (
                    <div className="group relative inline-flex items-center">
                      <button
                        type="button"
                        aria-label="Show all detected GPUs"
                        className="inline-flex h-4 w-4 items-center justify-center rounded-full text-[var(--text-muted)] transition-colors hover:bg-sky-500/15 hover:text-sky-400"
                      >
                        <HelpCircle className="h-3.5 w-3.5" />
                      </button>
                      <div className="pointer-events-none invisible absolute right-0 top-full z-40 mt-1.5 w-72 rounded-xl border border-[var(--border-subtle)] bg-slate-950/95 p-3 text-left text-[11px] text-slate-100 opacity-0 shadow-2xl backdrop-blur-md transition-all duration-150 group-hover:visible group-hover:opacity-100">
                        <p className="mb-1.5 text-[10px] font-semibold uppercase tracking-wider text-sky-400">
                          Detected GPUs ({gpuInventory.physical.length} Physical)
                        </p>
                        <div className="space-y-1.5">
                          {gpuInventory.physical.map((gpu, idx) => (
                            <div
                              key={`${gpu.name}-${idx}`}
                              className="rounded-lg bg-white/5 px-2 py-1.5"
                            >
                              <div className="flex items-center justify-between gap-1">
                                <span className="font-mono-num text-[10px] font-bold text-emerald-400">
                                  GPU{idx} • {gpu.role}
                                </span>
                                <span className="font-mono-num text-[10px] text-slate-300">
                                  {gpu.vramLabel}
                                </span>
                              </div>
                              <p className="mt-0.5 truncate text-[11px] font-medium text-white">
                                {gpu.name}
                              </p>
                            </div>
                          ))}
                          {gpuInventory.virtual.length > 0 && (
                            <div className="border-t border-white/10 pt-1.5">
                              <p className="mb-1 text-[9px] font-semibold uppercase tracking-wider text-slate-400">
                                Virtual Display Adapters ({gpuInventory.virtual.length})
                              </p>
                              {gpuInventory.virtual.map((gpu, idx) => (
                                <p
                                  key={`virt-${gpu.name}-${idx}`}
                                  className="truncate text-[10px] text-slate-400"
                                >
                                  • {gpu.name}
                                </p>
                              ))}
                            </div>
                          )}
                        </div>
                      </div>
                    </div>
                  )}
                </div>
                <p
                  className="mt-0.5 truncate text-xs font-semibold text-[var(--text-primary)]"
                  title={gpuInventory.primary?.name}
                >
                  {gpuInventory.primary?.name ?? "Standard Display"}
                </p>
                <p className="font-mono-num text-[10px] text-[var(--text-muted)]">
                  {gpuInventory.primary?.vramLabel ?? "Shared / Auto"}
                  {gpuInventory.hasDualPhysicalGpu ? " • Dual GPU" : ""}
                </p>
              </div>
              <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2">
                <p className="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                  NPU
                </p>
                <p className="mt-0.5 truncate text-xs font-semibold text-[var(--text-primary)]">
                  {npuDetected ? hardwareReport.npu_name : "Not detected"}
                </p>
                <p className="text-[10px] text-[var(--text-muted)]">
                  {npuDetected
                    ? hardwareReport.npu_vendor ?? "Hardware NPU"
                    : "Optional accelerator"}
                </p>
              </div>
              <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2">
                <p className="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                  System RAM
                </p>
                <p className="font-mono-num mt-0.5 text-xs font-semibold text-[var(--text-primary)]">
                  {hardwareReport.ram_gb.toFixed(1)} GB
                </p>
                <p
                  className="truncate text-[10px] text-[var(--text-muted)]"
                  title={hardwareReport.os_version}
                >
                  {hardwareReport.os_version || "Windows"}
                </p>
              </div>
            </div>
          ) : (
            <p className="text-xs text-[var(--text-muted)]">
              Hardware report not loaded yet. Click <strong>Re-Scan Hardware</strong> to check CPU, GPU, NPU &amp; RAM.
            </p>
          )}

          {/* Multi-Vendor AI Framework Selector & Live Probe */}
          <div className="border-t border-[var(--border-subtle)] pt-3">
            <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
              <span className="text-[11px] font-semibold text-[var(--text-secondary)]">
                Multi-Vendor AI Framework
              </span>
              <button
                type="button"
                disabled={probingFramework}
                onClick={() => void handleProbeFramework(selectedFramework)}
                className="inline-flex items-center gap-1.5 rounded-lg border border-sky-500/35 bg-sky-500/10 px-2.5 py-1 text-[11px] font-semibold text-sky-600 transition-colors hover:bg-sky-500/20 disabled:opacity-50 dark:text-sky-300"
              >
                {probingFramework ? "Probing..." : "Probe Selected Framework"}
              </button>
            </div>
            <div className="grid grid-cols-2 gap-2 lg:grid-cols-4">
              {AI_FRAMEWORK_CHOICES.map((fw) => {
                const isSelected = selectedFramework === fw.id;
                const isRecommended =
                  hardwareReport?.recommended_framework === fw.id;
                const compiledFromHw = getCompiledFrameworkIds(hardwareReport);
                const isCompiled =
                  fw.id === "CLOUD_ONLY" ||
                  (compiledFrameworks.length > 0
                    ? compiledFrameworks.includes(fw.id)
                    : compiledFromHw.length === 0 ||
                      compiledFromHw.includes(fw.id));
                return (
                  <button
                    key={fw.id}
                    type="button"
                    onClick={() => {
                      if (!isCompiled) {
                        onNotify(
                          `${fw.label} is not compiled into this build.`,
                          true
                        );
                        return;
                      }
                      setSelectedFramework(fw.id);
                      void onFrameworkChange?.(fw.id);
                    }}
                    className={`rounded-xl border px-3 py-2 text-left transition-colors ${
                      isSelected
                        ? "border-sky-500 bg-sky-500/12 ring-1 ring-sky-500/35"
                        : isCompiled
                          ? "border-[var(--border-subtle)] bg-[var(--bg-surface)] hover:border-sky-500/40"
                          : "border-[var(--border-subtle)] bg-[var(--bg-surface)] opacity-60 hover:border-amber-500/40"
                    }`}
                  >
                    <div className="flex items-center justify-between gap-1">
                      <span className="truncate text-xs font-semibold text-[var(--text-primary)]">
                        {fw.label}
                      </span>
                      {isRecommended && (
                        <span className="shrink-0 rounded bg-emerald-500/15 px-1.5 py-0.5 text-[9px] font-semibold text-emerald-600 dark:text-emerald-300">
                          Best
                        </span>
                      )}
                    </div>
                    <p className="mt-0.5 truncate text-[10px] text-[var(--text-muted)]">
                      {fw.hint}
                    </p>
                    {!isCompiled && (
                      <p className="mt-0.5 text-[9px] font-semibold text-amber-500">
                        Modular build feature off
                      </p>
                    )}
                  </button>
                );
              })}
            </div>
            {frameworkProbe && (
              <p
                className={`mt-2 rounded-lg border px-3 py-1.5 text-[11px] ${
                  frameworkProbe.online
                    ? "border-emerald-500/35 bg-emerald-500/10 text-emerald-600 dark:text-emerald-300"
                    : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)]"
                }`}
              >
                <span className="font-mono-num font-semibold">
                  [{frameworkProbe.framework}]
                </span>{" "}
                {frameworkProbe.message}
              </p>
            )}
          </div>
        </div>
        )}
      </section>

      {/* 1. Accessibility & Appearance */}
      <section className="surface-card space-y-5 rounded-2xl p-6">
        <div className="flex items-center gap-3">
          <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-sky-500/15 text-sky-400">
            <Palette className="h-4 w-4" />
          </div>
          <div>
            <h3 className="text-sm font-semibold text-[var(--text-primary)]">
              Accessibility & Appearance
            </h3>
            <p className="text-xs text-[var(--text-muted)]">
              Control color theme, readable font size, accent palette, contrast & motion comfort
            </p>
          </div>
        </div>

        <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
          {/* Color Theme */}
          <div className="space-y-2">
            <label className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              Color Theme
            </label>
            <div className="grid grid-cols-2 gap-2.5">
              <button
                type="button"
                onClick={() => onUpdatePreferences({ theme: "dark" })}
                className={`flex items-center gap-2.5 rounded-xl border px-3.5 py-3 text-left text-xs font-semibold transition-colors ${
                  preferences.theme === "dark"
                    ? "border-[var(--border-active)] bg-sky-500/12 text-[var(--text-primary)]"
                    : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] text-[var(--text-secondary)]"
                }`}
              >
                <Moon className="h-4 w-4 text-indigo-400" />
                Dark Mode
              </button>
              <button
                type="button"
                onClick={() => onUpdatePreferences({ theme: "light" })}
                className={`flex items-center gap-2.5 rounded-xl border px-3.5 py-3 text-left text-xs font-semibold transition-colors ${
                  preferences.theme === "light"
                    ? "border-[var(--border-active)] bg-sky-500/12 text-[var(--text-primary)]"
                    : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] text-[var(--text-secondary)]"
                }`}
              >
                <Sun className="h-4 w-4 text-amber-500" />
                Light Mode
              </button>
            </div>
          </div>

          {/* Accent Color */}
          <div className="space-y-2">
            <label className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              Accent Palette
            </label>
            <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
              {ACCENT_OPTIONS.map((opt) => (
                <button
                  key={opt.id}
                  type="button"
                  onClick={() => onUpdatePreferences({ accent: opt.id })}
                  className={`flex items-center gap-2 rounded-xl border px-3 py-2.5 text-[11px] font-semibold transition-colors ${
                    preferences.accent === opt.id
                      ? "border-[var(--border-active)] bg-sky-500/10 text-[var(--text-primary)]"
                      : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] text-[var(--text-secondary)]"
                  }`}
                >
                  <span className={`h-3 w-3 shrink-0 rounded-full ${opt.swatch}`} />
                  <span className="truncate">{opt.label}</span>
                </button>
              ))}
            </div>
          </div>
        </div>

        {/* Font Size Presets */}
        <div className="space-y-2">
          <label className="inline-flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
            <Type className="h-3.5 w-3.5" />
            Interface Font Size
          </label>
          <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
            {FONT_OPTIONS.map((opt) => (
              <button
                key={opt.id}
                type="button"
                onClick={() => onUpdatePreferences({ fontSize: opt.id })}
                className={`flex items-center justify-between rounded-xl border px-3.5 py-2.5 text-left transition-colors ${
                  preferences.fontSize === opt.id
                    ? "border-[var(--border-active)] bg-sky-500/12 text-[var(--text-primary)]"
                    : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] text-[var(--text-secondary)]"
                }`}
              >
                <div>
                  <p className="text-xs font-semibold">{opt.label}</p>
                  <p className="font-mono-num text-[10px] text-[var(--text-muted)]">
                    {opt.pct}
                  </p>
                </div>
                <span
                  className="font-semibold text-[var(--accent-primary)]"
                  style={{
                    fontSize:
                      opt.id === "sm"
                        ? "12px"
                        : opt.id === "md"
                          ? "14px"
                          : opt.id === "lg"
                            ? "17px"
                            : "20px",
                  }}
                >
                  {opt.sample}
                </span>
              </button>
            ))}
          </div>
        </div>

        {/* High Contrast & Reduced Motion Toggles */}
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <button
            type="button"
            onClick={() =>
              onUpdatePreferences({ highContrast: !preferences.highContrast })
            }
            className="surface-elevated flex items-center justify-between rounded-xl px-4 py-3 text-left transition-colors hover:border-[var(--border-active)]"
          >
            <div className="pr-3">
              <p className="inline-flex items-center gap-1.5 text-xs font-semibold text-[var(--text-primary)]">
                <Eye className="h-3.5 w-3.5 text-sky-400" />
                High Contrast Mode
              </p>
              <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
                Stronger borders and crisper secondary text
              </p>
            </div>
            <span
              className={`inline-flex h-6 w-11 shrink-0 items-center rounded-full p-0.5 transition-colors ${
                preferences.highContrast ? "bg-sky-600" : "bg-slate-600/50"
              }`}
            >
              <span
                className={`h-5 w-5 rounded-full bg-white shadow transition-transform ${
                  preferences.highContrast ? "translate-x-5" : "translate-x-0"
                }`}
              />
            </span>
          </button>

          <button
            type="button"
            onClick={() =>
              onUpdatePreferences({ reducedMotion: !preferences.reducedMotion })
            }
            className="surface-elevated flex items-center justify-between rounded-xl px-4 py-3 text-left transition-colors hover:border-[var(--border-active)]"
          >
            <div className="pr-3">
              <p className="inline-flex items-center gap-1.5 text-xs font-semibold text-[var(--text-primary)]">
                <Sparkles className="h-3.5 w-3.5 text-emerald-400" />
                Reduced Motion
              </p>
              <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
                Disable spinning, pulsing & backlight animations
              </p>
            </div>
            <span
              className={`inline-flex h-6 w-11 shrink-0 items-center rounded-full p-0.5 transition-colors ${
                preferences.reducedMotion ? "bg-emerald-600" : "bg-slate-600/50"
              }`}
            >
              <span
                className={`h-5 w-5 rounded-full bg-white shadow transition-transform ${
                  preferences.reducedMotion ? "translate-x-5" : "translate-x-0"
                }`}
              />
            </span>
          </button>
        </div>
      </section>

      {/* 2. App QoS (Performance & Animation Mode) */}
      <section className="surface-card space-y-4 rounded-2xl p-6">
        <div className="flex items-center gap-3">
          <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-emerald-500/15 text-emerald-400">
            <Gauge className="h-4 w-4" />
          </div>
          <div>
            <h3 className="text-sm font-semibold text-[var(--text-primary)]">
              App QoS (Performance & Animation Mode)
            </h3>
            <p className="text-xs text-[var(--text-muted)]">
              {isDev
                ? "Tune visual effects against laptop battery life and GPU compositing overhead"
                : "Balance smooth visual effects with battery life and performance"}
            </p>
          </div>
        </div>

        <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
          {QOS_OPTIONS.map((opt) => {
            const Icon = opt.icon;
            const active = preferences.qosMode === opt.id;
            return (
              <button
                key={opt.id}
                type="button"
                onClick={() => onUpdatePreferences({ qosMode: opt.id })}
                className={`flex flex-col items-start rounded-xl border p-4 text-left transition-colors ${
                  active
                    ? "border-[var(--border-active)] bg-sky-500/10 ring-1 ring-sky-500/25"
                    : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] hover:border-[var(--border-active)]"
                }`}
              >
                <div className="flex w-full items-center justify-between">
                  <Icon
                    className={`h-4 w-4 ${
                      active ? "text-[var(--accent-primary)]" : "text-[var(--text-muted)]"
                    }`}
                  />
                  <span className="rounded-full bg-slate-500/15 px-2 py-0.5 text-[10px] font-semibold text-[var(--text-secondary)]">
                    {opt.badge}
                  </span>
                </div>
                <p className="mt-2.5 text-xs font-semibold text-[var(--text-primary)]">
                  {opt.title}
                </p>
                <p className="mt-1 text-[11px] leading-relaxed text-[var(--text-muted)]">
                  {opt.description}
                </p>
              </button>
            );
          })}
        </div>
      </section>

      {/* 2B. Window Glass, Curtains & Live City View (Full Quality) */}
      <section className="surface-card space-y-5 rounded-2xl p-6">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="flex items-center gap-3">
            <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-sky-500/15 text-sky-400">
              <Building2 className="h-4 w-4" />
            </div>
            <div>
              <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                Window Glass, Curtains &amp; Live City View (Full Quality)
              </h3>
              <p className="text-xs text-[var(--text-muted)]">
                Customize your office window tint, curtains, interior lighting, city skyline &amp; live weather
              </p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {liveWeather && (
              <span className="font-mono-num inline-flex items-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-3 py-1 text-[11px] font-medium text-[var(--text-secondary)]">
                <MapPin className="h-3 w-3 text-sky-400" />
                <span>{scenery.city}</span>
                {liveWeather.temperatureC !== null && (
                  <span>• {Math.round(liveWeather.temperatureC)}°C</span>
                )}
                <span>• {liveWeather.localTimeStr}</span>
              </span>
            )}
            {preferences.qosMode !== "full" && (
              <div className="inline-flex items-center gap-2 rounded-full border border-amber-500/40 bg-amber-500/12 px-3 py-1 text-[11px] font-medium text-amber-400">
                <span>Requires Full Quality</span>
                <button
                  type="button"
                  onClick={() => onUpdatePreferences({ qosMode: "full" })}
                  className="rounded-full bg-amber-500 px-2.5 py-0.5 text-[10px] font-bold text-slate-950 transition-colors hover:bg-amber-400"
                >
                  Enable Full Quality
                </button>
              </div>
            )}
          </div>
        </div>

        {/* Window Tint & Office Lighting */}
        <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
          {/* Window Tint Color */}
          <div className="space-y-2">
            <label className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              Window Tint Color
            </label>
            <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
              {WINDOW_TINT_OPTIONS.map((opt) => (
                <button
                  key={opt.id}
                  type="button"
                  onClick={() => updateScenery({ windowTint: opt.id })}
                  className={`flex items-center gap-2 rounded-xl border px-3 py-2 text-[11px] font-semibold transition-colors ${
                    scenery.windowTint === opt.id
                      ? "border-[var(--border-active)] bg-sky-500/12 text-[var(--text-primary)] ring-1 ring-sky-500/25"
                      : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] text-[var(--text-secondary)] hover:border-[var(--border-active)]"
                  }`}
                >
                  <span className={`h-3 w-3 shrink-0 rounded-full ${opt.swatch}`} />
                  <span className="truncate">{opt.label}</span>
                </button>
              ))}
            </div>
          </div>

          {/* Office Lighting */}
          <div className="space-y-2">
            <label className="inline-flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              <LampDesk className="h-3.5 w-3.5" />
              Office Lighting (5× Ceiling Studio Downlights)
            </label>
            <p className="text-[11px] text-[var(--text-muted)]">
              Controls 5 hidden ceiling studio lights with glass glare, curtain reflection, and floor bounce.
            </p>
            <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
              {OFFICE_LIGHTING_OPTIONS.map((opt) => (
                <button
                  key={opt.id}
                  type="button"
                  onClick={() => updateScenery({ officeLighting: opt.id })}
                  className={`flex items-center gap-2 rounded-xl border px-3 py-2 text-[11px] font-semibold transition-colors ${
                    scenery.officeLighting === opt.id
                      ? "border-[var(--border-active)] bg-sky-500/12 text-[var(--text-primary)] ring-1 ring-sky-500/25"
                      : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] text-[var(--text-secondary)] hover:border-[var(--border-active)]"
                  }`}
                >
                  <span className={`h-3 w-3 shrink-0 rounded-full ${opt.swatch}`} />
                  <span className="truncate">{opt.label}</span>
                </button>
              ))}
            </div>
          </div>
        </div>

        {/* Left & Right Slider Curtains & Curtain Color */}
        <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
          {/* Curtain Open-Close Slider */}
          <div className="surface-elevated space-y-3 rounded-xl p-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <label className="inline-flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                <SlidersHorizontal className="h-3.5 w-3.5" />
                Left &amp; Right Slider Curtains
              </label>
              <span className="font-mono-num rounded-full bg-sky-500/15 px-2.5 py-0.5 text-[11px] font-bold text-sky-400">
                {scenery.curtainClosedPct === 0
                  ? "0% (Open)"
                  : scenery.curtainClosedPct === 100
                    ? "100% (Closed)"
                    : `${scenery.curtainClosedPct}% Closed`}
              </span>
            </div>

            <input
              type="range"
              min={0}
              max={100}
              step={1}
              value={scenery.curtainClosedPct}
              onChange={(e) =>
                updateScenery({ curtainClosedPct: Number(e.target.value) })
              }
              className="h-2 w-full cursor-pointer appearance-none rounded-lg bg-slate-600/40 accent-sky-500"
              aria-label="Left and right slider curtains closed percentage"
            />

            <div className="flex items-center justify-between gap-2">
              <span className="text-[10px] text-[var(--text-muted)]">0% Open</span>
              <div className="flex items-center gap-1.5">
                {[
                  { label: "Open", value: 0 },
                  { label: "Half", value: 50 },
                  { label: "Closed", value: 100 },
                ].map((preset) => (
                  <button
                    key={preset.label}
                    type="button"
                    onClick={() => updateScenery({ curtainClosedPct: preset.value })}
                    className={`rounded-lg px-2.5 py-1 text-[10px] font-semibold transition-colors ${
                      scenery.curtainClosedPct === preset.value
                        ? "bg-sky-600 text-white"
                        : "border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:border-sky-500/45 hover:text-sky-400"
                    }`}
                  >
                    {preset.label}
                  </button>
                ))}
              </div>
              <span className="text-[10px] text-[var(--text-muted)]">100% Closed</span>
            </div>
          </div>

          {/* Curtain Color */}
          <div className="space-y-2">
            <label className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              Slider Curtain Color
            </label>
            <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
              {CURTAIN_COLOR_OPTIONS.map((opt) => (
                <button
                  key={opt.id}
                  type="button"
                  onClick={() => updateScenery({ curtainColor: opt.id })}
                  className={`flex items-center gap-2 rounded-xl border px-3 py-2 text-[11px] font-semibold transition-colors ${
                    scenery.curtainColor === opt.id
                      ? "border-[var(--border-active)] bg-sky-500/12 text-[var(--text-primary)] ring-1 ring-sky-500/25"
                      : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] text-[var(--text-secondary)] hover:border-[var(--border-active)]"
                  }`}
                >
                  <span className={`h-3 w-3 shrink-0 rounded-full ${opt.swatch}`} />
                  <span className="truncate">{opt.label}</span>
                </button>
              ))}
            </div>
          </div>
        </div>

        {/* City Location & Live Weather/Time Sync */}
        <div className="surface-elevated space-y-4 rounded-xl p-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <label className="inline-flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              <MapPin className="h-3.5 w-3.5 text-sky-400" />
              City Location &amp; Live Weather Sync
            </label>
            {liveWeather && (
              <span className="text-[10px] text-[var(--text-muted)]">
                Live: {liveWeather.conditionLabel} ({liveWeather.timezone})
              </span>
            )}
          </div>

          {/* Quick City Pills */}
          <div className="flex flex-wrap gap-1.5">
            {PRESET_CITIES.map((city) => {
              const active =
                scenery.city.toLowerCase() === city.name.toLowerCase();
              return (
                <button
                  key={city.name}
                  type="button"
                  onClick={() => {
                    updateScenery({
                      city: city.name,
                      latitude: city.latitude,
                      longitude: city.longitude,
                    });
                    setCityResults([]);
                    setCitySearchedOnce(false);
                  }}
                  className={`rounded-full px-3 py-1 text-[11px] font-semibold transition-colors ${
                    active
                      ? "bg-sky-600 text-white shadow-sm"
                      : "border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:border-sky-500/45 hover:text-[var(--text-primary)]"
                  }`}
                >
                  {city.name}
                </button>
              );
            })}
          </div>

          {/* Compact Custom City Search */}
          <div className="space-y-2">
            <div className="flex items-center gap-2">
              <div className="relative flex-1">
                <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                <input
                  type="text"
                  value={cityQuery}
                  onChange={(e) => setCityQuery(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      void handleCitySearch();
                    }
                  }}
                  placeholder="Search any city worldwide (e.g., Kuching, Melaka, Sydney, Seoul)..."
                  className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] py-1.5 pl-8 pr-3 text-xs text-[var(--text-primary)] outline-none focus:border-sky-500"
                />
              </div>
              <button
                type="button"
                disabled={citySearching || cityQuery.trim().length < 2}
                onClick={() => void handleCitySearch()}
                className="inline-flex shrink-0 items-center gap-1.5 rounded-lg bg-sky-600 px-3.5 py-1.5 text-[11px] font-semibold text-white transition-colors hover:bg-sky-500 disabled:opacity-45"
              >
                {citySearching ? (
                  <>
                    <Loader2 className="h-3.5 w-3.5 animate-spin" />
                    Searching...
                  </>
                ) : (
                  "Find City"
                )}
              </button>
            </div>

            {cityResults.length > 0 && (
              <div className="flex flex-wrap gap-1.5">
                {cityResults.map((res, idx) => (
                  <button
                    key={`${res.name}-${res.latitude}-${res.longitude}-${idx}`}
                    type="button"
                    onClick={() => {
                      updateScenery({
                        city: res.name,
                        latitude: res.latitude,
                        longitude: res.longitude,
                      });
                      setCityQuery("");
                      setCityResults([]);
                      setCitySearchedOnce(false);
                      onNotify(`City view synced to ${res.name}${res.country ? `, ${res.country}` : ""}.`);
                    }}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-sky-500/35 bg-sky-500/10 px-2.5 py-1 text-[11px] font-semibold text-sky-400 transition-colors hover:bg-sky-500/20"
                  >
                    <MapPin className="h-3 w-3" />
                    <span>{res.name}</span>
                    {res.country && (
                      <span className="text-[10px] opacity-75">({res.country})</span>
                    )}
                  </button>
                ))}
              </div>
            )}

            {citySearchedOnce && !citySearching && cityResults.length === 0 && (
              <p className="text-[11px] text-[var(--text-muted)]">
                No matching cities found. Try another spelling or pick a preset city above.
              </p>
            )}
          </div>

          {/* Time of Day & Weather Preview Pills */}
          <div className="grid grid-cols-1 gap-4 pt-1 lg:grid-cols-2">
            <div className="space-y-2">
              <label className="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                Time of Day
              </label>
              <div className="flex flex-wrap gap-1.5">
                {TIME_OF_DAY_OPTIONS.map((opt) => {
                  const Icon = opt.icon;
                  const active = scenery.timeMode === opt.id;
                  return (
                    <button
                      key={opt.id}
                      type="button"
                      onClick={() => updateScenery({ timeMode: opt.id })}
                      className={`inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-[11px] font-semibold transition-colors ${
                        active
                          ? "bg-sky-600 text-white shadow-sm"
                          : "border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:border-sky-500/45 hover:text-[var(--text-primary)]"
                      }`}
                    >
                      <Icon className="h-3 w-3" />
                      {opt.label}
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="space-y-2">
              <label className="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                Weather
              </label>
              <div className="flex flex-wrap gap-1.5">
                {WEATHER_OPTIONS.map((opt) => {
                  const Icon = opt.icon;
                  const active = scenery.weatherMode === opt.id;
                  return (
                    <button
                      key={opt.id}
                      type="button"
                      onClick={() => updateScenery({ weatherMode: opt.id })}
                      className={`inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-[11px] font-semibold transition-colors ${
                        active
                          ? "bg-emerald-600 text-white shadow-sm"
                          : "border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:border-emerald-500/45 hover:text-[var(--text-primary)]"
                      }`}
                    >
                      <Icon className="h-3 w-3" />
                      {opt.label}
                    </button>
                  );
                })}
              </div>
            </div>
          </div>
        </div>
      </section>

      {/* 3. AI Engine, Local Models Storage Manager & API Token */}
      <form
        onSubmit={(e) => void handleSaveAi(e)}
        className="surface-card space-y-6 rounded-2xl p-6 text-xs"
      >
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-3">
            <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-indigo-500/15 text-indigo-400">
              <Cpu className="h-4 w-4" />
            </div>
            <div>
              <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                {isDev
                  ? "AI Engine, Local Models & Cloud API Token"
                  : "AI Assistant, Local Models & Cloud API Token"}
              </h3>
              <p className="text-xs text-[var(--text-muted)]">
                {isDev
                  ? fwProfile.modelsSubtitle
                  : "Choose your private on-device AI assistant or connect a Cloud AI token"}
              </p>
            </div>
          </div>

          <span
            className={`font-mono-num inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-[11px] font-semibold ${
              (fwProfile.usesCuda && cudaRuntime?.llama_server_running) ||
              (!isDev && !fwProfile.usesCuda && catalogOnline)
                ? "bg-emerald-500/15 text-emerald-400"
                : "bg-sky-500/15 text-sky-400"
            }`}
          >
            <HardDrive className="h-3.5 w-3.5" />
            {!isDev
              ? fwProfile.id === "CLOUD_ONLY"
                ? "Cloud AI Mode"
                : (fwProfile.usesCuda && cudaRuntime?.llama_server_running) ||
                    (!fwProfile.usesCuda && catalogOnline)
                  ? `Local AI Online • ${totalStorageGb.toFixed(2)} GB`
                  : totalStorageGb > 0
                    ? `Local AI Ready • ${totalStorageGb.toFixed(2)} GB`
                    : catalogLoading
                      ? "Checking Local AI..."
                      : "Local AI Idle"
              : fwProfile.usesCuda
                ? cudaRuntime?.llama_server_running
                  ? `CUDA Server Online • ${totalStorageGb.toFixed(2)} GB`
                  : totalStorageGb > 0
                    ? `CUDA Ready • ${totalStorageGb.toFixed(2)} GB`
                    : catalogLoading
                      ? fwProfile.checkingBadge
                      : "CUDA Server Offline"
                : catalogOnline
                  ? `${fwProfile.onlineBadgePrefix}: ${totalStorageGb.toFixed(2)} GB`
                  : catalogLoading
                    ? fwProfile.checkingBadge
                    : fwProfile.offlineBadge}
          </span>
        </div>

        {/* Local Model List + Community Benchmark Spider Chart */}
        <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
          <div className="space-y-2.5">
            {LOCAL_AGENT_PROFILES.map((agent) => {
              const isSelected = agent.id === localAgentId;
              const isRunningThis = Boolean(
                fwProfile.usesCuda &&
                  cudaRuntime?.llama_server_running &&
                  cudaRuntime.running_model_id === agent.id
              );
              const status = catalogMap[agent.id];
              const isDownloaded = Boolean(status?.downloaded);
              const displaySize = status
                ? `${status.size_gb.toFixed(2)} GB`
                : agent.sizeLabel;
              const modelMeta = getModelHardwareMeta(
                agent,
                selectedFramework,
                hardwareReport
              );
              const isPullingThis = downloadingId === agent.id;
              const isDeletingThis = deletingId === agent.id;
              const isConfirmingDel = confirmDeleteId === agent.id;

              return (
                <div
                  key={agent.id}
                  role="button"
                  tabIndex={0}
                  onClick={() => handleSelectModel(agent.id)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      handleSelectModel(agent.id);
                    }
                  }}
                  className={`cursor-pointer rounded-xl border p-3 transition-colors ${
                    isSelected
                      ? "border-[var(--border-active)] bg-sky-500/10 ring-1 ring-sky-500/25"
                      : isRunningThis
                        ? "border-emerald-500/45 bg-emerald-500/8 hover:border-emerald-500/70"
                        : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] hover:border-[var(--border-active)]"
                  }`}
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <p className="truncate font-semibold text-[var(--text-primary)]">
                          {agent.name}
                        </p>
                        {isDev ? (
                          <>
                            {isRunningThis && (
                              <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/20 px-2 py-0.5 text-[9px] font-bold text-emerald-400 ring-1 ring-emerald-500/40">
                                <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
                                Running
                              </span>
                            )}
                            {isDownloaded ? (
                              <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-[9px] font-semibold text-emerald-400">
                                Downloaded • {displaySize}
                              </span>
                            ) : (
                              <span className="rounded-full bg-slate-500/15 px-2 py-0.5 text-[9px] font-medium text-[var(--text-muted)]">
                                {catalogOnline ? `Not Installed • ${displaySize}` : displaySize}
                              </span>
                            )}
                            {modelMeta.recommendedBadge && (
                              <span className="rounded-full bg-sky-500/15 px-2 py-0.5 text-[9px] font-semibold text-sky-400">
                                {modelMeta.recommendedBadge}
                              </span>
                            )}
                            {modelMeta.vramFitLabel && !modelMeta.recommendedBadge && (
                              <span className="rounded-full bg-emerald-500/10 px-2 py-0.5 text-[9px] font-medium text-emerald-400/90">
                                {modelMeta.vramFitLabel}
                              </span>
                            )}
                          </>
                        ) : (
                          <>
                            {isRunningThis && (
                              <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/20 px-2 py-0.5 text-[9px] font-bold text-emerald-400 ring-1 ring-emerald-500/40">
                                <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
                                Active
                              </span>
                            )}
                            {isDownloaded && (
                              <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-[9px] font-semibold text-emerald-400">
                                Downloaded
                              </span>
                            )}
                            <span
                              className={`rounded-full px-2 py-0.5 text-[9px] font-semibold ${
                                modelMeta.compatStatus === "recommended"
                                  ? "bg-sky-500/15 text-sky-400"
                                  : modelMeta.compatStatus === "available"
                                    ? "bg-slate-500/15 text-[var(--text-secondary)]"
                                    : "bg-rose-500/12 text-rose-400"
                              }`}
                            >
                              {modelMeta.cleanBadgeLabel}
                            </span>
                          </>
                        )}
                      </div>
                      {isDev ? (
                        <p className="mt-0.5 truncate text-[10px] text-[var(--text-muted)]">
                          {agent.family} • <span className="font-mono-num">{agent.id}</span>
                        </p>
                      ) : (
                        <p className="mt-0.5 truncate text-[10px] text-[var(--text-muted)]">
                          {status?.downloaded
                            ? `${status.size_gb.toFixed(2)} GB stored on device`
                            : `${agent.sizeLabel.replace(/\s*\([^)]*\)/g, "")} download`}
                        </p>
                      )}
                    </div>
                    <span className="font-mono-num shrink-0 rounded-md bg-black/15 px-2 py-0.5 text-[11px] font-bold text-emerald-500 dark:bg-white/10">
                      {agent.overallRating.toFixed(1)}
                    </span>
                  </div>

                  {isPullingThis && downloadProgress && (
                    <div className="mt-2.5 space-y-1">
                      <div className="flex items-center justify-between text-[10px] text-sky-400">
                        <span className="truncate pr-2">{downloadProgress.detail}</span>
                        <span className="font-mono-num shrink-0 font-semibold">
                          {downloadProgress.progress_pct}%
                        </span>
                      </div>
                      <div className="h-1.5 w-full overflow-hidden rounded-full bg-slate-700/50">
                        <div
                          className="h-full rounded-full bg-gradient-to-r from-sky-400 to-emerald-400 transition-all duration-300"
                          style={{ width: `${Math.max(2, downloadProgress.progress_pct)}%` }}
                        />
                      </div>
                    </div>
                  )}

                  <div
                    className="mt-2.5 flex flex-wrap items-center gap-1.5"
                    onClick={(e) => e.stopPropagation()}
                  >
                    <button
                      type="button"
                      onClick={() => handleSelectModel(agent.id)}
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
                        disabled={
                          (!isDev && modelMeta.compatStatus === "unsupported") ||
                          (!fwProfile.usesCuda && !catalogOnline) ||
                          Boolean(downloadingId)
                        }
                        title={
                          !isDev && modelMeta.compatStatus === "unsupported"
                            ? "Not supported on this PC — enable Developer Mode to override"
                            : undefined
                        }
                        onClick={() => void handleDownloadModel(agent.id)}
                        className="inline-flex items-center gap-1 rounded-lg border border-emerald-500/40 bg-emerald-500/12 px-2.5 py-1 text-[10px] font-semibold text-emerald-400 hover:bg-emerald-500/20 disabled:opacity-40"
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

          {/* Community Benchmark Spider Chart */}
          <div className="surface-elevated flex flex-col justify-between rounded-2xl p-4">
            <div>
              <div className="flex items-center justify-between">
                <h4 className="text-xs font-semibold text-[var(--text-primary)]">
                  Community Benchmark Spider Chart
                </h4>
                <span className="text-[10px] text-[var(--text-muted)]">
                  {isDev ? fwProfile.baselineLabel : "Model Guide"}
                </span>
              </div>
              <p className="mt-1 text-[11px] text-[var(--text-secondary)]">
                {selectedAgent.summary}
              </p>
            </div>

            <div className="my-2 h-64 w-full">
              <ResponsiveContainer width="100%" height="100%">
                <RadarChart cx="50%" cy="50%" outerRadius="74%" data={spiderData}>
                  <PolarGrid stroke={isDark ? "rgba(148,163,184,0.22)" : "#cbd5e1"} />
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

            {isDev && (
              <div className="space-y-1 rounded-lg bg-black/15 px-3 py-2 text-[10px] dark:bg-slate-950/60">
                <p className="text-[var(--text-muted)]">
                  Backend: <span className="text-[var(--text-primary)]">{selectedModelMeta.backendLabel}</span>
                </p>
                <p className="font-mono-num truncate text-sky-400" title={selectedModelMeta.pullCommand}>
                  {selectedModelMeta.pullCommand}
                </p>
              </div>
            )}
          </div>
        </div>

        {/* Clean Mode: Single Friendly Local AI Engine Card | Dev Mode: Full Endpoint + Accelerator Cards */}
        {!isDev ? (
          <div className="surface-elevated space-y-3 rounded-2xl p-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-wrap items-center gap-2">
                <span className="inline-flex items-center gap-1.5 font-semibold text-[var(--text-primary)]">
                  <Sparkles className="h-4 w-4 text-sky-400" />
                  Local AI Engine
                </span>
                {fwProfile.id === "CLOUD_ONLY" ? (
                  <span className="rounded-full bg-indigo-500/15 px-2.5 py-0.5 text-[10px] font-semibold text-indigo-400">
                    Cloud Mode
                  </span>
                ) : (fwProfile.usesCuda && cudaRuntime?.llama_server_running) ||
                  (!fwProfile.usesCuda && catalogOnline) ? (
                  <span className="inline-flex items-center gap-1 rounded-full bg-emerald-500/15 px-2.5 py-0.5 text-[10px] font-semibold text-emerald-400">
                    <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
                    Active
                  </span>
                ) : totalStorageGb > 0 ||
                  (fwProfile.usesCuda && cudaRuntime?.llama_server_installed) ? (
                  <span className="rounded-full bg-sky-500/15 px-2.5 py-0.5 text-[10px] font-semibold text-sky-400">
                    Ready
                  </span>
                ) : (
                  <span className="rounded-full bg-amber-500/15 px-2.5 py-0.5 text-[10px] font-semibold text-amber-400">
                    Offline
                  </span>
                )}
              </div>

              <div className="flex flex-wrap items-center gap-2">
                {fwProfile.usesCuda && (
                  <>
                    {cudaRuntime?.llama_server_running ? (
                      <button
                        type="button"
                        disabled={Boolean(cudaEngineBusy)}
                        onClick={() => void handleStopCudaServer()}
                        className="inline-flex items-center gap-1.5 rounded-lg bg-rose-600 px-3 py-1.5 text-[11px] font-semibold text-white hover:bg-rose-500 disabled:opacity-50"
                      >
                        {cudaEngineBusy === "stopping" ? (
                          <Loader2 className="h-3.5 w-3.5 animate-spin" />
                        ) : (
                          <Square className="h-3 w-3" />
                        )}
                        {cudaEngineBusy === "stopping"
                          ? "Stopping..."
                          : "Stop Local AI"}
                      </button>
                    ) : !cudaRuntime?.llama_server_installed ? (
                      <button
                        type="button"
                        disabled={Boolean(cudaEngineBusy)}
                        onClick={() => void handleInstallCudaEngine()}
                        className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-600 px-3 py-1.5 text-[11px] font-semibold text-white hover:bg-emerald-500 disabled:opacity-50"
                      >
                        {cudaEngineBusy === "installing" ? (
                          <Loader2 className="h-3.5 w-3.5 animate-spin" />
                        ) : (
                          <Download className="h-3.5 w-3.5" />
                        )}
                        {cudaEngineBusy === "installing"
                          ? "Setting up..."
                          : "Setup Local AI Engine"}
                      </button>
                    ) : (
                      <button
                        type="button"
                        disabled={Boolean(cudaEngineBusy)}
                        onClick={() => void handleStartCudaServer()}
                        className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-600 px-3 py-1.5 text-[11px] font-semibold text-white hover:bg-emerald-500 disabled:opacity-50"
                      >
                        {cudaEngineBusy === "starting" ? (
                          <Loader2 className="h-3.5 w-3.5 animate-spin" />
                        ) : (
                          <Play className="h-3 w-3" />
                        )}
                        {cudaEngineBusy === "starting"
                          ? "Starting..."
                          : "Start Local AI"}
                      </button>
                    )}
                  </>
                )}
                <button
                  type="button"
                  disabled={probing}
                  onClick={() => void handleCleanHealthCheck()}
                  className="rounded-lg bg-sky-600 px-3 py-1.5 text-[11px] font-semibold text-white hover:bg-sky-500 disabled:opacity-50"
                >
                  {probing ? "Checking..." : "Run Health Check"}
                </button>
              </div>
            </div>

            {fwProfile.usesCuda &&
              runtimeProgress &&
              (runtimeProgress.status === "DOWNLOADING" ||
                cudaEngineBusy === "installing") && (
                <div className="space-y-1 rounded-lg border border-sky-500/30 bg-sky-500/8 px-3 py-2">
                  <div className="flex items-center justify-between text-[10px] text-sky-400">
                    <span className="truncate pr-2">
                      Setting up Local AI Engine...
                    </span>
                    <span className="font-mono-num shrink-0 font-semibold">
                      {runtimeProgress.progress_pct}%
                    </span>
                  </div>
                  <div className="h-1.5 w-full overflow-hidden rounded-full bg-slate-700/50">
                    <div
                      className="h-full rounded-full bg-gradient-to-r from-sky-400 to-emerald-400 transition-all duration-300"
                      style={{
                        width: `${Math.max(2, runtimeProgress.progress_pct)}%`,
                      }}
                    />
                  </div>
                </div>
              )}

            <p className="text-[11px] text-[var(--text-muted)]">
              {fwProfile.id === "CLOUD_ONLY"
                ? "Cloud AI mode is active. Add an API token below to use the AI Assistant."
                : (fwProfile.usesCuda && cudaRuntime?.llama_server_running) ||
                    (!fwProfile.usesCuda && catalogOnline)
                  ? `Private on-device AI is active with ${selectedAgent.name}.`
                  : fwProfile.usesCuda && !cudaRuntime?.llama_server_installed
                    ? "Run a quick one-time setup to enable private offline AI on this computer."
                    : totalStorageGb > 0
                      ? "Your downloaded model is ready. Click Start Local AI whenever you want to chat offline."
                      : "Download any Recommended or Available model above to run AI privately on this computer."}
            </p>

            {cleanHealthResult && (
              <div
                className={`flex items-center gap-2 rounded-lg px-3 py-2 text-[11px] ${
                  cleanHealthResult.ok
                    ? "border border-emerald-500/35 bg-emerald-500/10 text-emerald-500"
                    : "border border-amber-500/35 bg-amber-500/10 text-amber-400"
                }`}
              >
                {cleanHealthResult.ok ? (
                  <CheckCircle2 className="h-3.5 w-3.5 shrink-0" />
                ) : (
                  <WifiOff className="h-3.5 w-3.5 shrink-0" />
                )}
                <span className="font-medium">{cleanHealthResult.text}</span>
              </div>
            )}
          </div>
        ) : (
        <>
        {/* Local AI Server Endpoint (Framework-Adaptive) */}
        <div className="surface-elevated space-y-3 rounded-2xl p-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-2">
              <span className="inline-flex items-center gap-1.5 font-semibold text-[var(--text-primary)]">
                <Radio className="h-4 w-4 text-sky-400" />
                {fwProfile.serverSectionTitle}
              </span>
              {fwProfile.usesCuda && cudaRuntime?.llama_server_running && (
                <span className="font-mono-num rounded-full bg-emerald-500/15 px-2.5 py-0.5 text-[10px] font-semibold text-emerald-400">
                  Running: {cudaRuntime.running_model_id ?? "Active Model"}
                </span>
              )}
              {fwProfile.usesCuda &&
                cudaRuntime &&
                !cudaRuntime.llama_server_running && (
                  <span
                    className={`rounded-full px-2.5 py-0.5 text-[10px] font-semibold ${
                      cudaRuntime.llama_server_installed
                        ? "bg-sky-500/15 text-sky-400"
                        : "bg-amber-500/15 text-amber-400"
                    }`}
                  >
                    {cudaRuntime.llama_server_installed
                      ? "llama-server Ready (Stopped)"
                      : "llama-server Not Installed"}
                  </span>
                )}
            </div>
            <div className="flex flex-wrap items-center gap-2">
              {fwProfile.usesCuda && (
                <>
                  {cudaRuntime?.llama_server_running ? (
                    <button
                      type="button"
                      disabled={Boolean(cudaEngineBusy)}
                      onClick={() => void handleStopCudaServer()}
                      className="inline-flex items-center gap-1.5 rounded-lg bg-rose-600 px-3 py-1.5 text-[11px] font-semibold text-white hover:bg-rose-500 disabled:opacity-50"
                    >
                      {cudaEngineBusy === "stopping" ? (
                        <Loader2 className="h-3.5 w-3.5 animate-spin" />
                      ) : (
                        <Square className="h-3 w-3" />
                      )}
                      {cudaEngineBusy === "stopping"
                        ? "Stopping..."
                        : "Stop CUDA Server"}
                    </button>
                  ) : !cudaRuntime?.llama_server_installed ? (
                    <button
                      type="button"
                      disabled={Boolean(cudaEngineBusy)}
                      onClick={() => void handleInstallCudaEngine()}
                      className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-600 px-3 py-1.5 text-[11px] font-semibold text-white hover:bg-emerald-500 disabled:opacity-50"
                    >
                      {cudaEngineBusy === "installing" ? (
                        <Loader2 className="h-3.5 w-3.5 animate-spin" />
                      ) : (
                        <Download className="h-3.5 w-3.5" />
                      )}
                      {cudaEngineBusy === "installing"
                        ? "Installing..."
                        : "Install CUDA Engine (llama-server)"}
                    </button>
                  ) : (
                    <button
                      type="button"
                      disabled={Boolean(cudaEngineBusy)}
                      onClick={() => void handleStartCudaServer()}
                      className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-600 px-3 py-1.5 text-[11px] font-semibold text-white hover:bg-emerald-500 disabled:opacity-50"
                    >
                      {cudaEngineBusy === "starting" ? (
                        <Loader2 className="h-3.5 w-3.5 animate-spin" />
                      ) : (
                        <Play className="h-3 w-3" />
                      )}
                      {cudaEngineBusy === "starting"
                        ? "Starting..."
                        : "Start CUDA Server"}
                    </button>
                  )}
                </>
              )}
              <button
                type="button"
                disabled={probing}
                onClick={() => void handleProbe()}
                className="rounded-lg bg-sky-600 px-3 py-1.5 text-[11px] font-semibold text-white hover:bg-sky-500 disabled:opacity-50"
              >
                {probing ? "Probing..." : "Test Connection"}
              </button>
            </div>
          </div>

          {fwProfile.usesCuda &&
            runtimeProgress &&
            (runtimeProgress.status === "DOWNLOADING" ||
              cudaEngineBusy === "installing") && (
              <div className="space-y-1 rounded-lg border border-sky-500/30 bg-sky-500/8 px-3 py-2">
                <div className="flex items-center justify-between text-[10px] text-sky-400">
                  <span className="truncate pr-2">{runtimeProgress.detail}</span>
                  <span className="font-mono-num shrink-0 font-semibold">
                    {runtimeProgress.progress_pct}%
                  </span>
                </div>
                <div className="h-1.5 w-full overflow-hidden rounded-full bg-slate-700/50">
                  <div
                    className="h-full rounded-full bg-gradient-to-r from-sky-400 to-emerald-400 transition-all duration-300"
                    style={{ width: `${Math.max(2, runtimeProgress.progress_pct)}%` }}
                  />
                </div>
              </div>
            )}
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
            <input
              type="text"
              value={localEndpoint}
              onChange={(e) => setLocalEndpoint(e.target.value)}
              placeholder={fwProfile.defaultEndpoint}
              className="font-mono-num rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500 sm:col-span-2"
            />
            <select
              value={activeEngine}
              onChange={(e) => setActiveEngine(e.target.value)}
              className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
            >
              <option value="IGPU_780M">{fwProfile.primaryEngineOptionLabel}</option>
              <option value="NPU_XDNA1">{fwProfile.secondaryEngineOptionLabel}</option>
              <option value="CLOUD_GEMINI">Cloud API (+Web Grounding)</option>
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
        </div>

        {/* Hardware-Adaptive Accelerator Card (NVIDIA CUDA / Intel OpenVINO / AMD XDNA 1 NPU) */}
        {fwProfile.usesXdnaNpu ? (
          <div className="surface-elevated space-y-3 rounded-2xl p-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="inline-flex items-center gap-1.5 font-semibold text-[var(--text-primary)]">
                <Zap className="h-4 w-4 text-emerald-400" />
                {fwProfile.acceleratorTestTitle}
              </span>
              <button
                type="button"
                disabled={npuTesting}
                onClick={() => void handleNpuBenchmark()}
                className="rounded-lg bg-emerald-600 px-3 py-1.5 text-[11px] font-semibold text-white hover:bg-emerald-500 disabled:opacity-50"
              >
                {npuTesting ? "Running Test..." : fwProfile.acceleratorTestButton}
              </button>
            </div>
            <div className="flex flex-wrap items-center gap-2 text-[10px]">
              <span
                className={`rounded-full px-2.5 py-0.5 font-semibold ${
                  npuStatus?.npu_hardware_active
                    ? "bg-emerald-500/15 text-emerald-400"
                    : npuStatus?.online
                      ? "bg-sky-500/15 text-sky-400"
                      : "bg-amber-500/15 text-amber-400"
                }`}
              >
                {npuStatus?.online ? npuStatus.provider : "Offline"}
              </span>
              <span className="font-mono-num rounded-full bg-slate-500/15 px-2.5 py-0.5 text-[var(--text-secondary)]">
                {npuStatus?.model_id ?? "Xenova/multilingual-e5-small (INT8 ONNX)"}
              </span>
              <span className="rounded-full bg-slate-500/15 px-2.5 py-0.5 text-[var(--text-muted)]">
                Ryzen AI SW: {npuStatus?.ryzen_ai_detected ? "Detected" : "Not Installed"}
              </span>
            </div>
            <p className="text-[11px] text-[var(--text-muted)]">
              {npuStatus?.message ?? "Checking XDNA 1 NPU / ONNX status..."}
            </p>
            {npuBench && (
              <div className="rounded-lg border border-emerald-500/35 bg-emerald-500/10 px-3 py-2 font-mono-num text-[11px] text-emerald-400">
                {npuBench.message} (Total: {npuBench.total_ms.toFixed(1)} ms)
              </div>
            )}
            {!npuStatus?.npu_hardware_active && (
              <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2.5 text-[11px] leading-relaxed text-[var(--text-secondary)]">
                <p className="font-semibold text-[var(--text-primary)]">
                  Unlock Hardware NPU 0 (VitisAIExecutionProvider) — 3 Steps:
                </p>
                <ol className="mt-1 list-inside list-decimal space-y-0.5 text-[var(--text-muted)]">
                  <li>Download &amp; install AMD Ryzen AI Software MSI from <code>ryzenai.docs.amd.com/en/latest/inst.html</code>.</li>
                  <li>Keep the default Conda env name (<code>ryzen-ai-*</code>) — FerroDesk auto-detects it on startup.</li>
                  <li>Click <strong>Run XDNA 1 NPU Test</strong> above and watch Task Manager → <strong>NPU 0</strong> engage at 0% GPU.</li>
                </ol>
              </div>
            )}
          </div>
        ) : fwProfile.usesCuda ? (
          <div className="surface-elevated space-y-3 rounded-2xl p-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="inline-flex items-center gap-1.5 font-semibold text-[var(--text-primary)]">
                <Zap className="h-4 w-4 text-emerald-400" />
                {fwProfile.acceleratorTestTitle}
              </span>
              <button
                type="button"
                disabled={cudaTesting}
                onClick={() => void handleCudaBenchmark()}
                className="rounded-lg bg-emerald-600 px-3 py-1.5 text-[11px] font-semibold text-white hover:bg-emerald-500 disabled:opacity-50"
              >
                {cudaTesting ? "Running Test..." : fwProfile.acceleratorTestButton}
              </button>
            </div>
            <div className="flex flex-wrap items-center gap-2 text-[10px]">
              <span
                className={`rounded-full px-2.5 py-0.5 font-semibold ${
                  cudaRuntime?.cuda_worker_online ||
                  cudaRuntime?.llama_server_running ||
                  frameworkProbe?.online
                    ? "bg-emerald-500/15 text-emerald-400"
                    : "bg-amber-500/15 text-amber-400"
                }`}
              >
                {cudaRuntime?.cuda_worker_online
                  ? cudaRuntime.cuda_worker_provider || "CUDA Worker Online"
                  : cudaRuntime?.llama_server_running
                    ? "CUDA Server Online"
                    : frameworkProbe?.online
                      ? `${fwProfile.shortName} Online`
                      : fwProfile.offlineBadge}
              </span>
              <span className="font-mono-num rounded-full bg-slate-500/15 px-2.5 py-0.5 text-[var(--text-secondary)]">
                {cudaRuntime?.gpu_name ||
                  gpuInventory.primary?.name ||
                  fwProfile.shortName}
              </span>
              {cudaRuntime && cudaRuntime.vram_total_mb > 0 && (
                <span className="font-mono-num rounded-full bg-emerald-500/15 px-2.5 py-0.5 font-semibold text-emerald-400">
                  VRAM: {cudaRuntime.vram_free_mb} / {cudaRuntime.vram_total_mb} MB Free (
                  {(cudaRuntime.vram_free_mb / 1024).toFixed(1)} /{" "}
                  {(cudaRuntime.vram_total_mb / 1024).toFixed(1)} GB)
                </span>
              )}
              {gpuInventory.hasDualPhysicalGpu && (
                <span className="rounded-full bg-sky-500/15 px-2.5 py-0.5 font-semibold text-sky-400">
                  Dual GPU Active ({gpuInventory.physical.length} Physical)
                </span>
              )}
              <span className="rounded-full bg-slate-500/15 px-2.5 py-0.5 text-[var(--text-muted)]">
                CUDA Toolkit:{" "}
                {hardwareReport?.detected_runtimes.includes("nvidia_cuda")
                  ? "Detected"
                  : "Not Detected"}
              </span>
            </div>
            <p className="text-[11px] text-[var(--text-muted)]">
              {cudaRuntime?.message ??
                frameworkProbe?.message ??
                `Ready to test ${gpuInventory.primary?.name ?? "NVIDIA GPU"} via PyTorch / ONNX CUDA (:13306) & llama-server (:13305).`}
            </p>
            {cudaBench && (
              <div className="space-y-1 rounded-lg border border-emerald-500/35 bg-emerald-500/10 px-3 py-2 font-mono-num text-[11px] text-emerald-400">
                <p className="font-semibold">
                  [{cudaBench.provider}] {cudaBench.message}
                </p>
                <p className="text-[10px] opacity-90">
                  Total: {cudaBench.total_ms.toFixed(1)} ms • Avg:{" "}
                  {cudaBench.avg_ms_per_query.toFixed(2)} ms/query ({cudaBench.iterations}{" "}
                  iterations)
                </p>
              </div>
            )}
            <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2.5 text-[11px] leading-relaxed text-[var(--text-secondary)]">
              <p className="font-semibold text-[var(--text-primary)]">
                NVIDIA CUDA Local AI Setup (Managed Phase 2 Runtime) — 3 Steps:
              </p>
              <ol className="mt-1 list-inside list-decimal space-y-0.5 text-[var(--text-muted)]">
                <li>
                  Click <strong>Download</strong> on any recommended{" "}
                  {hardwareReport?.recommended_model_tier ?? "8B"}-tier GGUF model above (streams directly from Hugging Face).
                </li>
                <li>
                  Click <strong>Install CUDA Engine (llama-server)</strong> &amp;{" "}
                  <strong>Start CUDA Server</strong> to launch GPU inference on <code>:13305</code>.
                </li>
                <li>
                  Click <strong>{fwProfile.acceleratorTestButton}</strong> above to benchmark PyTorch/ONNX CUDA &amp; inspect live VRAM headroom.
                </li>
              </ol>
            </div>
          </div>
        ) : (
          <div className="surface-elevated space-y-3 rounded-2xl p-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="inline-flex items-center gap-1.5 font-semibold text-[var(--text-primary)]">
                <Zap className="h-4 w-4 text-emerald-400" />
                {fwProfile.acceleratorTestTitle}
              </span>
              <button
                type="button"
                disabled={probingFramework}
                onClick={() => void handleProbeFramework(selectedFramework)}
                className="rounded-lg bg-emerald-600 px-3 py-1.5 text-[11px] font-semibold text-white hover:bg-emerald-500 disabled:opacity-50"
              >
                {probingFramework ? "Testing..." : fwProfile.acceleratorTestButton}
              </button>
            </div>
            <div className="flex flex-wrap items-center gap-2 text-[10px]">
              <span
                className={`rounded-full px-2.5 py-0.5 font-semibold ${
                  frameworkProbe?.online
                    ? "bg-emerald-500/15 text-emerald-400"
                    : "bg-amber-500/15 text-amber-400"
                }`}
              >
                {frameworkProbe?.online
                  ? `${fwProfile.shortName} Online`
                  : fwProfile.offlineBadge}
              </span>
              <span className="font-mono-num rounded-full bg-slate-500/15 px-2.5 py-0.5 text-[var(--text-secondary)]">
                {gpuInventory.primary
                  ? `${gpuInventory.primary.name} (${gpuInventory.primary.vramLabel})`
                  : fwProfile.shortName}
              </span>
              {gpuInventory.hasDualPhysicalGpu && (
                <span className="rounded-full bg-sky-500/15 px-2.5 py-0.5 font-semibold text-sky-400">
                  Dual GPU Active ({gpuInventory.physical.length} Physical)
                </span>
              )}
            </div>
            <p className="text-[11px] text-[var(--text-muted)]">
              {frameworkProbe?.message ??
                `Click ${fwProfile.acceleratorTestButton} to verify your ${fwProfile.shortName} runtime.`}
            </p>
          </div>
        )}
        </>
        )}

        {/* Cloud API Token Key (Ubuntu-Style Password Dots) */}
        <div className="surface-elevated space-y-3 rounded-2xl p-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="inline-flex items-center gap-1.5 font-semibold text-[var(--text-primary)]">
              <KeyRound className="h-4 w-4 text-indigo-400" />
              Cloud AI API Token (Masked Dots)
            </span>
            {settings?.has_api_token && !clearToken && (
              <span className="font-mono-num rounded-full bg-emerald-500/15 px-2.5 py-0.5 text-[10px] font-semibold text-emerald-500">
                Saved: {settings.masked_token_dots}
              </span>
            )}
          </div>
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <select
              value={cloudProvider}
              onChange={(e) => {
                const p = e.target.value;
                setCloudProvider(p);
                if (p === "gemini") setCloudModel("gemini-2.5-flash");
                else if (p === "openai") setCloudModel("gpt-4o-mini");
                else setCloudModel("qwen/qwen-2.5-7b-instruct");
              }}
              className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
            >
              <option value="gemini">Google Gemini API (Live Search Grounding)</option>
              <option value="openai">OpenAI API</option>
              <option value="openrouter">OpenRouter / Custom</option>
            </select>
            <input
              type="text"
              value={cloudModel}
              onChange={(e) => setCloudModel(e.target.value)}
              className="font-mono-num rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-[var(--text-primary)] outline-none focus:border-sky-500"
            />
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
              >
                <Trash2 className="h-3.5 w-3.5" />
                Clear
              </button>
            )}
          </div>
          <div className="flex justify-end pt-1">
            <button
              type="submit"
              disabled={savingAi}
              className="inline-flex items-center gap-1.5 rounded-xl bg-sky-600 px-5 py-2 text-xs font-semibold text-white shadow-sm hover:bg-sky-500 disabled:opacity-50"
            >
              <Save className="h-3.5 w-3.5" />
              {savingAi ? "Saving..." : "Save AI Settings"}
            </button>
          </div>
        </div>
      </form>

      {/* 4. Developer / Testing Mode */}
      <section className="surface-card rounded-2xl p-6">
        <button
          type="button"
          onClick={() =>
            onUpdatePreferences({ testingMode: !preferences.testingMode })
          }
          className="flex w-full items-center justify-between gap-4 text-left"
        >
          <div className="flex items-start gap-3">
            <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-amber-500/15 text-amber-400">
              <FlaskConical className="h-4 w-4" />
            </div>
            <div>
              <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                Developer / Testing Mode
              </h3>
              <p className="mt-0.5 text-xs text-[var(--text-muted)]">
                Show AI thought process, response timing &amp; hardware/kernel specs, plus debugging controls:{" "}
                <strong>Run Demo Analysis</strong>,{" "}
                <strong>Community Rating Spider Chart</strong> preview on Analytics &amp; AI,{" "}
                <strong>Test Spinner</strong> in Filings, <strong>Test Animations</strong> in Job Drawer &amp;{" "}
                <strong>Phase 1</strong> badge.
              </p>
            </div>
          </div>

          <span
            className={`inline-flex h-7 w-12 shrink-0 items-center rounded-full p-0.5 transition-colors ${
              preferences.testingMode ? "bg-amber-500" : "bg-slate-600/50"
            }`}
          >
            <span
              className={`h-6 w-6 rounded-full bg-white shadow transition-transform ${
                preferences.testingMode ? "translate-x-5" : "translate-x-0"
              }`}
            />
          </span>
        </button>
      </section>
    </div>
  );
};
