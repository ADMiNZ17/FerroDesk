import type {
  GpuDeviceInfo,
  LocalAgentProfile,
  SystemHardwareReport,
} from "../types/app";

export type FrameworkId =
  | "CUDA_NVIDIA"
  | "LEMONADE_AMD"
  | "OPENVINO_INTEL"
  | "CLOUD_ONLY";

export type GpuRole = "Dedicated" | "Integrated APU" | "Virtual Display";

export interface ClassifiedGpu extends GpuDeviceInfo {
  isVirtual: boolean;
  role: GpuRole;
  vramLabel: string;
}

export interface GpuInventory {
  primary: ClassifiedGpu | null;
  physical: ClassifiedGpu[];
  virtual: ClassifiedGpu[];
  all: ClassifiedGpu[];
  hasDualPhysicalGpu: boolean;
  dedicatedGpu: ClassifiedGpu | null;
  integratedGpu: ClassifiedGpu | null;
}

export interface FrameworkUiProfile {
  id: FrameworkId;
  shortName: string;
  offlineBadge: string;
  onlineBadgePrefix: string;
  checkingBadge: string;
  modelsSubtitle: string;
  baselineLabel: string;
  serverSectionTitle: string;
  defaultEndpoint: string;
  primaryEngineOptionLabel: string;
  secondaryEngineOptionLabel: string;
  primaryAcceleratorTag: string;
  primaryEngineCardTitle: string;
  primaryEngineCardBadge: string;
  secondaryEngineCardTitle: string;
  secondaryEngineCardBadge: string;
  acceleratorTestTitle: string;
  acceleratorTestButton: string;
  usesXdnaNpu: boolean;
  usesCuda: boolean;
  usesOpenVino: boolean;
}

export type ModelCompatStatus = "recommended" | "available" | "unsupported";
export type ModelCleanBadgeLabel =
  | "Recommended"
  | "Available"
  | "Not supported";

export interface ModelHardwareMeta {
  backendLabel: string;
  pullCommand: string;
  recommendedBadge: string | null;
  vramFitLabel: string | null;
  compatStatus: ModelCompatStatus;
  cleanBadgeLabel: ModelCleanBadgeLabel;
}

export function isVirtualAdapter(gpu: GpuDeviceInfo): boolean {
  const lower = `${gpu.name} ${gpu.vendor}`.toLowerCase();
  return (
    lower.includes("microsoft basic display") ||
    lower.includes("microsoft remote display") ||
    lower.includes("parsec virtual") ||
    lower.includes("virtual desktop") ||
    lower.includes("citrix indirect") ||
    lower.includes("meta virtual") ||
    lower.includes("extension graphics adapter") ||
    lower.includes("actions microelectronics") ||
    lower.includes("virtual display") ||
    lower.includes("spacedesk") ||
    lower.includes("iddsampledriver")
  );
}

export function formatVramMb(vramMb: number): string {
  if (!vramMb || vramMb <= 0) return "Shared / Auto";
  if (vramMb >= 1024) return `${(vramMb / 1024).toFixed(1)} GB VRAM`;
  return `${vramMb} MB VRAM`;
}

function classifySingleGpu(gpu: GpuDeviceInfo): ClassifiedGpu {
  const virtual = isVirtualAdapter(gpu);
  if (virtual) {
    return {
      ...gpu,
      isVirtual: true,
      role: "Virtual Display",
      vramLabel: "Virtual",
    };
  }
  const lower = gpu.name.toLowerCase();
  const isNvidia = gpu.vendor.toLowerCase() === "nvidia" || lower.includes("nvidia") || lower.includes("geforce") || lower.includes("rtx") || lower.includes("gtx");
  const looksIntegrated =
    lower.includes("radeon(tm) graphics") ||
    lower.includes("radeon graphics") ||
    lower.includes("uhd graphics") ||
    lower.includes("iris") ||
    lower.includes("vega") ||
    lower.includes("780m") ||
    lower.includes("880m") ||
    lower.includes("890m");

  const role: GpuRole =
    isNvidia || (!looksIntegrated && gpu.vram_mb >= 3072)
      ? "Dedicated"
      : "Integrated APU";

  return {
    ...gpu,
    isVirtual: false,
    role,
    vramLabel: formatVramMb(gpu.vram_mb),
  };
}

export function classifyGpus(
  hardware: SystemHardwareReport | null | undefined
): GpuInventory {
  const raw = hardware?.gpus ?? [];
  const classified = raw.map(classifySingleGpu);

  // Order: Dedicated (by VRAM desc) -> Integrated APU (by VRAM desc) -> Virtual Display
  const roleRank = (r: GpuRole): number =>
    r === "Dedicated" ? 0 : r === "Integrated APU" ? 1 : 2;

  const sorted = [...classified].sort((a, b) => {
    const diff = roleRank(a.role) - roleRank(b.role);
    if (diff !== 0) return diff;
    return b.vram_mb - a.vram_mb;
  });

  const physical = sorted.filter((g) => !g.isVirtual);
  const virtual = sorted.filter((g) => g.isVirtual);
  const dedicatedGpu = physical.find((g) => g.role === "Dedicated") ?? null;
  const integratedGpu = physical.find((g) => g.role === "Integrated APU") ?? null;

  return {
    primary: physical[0] ?? sorted[0] ?? null,
    physical,
    virtual,
    all: sorted,
    hasDualPhysicalGpu: physical.length >= 2,
    dedicatedGpu,
    integratedGpu,
  };
}

function parseExplicitFrameworkId(raw?: string | null): FrameworkId | null {
  const norm = (raw ?? "").trim().toUpperCase();
  if (norm === "CUDA_NVIDIA" || norm === "CUDA") return "CUDA_NVIDIA";
  if (norm === "LEMONADE_AMD" || norm === "LEMONADE") return "LEMONADE_AMD";
  if (norm === "OPENVINO_INTEL" || norm === "OPENVINO") return "OPENVINO_INTEL";
  if (norm === "CLOUD_ONLY" || norm === "CLOUD") return "CLOUD_ONLY";
  return null;
}

export function getCompiledFrameworkIds(
  hardware?: SystemHardwareReport | null
): FrameworkId[] {
  const features = hardware?.enabled_compile_features ?? [];
  const compiled: FrameworkId[] = [];
  for (const feat of features) {
    const f = feat.trim().toLowerCase();
    if (f === "ai-cuda" && !compiled.includes("CUDA_NVIDIA")) {
      compiled.push("CUDA_NVIDIA");
    } else if (f === "ai-lemonade" && !compiled.includes("LEMONADE_AMD")) {
      compiled.push("LEMONADE_AMD");
    } else if (f === "ai-openvino" && !compiled.includes("OPENVINO_INTEL")) {
      compiled.push("OPENVINO_INTEL");
    }
  }
  return compiled;
}

export function resolveEffectiveFramework(
  persistedFramework?: string | null,
  hardware?: SystemHardwareReport | null
): FrameworkId {
  const compiled = getCompiledFrameworkIds(hardware);
  const hasCompileFilter = compiled.length > 0;
  const isAllowed = (fw: FrameworkId): boolean =>
    !hasCompileFilter || fw === "CLOUD_ONLY" || compiled.includes(fw);

  const persisted = parseExplicitFrameworkId(persistedFramework);
  if (persisted && isAllowed(persisted)) {
    return persisted;
  }

  const recommended = parseExplicitFrameworkId(hardware?.recommended_framework);
  if (recommended && isAllowed(recommended)) {
    return recommended;
  }

  if (compiled.length > 0) {
    return compiled[0];
  }

  return "CLOUD_ONLY";
}

export function normalizeFrameworkId(
  framework?: string | null,
  hardware?: SystemHardwareReport | null
): FrameworkId {
  return resolveEffectiveFramework(framework, hardware);
}

export function hasRealNpu(hardware?: SystemHardwareReport | null): boolean {
  const name = hardware?.npu_name?.trim();
  if (!name) return false;
  const lower = name.toLowerCase();
  if (lower === "none" || lower === "none detected" || lower === "not detected" || lower === "usb input device") {
    return false;
  }
  return true;
}

function makeGpuAcceleratorTag(gpu: ClassifiedGpu | null, fallback: string): string {
  if (!gpu) return fallback;

  // Dedicated NVIDIA GPUs: return clean concise tag e.g. "RTX3080", "RTX4090" (no IGPU_/CUDA_ prefix)
  const nvidiaMatch = gpu.name.match(/(RTX|GTX)\s*\d{3,4}(\s*(Ti|SUPER))?/i);
  if (nvidiaMatch) {
    return nvidiaMatch[0].replace(/\s+/g, "").toUpperCase();
  }

  // Dedicated AMD Radeon RX GPUs: e.g. "RX7900XTX"
  const rxMatch = gpu.name.match(/\bRX\s*\d{3,4}(\s*(XTX|XT|GRE))?/i);
  if (rxMatch) {
    return rxMatch[0].replace(/\s+/g, "").toUpperCase();
  }

  // Dedicated Intel Arc GPUs: e.g. "ARCA770"
  const arcMatch = gpu.name.match(/\bArc\s*[A-Z]\d{3,4}/i);
  if (arcMatch) {
    return arcMatch[0].replace(/\s+/g, "").toUpperCase();
  }

  // Integrated AMD Radeon APUs (e.g. 780M, 880M, 890M): keep IGPU_780M under LEMONADE_AMD
  const igpuMatch = gpu.name.match(/(780M|880M|890M)/i);
  if (igpuMatch) {
    return `${fallback}_${igpuMatch[0].toUpperCase()}`;
  }

  if (fallback === "IGPU" && gpu.role === "Integrated APU") {
    return "IGPU_780M";
  }

  return fallback;
}

export function getFrameworkUiProfile(
  framework?: string | null,
  hardware?: SystemHardwareReport | null
): FrameworkUiProfile {
  const id = resolveEffectiveFramework(framework, hardware);
  const gpus = classifyGpus(hardware);
  const npuPresent = hasRealNpu(hardware);

  if (id === "CUDA_NVIDIA") {
    const primaryGpu = gpus.dedicatedGpu ?? gpus.primary;
    const accelTag = makeGpuAcceleratorTag(primaryGpu, "CUDA");
    return {
      id,
      shortName: "NVIDIA CUDA",
      offlineBadge: "CUDA Server Offline",
      onlineBadgePrefix: "CUDA Storage",
      checkingBadge: "Checking CUDA Server...",
      modelsSubtitle:
        "Select & manage local NVIDIA CUDA models (llama-server / Ollama), or configure Cloud API token",
      baselineLabel: "vs NVIDIA CUDA Baseline",
      serverSectionTitle: "Local NVIDIA CUDA Server Endpoint",
      defaultEndpoint: "http://127.0.0.1:13305/v1",
      primaryEngineOptionLabel: "NVIDIA CUDA (llama-server / Ollama)",
      secondaryEngineOptionLabel: npuPresent
        ? "ONNX (Local NPU)"
        : "CUDA Python Worker (PyTorch / ONNX GPU)",
      primaryAcceleratorTag: accelTag,
      primaryEngineCardTitle: "NVIDIA CUDA Inference Server",
      primaryEngineCardBadge: primaryGpu
        ? `CUDA dGPU • ${primaryGpu.vramLabel}`
        : "NVIDIA CUDA",
      secondaryEngineCardTitle: npuPresent
        ? `${hardware?.npu_name ?? "Hardware NPU"}`
        : "NVIDIA CUDA / ONNX Worker",
      secondaryEngineCardBadge: npuPresent ? "Hardware NPU" : "PyTorch + ORT GPU",
      acceleratorTestTitle:
        "NVIDIA CUDA / TensorRT Accelerator (PyTorch + ONNX GPU)",
      acceleratorTestButton: "Run CUDA GPU Test",
      usesXdnaNpu: false,
      usesCuda: true,
      usesOpenVino: false,
    };
  }

  if (id === "OPENVINO_INTEL") {
    const accelTag = makeGpuAcceleratorTag(gpus.primary, "OPENVINO");
    return {
      id,
      shortName: "Intel OpenVINO",
      offlineBadge: "OpenVINO Offline",
      onlineBadgePrefix: "OpenVINO Storage",
      checkingBadge: "Checking OpenVINO...",
      modelsSubtitle:
        "Select & manage local Intel OpenVINO models (NPU / Arc / Iris), or configure Cloud API token",
      baselineLabel: "vs Intel OpenVINO Baseline",
      serverSectionTitle: "Local Intel OpenVINO Server Endpoint",
      defaultEndpoint: "http://127.0.0.1:8000/v3",
      primaryEngineOptionLabel: "Intel OpenVINO (AUTO:NPU,GPU,CPU)",
      secondaryEngineOptionLabel: "OpenVINO NPU / ONNX Runtime",
      primaryAcceleratorTag: accelTag,
      primaryEngineCardTitle: "Intel OpenVINO Model Server",
      primaryEngineCardBadge: npuPresent ? "Intel NPU + GPU" : "Intel GPU",
      secondaryEngineCardTitle: npuPresent
        ? `${hardware?.npu_name ?? "Intel AI Boost NPU"}`
        : "OpenVINO ONNX Runtime",
      secondaryEngineCardBadge: npuPresent ? "AI Boost NPU" : "OpenVINO EP",
      acceleratorTestTitle: "Intel OpenVINO Accelerator (AUTO:NPU,GPU,CPU)",
      acceleratorTestButton: "Run OpenVINO Test",
      usesXdnaNpu: false,
      usesCuda: false,
      usesOpenVino: true,
    };
  }

  if (id === "CLOUD_ONLY") {
    return {
      id,
      shortName: "Cloud API",
      offlineBadge: "Cloud-Only Mode",
      onlineBadgePrefix: "Local Storage",
      checkingBadge: "Cloud API Ready",
      modelsSubtitle:
        "Configure Google Gemini, OpenAI, or OpenRouter API token (zero local GPU VRAM required)",
      baselineLabel: "vs Cloud Baseline",
      serverSectionTitle: "Optional Local OpenAI-Compatible Endpoint",
      defaultEndpoint: "http://127.0.0.1:13305/v1",
      primaryEngineOptionLabel: "Local OpenAI-Compatible Server",
      secondaryEngineOptionLabel: "Local ONNX CPU Worker",
      primaryAcceleratorTag: "CLOUD_GEMINI",
      primaryEngineCardTitle: "Local Server (Optional)",
      primaryEngineCardBadge: "Optional Local",
      secondaryEngineCardTitle: "CPU ONNX Worker",
      secondaryEngineCardBadge: "CPU Mode",
      acceleratorTestTitle: "Hardware Accelerator Diagnostics",
      acceleratorTestButton: "Run Framework Check",
      usesXdnaNpu: false,
      usesCuda: false,
      usesOpenVino: false,
    };
  }

  // Default: LEMONADE_AMD
  const amdGpu = gpus.integratedGpu ?? gpus.primary;
  const accelTag = makeGpuAcceleratorTag(amdGpu, "IGPU");
  return {
    id: "LEMONADE_AMD",
    shortName: "AMD Lemonade",
    offlineBadge: "Lemonade Offline",
    onlineBadgePrefix: "Storage",
    checkingBadge: "Checking Lemonade...",
    modelsSubtitle:
      "Download/delete local Lemonade models, configure Google Search Grounding (Cloud) & mask API token",
    baselineLabel: "vs Ryzen Baseline",
    serverSectionTitle: "Local AMD Lemonade Server Endpoint",
    defaultEndpoint: "http://localhost:13305/v1",
    primaryEngineOptionLabel: "Lemonade (Local GPU)",
    secondaryEngineOptionLabel: "ONNX (Local NPU)",
    primaryAcceleratorTag: accelTag === "IGPU" ? "IGPU_780M" : accelTag,
    primaryEngineCardTitle: "AMD Lemonade Server",
    primaryEngineCardBadge: "Local iGPU",
    secondaryEngineCardTitle: "Ryzen AI XDNA 1 NPU",
    secondaryEngineCardBadge: "0% GPU",
    acceleratorTestTitle: "AMD Ryzen AI XDNA 1 NPU (ONNX INT8 Encoder)",
    acceleratorTestButton: "Run XDNA 1 NPU Test",
    usesXdnaNpu: true,
    usesCuda: false,
    usesOpenVino: false,
  };
}

const CUDA_MODEL_MAP: Record<
  string,
  { ollamaTag: string; approxVramGb: number }
> = {
  "Qwen3-4B-Instruct-2507-GGUF": { ollamaTag: "qwen3:4b", approxVramGb: 3.0 },
  "Qwen3-8B-GGUF": { ollamaTag: "qwen3:8b", approxVramGb: 5.5 },
  "Llama-3.2-3B-Instruct-GGUF": { ollamaTag: "llama3.2:3b", approxVramGb: 2.4 },
  "Phi-4-mini-instruct-GGUF": { ollamaTag: "phi4-mini", approxVramGb: 2.8 },
  "Gemma-3-4b-it-GGUF": { ollamaTag: "gemma3:4b", approxVramGb: 3.6 },
  "DeepSeek-Qwen3-8B-GGUF": { ollamaTag: "deepseek-r1:8b", approxVramGb: 5.5 },
};

function toCleanBadgeLabel(status: ModelCompatStatus): ModelCleanBadgeLabel {
  if (status === "recommended") return "Recommended";
  if (status === "available") return "Available";
  return "Not supported";
}

export function getModelHardwareMeta(
  agent: LocalAgentProfile,
  framework?: string | null,
  hardware?: SystemHardwareReport | null
): ModelHardwareMeta {
  const fw = resolveEffectiveFramework(framework, hardware);
  const gpus = classifyGpus(hardware);
  const primaryGpu = gpus.dedicatedGpu ?? gpus.primary;
  const vramGb = primaryGpu && primaryGpu.vram_mb > 0 ? primaryGpu.vram_mb / 1024 : 0;
  const ramGb = hardware?.ram_gb ?? 0;
  const tier = hardware?.recommended_model_tier ?? "4B";
  const cudaInfo = CUDA_MODEL_MAP[agent.id];
  const approxVramGb = cudaInfo?.approxVramGb ?? 3.0;

  const isRecommendedForTier =
    (tier === "8B" && agent.id === "Qwen3-8B-GGUF") ||
    (tier === "4B" && agent.id === "Qwen3-4B-Instruct-2507-GGUF") ||
    (tier === "1.5B" && agent.id === "Llama-3.2-3B-Instruct-GGUF");

  let compatStatus: ModelCompatStatus;
  if (fw === "CLOUD_ONLY") {
    compatStatus = "unsupported";
  } else if (fw === "CUDA_NVIDIA") {
    if (isRecommendedForTier) {
      compatStatus = "recommended";
    } else if (
      !hardware ||
      vramGb >= approxVramGb + 0.5 ||
      (vramGb >= 4 && ramGb >= 16 && approxVramGb <= 6)
    ) {
      compatStatus = "available";
    } else {
      compatStatus = "unsupported";
    }
  } else {
    // LEMONADE_AMD / OPENVINO_INTEL
    if (isRecommendedForTier) {
      compatStatus = "recommended";
    } else if (hardware && ramGb > 0 && ramGb < 8) {
      compatStatus = "unsupported";
    } else if (hardware && ramGb > 0 && approxVramGb >= 5.0 && ramGb < 12) {
      compatStatus = "unsupported";
    } else {
      compatStatus = "available";
    }
  }

  const cleanBadgeLabel = toCleanBadgeLabel(compatStatus);

  const gpuShortName = primaryGpu
    ? primaryGpu.name
        .replace(/^NVIDIA\s+GeForce\s+/i, "")
        .replace(/^AMD\s+Radeon\(TM\)\s+/i, "Radeon ")
    : fw === "CUDA_NVIDIA"
      ? "NVIDIA GPU"
      : "Local GPU";

  const recommendedBadge = isRecommendedForTier
    ? vramGb >= 1
      ? `Recommended for ${gpuShortName} (${vramGb.toFixed(0)} GB)`
      : `Recommended (${tier} Tier)`
    : null;

  if (fw === "CUDA_NVIDIA") {
    const fitsVram =
      vramGb > 0 && cudaInfo
        ? cudaInfo.approxVramGb <= vramGb - 0.8
          ? `Fits in ${vramGb.toFixed(0)} GB VRAM`
          : `Needs ~${cudaInfo.approxVramGb.toFixed(1)} GB VRAM`
        : null;
    return {
      backendLabel: `NVIDIA CUDA (${gpuShortName} • llama-server / Ollama)`,
      pullCommand: cudaInfo
        ? `ollama pull ${cudaInfo.ollamaTag}   # or llama-server --port 13305`
        : `llama-server -m ${agent.id}.gguf --port 13305 -ngl 99`,
      recommendedBadge,
      vramFitLabel: fitsVram,
      compatStatus,
      cleanBadgeLabel,
    };
  }

  if (fw === "OPENVINO_INTEL") {
    return {
      backendLabel: "Intel OpenVINO (AUTO:NPU,GPU,CPU)",
      pullCommand: `ovms --model_name ${agent.id} --port 8000`,
      recommendedBadge,
      vramFitLabel: null,
      compatStatus,
      cleanBadgeLabel,
    };
  }

  return {
    backendLabel: agent.backend,
    pullCommand: agent.pullCommand,
    recommendedBadge,
    vramFitLabel: null,
    compatStatus,
    cleanBadgeLabel,
  };
}
