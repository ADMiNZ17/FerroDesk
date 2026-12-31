import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  ArchiveRestore,
  Building2,
  Check,
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  Cloud,
  Cpu,
  Database,
  FileSpreadsheet,
  FolderOpen,
  Globe,
  HardDrive,
  ImagePlus,
  Info,
  Landmark,
  Loader2,
  MemoryStick,
  Moon,
  RefreshCw,
  Rocket,
  ShieldCheck,
  SkipForward,
  Sparkles,
  Sun,
  Trash2,
  Upload,
  X,
  Zap,
} from "lucide-react";
import {
  classifyGpus,
  hasRealNpu,
  resolveEffectiveFramework,
} from "../lib/hardwareUi";
import type { CompanyLogoResult, LogoSlotInfo, TemplateLogoSyncEntry } from "../types/app";

export type PreferredLanguage = "EN" | "BM";

export interface CompanySetupForm {
  company_name: string;
  doc_prefix: string;
  ssm_reg_no: string;
  lhdn_tin: string | null;
  msic_code: string | null;
  sst_registered: boolean;
  sst_reg_no: string | null;
  address_line1: string;
  address_line2: string;
  address_line3: string;
  correspondence_address: string | null;
  phone: string;
  email: string;
  signatory_name: string;
  signatory_title: string;
  bank_name: string;
  bank_account_no: string;
  bank_account_name: string;
}

/** Backwards-compatible alias for CompanySetupForm. */
export type OnboardingCompanyFields = CompanySetupForm;

export interface OnboardingGpuInfo {
  name: string;
  vendor: string;
  vram_mb: number;
}

export interface DetectedHardwareInfo {
  cpu_name: string;
  cpu_vendor: string;
  cpu_cores: number;
  ram_gb: number;
  gpus: OnboardingGpuInfo[];
  npu_name: string | null;
  npu_vendor: string | null;
  os_version: string;
  detected_runtimes: string[];
  recommended_framework: string;
  recommended_model_tier: string;
  enabled_compile_features: string[];
}

/** Backwards-compatible alias for DetectedHardwareInfo. */
export type OnboardingHardwareReport = DetectedHardwareInfo;

export interface OnboardingBootstrapInfo {
  workspace_root: string;
  templates_dir: string;
  database_exists: boolean;
  existing_data_detected: boolean;
  app_version: string;
  active_ai_framework: string;
}

export interface CompanySetupSubmitPayload extends CompanySetupForm {
  start_qt_no: number;
  start_inv_no: number;
  start_lo_no: number;
  start_so_no: number;
  seed_demo_data: boolean;
  ai_framework: string | null;
  preferred_theme?: "dark" | "light";
  preferred_language?: PreferredLanguage;
  logo_data_url?: string | null;
  logo_filename?: string | null;
}

/** Backwards-compatible alias for CompanySetupSubmitPayload. */
export type OnboardingSavePayload = CompanySetupSubmitPayload;

export interface OnboardingWizardProps {
  mode?: "first-run" | "edit";
  initialWorkspaceRoot?: string;
  initialTemplatesDir?: string;
  hardware?: DetectedHardwareInfo | null;
  /** Backwards-compatible alias for hardware. */
  hardwareReport?: OnboardingHardwareReport | null;
  bootstrapInfo?: OnboardingBootstrapInfo | null;
  initialProfile?: Partial<CompanySetupForm>;
  initialLogoDataUrl?: string | null;
  /** Backwards-compatible alias for initialLogoDataUrl. */
  logoDataUrl?: string | null;
  companyLogos?: CompanyLogoResult | null;
  initialTheme?: "dark" | "light";
  initialLanguage?: PreferredLanguage;
  reducedMotion?: boolean;
  testingMode?: boolean;
  onComplete: (payload: CompanySetupSubmitPayload) => Promise<void>;
  onRestoreWorkspace: (sourcePath: string) => Promise<void | string>;
  onPickFolder?: () => Promise<string | null>;
  onChangeWorkspaceRoot?: (path: string) => Promise<void>;
  onUploadLogo?: (
    filename: string,
    base64Data: string,
    slot?: "landscape" | "portrait" | "auto"
  ) => Promise<CompanyLogoResult | void>;
  onRemoveLogo?: (
    slot?: "landscape" | "portrait" | "all"
  ) => Promise<CompanyLogoResult | void>;
  onRescanHardware?: () => Promise<void>;
  onCancel?: () => void;
  onThemeChange?: (theme: "dark" | "light") => void;
  onLanguageChange?: (lang: PreferredLanguage) => void;
}

type WizardStep = 1 | 2 | 3 | 4;

interface AiFrameworkOption {
  id: "OPENVINO_INTEL" | "CUDA_NVIDIA" | "LEMONADE_AMD" | "CLOUD_ONLY";
  label: string;
  subtitle: string;
  hardwareHint: string;
  icon: React.ComponentType<{ className?: string }>;
  accent: string;
}

const AI_FRAMEWORKS: AiFrameworkOption[] = [
  {
    id: "OPENVINO_INTEL",
    label: "OpenVINO (Intel)",
    subtitle: "Intel Core Ultra NPU, Arc & Iris Xe",
    hardwareHint: "Best for Intel Core Ultra NPU and Intel Arc / Iris graphics.",
    icon: HardDrive,
    accent: "text-sky-500",
  },
  {
    id: "CUDA_NVIDIA",
    label: "CUDA (NVIDIA)",
    subtitle: "NVIDIA RTX / GTX CUDA Acceleration",
    hardwareHint: "Best for dedicated NVIDIA GPUs with CUDA support.",
    icon: Cpu,
    accent: "text-emerald-500",
  },
  {
    id: "LEMONADE_AMD",
    label: "Lemonade (AMD)",
    subtitle: "AMD Radeon iGPU & Ryzen AI XDNA NPU",
    hardwareHint: "Best for AMD Ryzen AI laptops & Radeon iGPU/NPU systems.",
    icon: Zap,
    accent: "text-rose-500",
  },
  {
    id: "CLOUD_ONLY",
    label: "Cloud-Only",
    subtitle: "Cloud API — zero local VRAM required",
    hardwareHint: "Lightweight mode for any PC without local AI runtimes.",
    icon: Cloud,
    accent: "text-indigo-500",
  },
];

const STEPS: { num: WizardStep; label: string; pillLabel: string }[] = [
  { num: 1, label: "Company Identity & Logo", pillLabel: "Company & Logo" },
  { num: 2, label: "Malaysia LHDN, Banking & Signatory", pillLabel: "Tax & Banking" },
  { num: 3, label: "Workspace, Templates & AI Setup", pillLabel: "Workspace & AI" },
  { num: 4, label: "Starting Mode & Preferences", pillLabel: "Preferences & Finish" },
];

const MAX_LOGO_BYTES = 4 * 1024 * 1024;
const ALLOWED_LOGO_TYPES = new Set([
  "image/png",
  "image/jpeg",
  "image/webp",
  "image/svg+xml",
]);

/**
 * Reads an image file (PNG, JPG, WebP, or SVG), measures natural pixel dimensions & aspect ratio,
 * and converts SVG / WebP to crisp PNG via HTML5 <canvas> so Microsoft Excel 365 renders every
 * logo with 100% compatibility and zero distortion.
 */
async function prepareLogoImageForUpload(file: File): Promise<{
  filename: string;
  dataUrl: string;
  width: number;
  height: number;
  aspectRatio: number;
  detectedSlot: "landscape" | "portrait";
}> {
  const isSvg =
    file.type === "image/svg+xml" || /\.svg$/i.test(file.name);
  const isWebp =
    file.type === "image/webp" || /\.webp$/i.test(file.name);

  const rawDataUrl = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") resolve(reader.result);
      else reject(new Error("Could not read image file."));
    };
    reader.onerror = () => reject(new Error("Failed to read image file."));
    reader.readAsDataURL(file);
  });

  const img = await new Promise<HTMLImageElement>((resolve, reject) => {
    const el = new Image();
    el.onload = () => resolve(el);
    el.onerror = () => reject(new Error("Could not decode image file."));
    el.src = rawDataUrl;
  });

  let width = img.naturalWidth || img.width || 1024;
  let height = img.naturalHeight || img.height || 1024;

  // For SVG without explicit pixel width/height or tiny viewBox, rasterize crisply at >= 1024px
  let outDataUrl = rawDataUrl;
  let outName = file.name;
  if (isSvg || isWebp) {
    let targetW = width;
    let targetH = height;
    if (isSvg && Math.max(targetW, targetH) < 1024) {
      const scale = 1024 / Math.max(targetW, targetH, 1);
      targetW = Math.max(1, Math.round(targetW * scale));
      targetH = Math.max(1, Math.round(targetH * scale));
    }
    targetW = Math.min(targetW, 2400);
    targetH = Math.min(targetH, 2400);

    const canvas = document.createElement("canvas");
    canvas.width = targetW;
    canvas.height = targetH;
    const ctx = canvas.getContext("2d");
    if (!ctx) {
      throw new Error("Browser canvas unavailable for image conversion.");
    }
    ctx.clearRect(0, 0, targetW, targetH);
    ctx.drawImage(img, 0, 0, targetW, targetH);
    outDataUrl = canvas.toDataURL("image/png");
    width = targetW;
    height = targetH;
    outName = file.name.replace(/\.(svg|webp)$/i, ".png");
  }

  const aspectRatio = Math.round((width / Math.max(height, 1)) * 100) / 100;
  const detectedSlot: "landscape" | "portrait" =
    aspectRatio > 1.15 ? "landscape" : "portrait";

  return {
    filename: outName,
    dataUrl: outDataUrl,
    width,
    height,
    aspectRatio,
    detectedSlot,
  };
}

function summarizeTemplateSync(details: TemplateLogoSyncEntry[]): string {
  if (details.length === 0) return "";
  const shortName = (fn: string) =>
    fn
      .replace(/^ADMNZ_/i, "")
      .replace(/_Template\.xlsx$/i, "")
      .replace(/Quotation/i, "QT")
      .replace(/Invoice/i, "INV")
      .replace(/Local_Order/i, "LO")
      .replace(/Service_Order_Itemized/i, "SO-Item")
      .replace(/Service_Order_Package/i, "SO-Pkg")
      .replace(/Claim_Form/i, "Claim");

  const landNames: string[] = [];
  const portNames: string[] = [];
  const mixedNames: string[] = [];
  for (const d of details) {
    const label = shortName(d.filename);
    if (d.chosen_variant === "landscape") landNames.push(label);
    else if (d.chosen_variant === "portrait") portNames.push(label);
    else if (d.chosen_variant === "mixed") mixedNames.push(label);
  }
  const parts: string[] = [`Synced ${details.length} template(s)`];
  if (landNames.length > 0) parts.push(`Landscape → ${landNames.join("/")}`);
  if (portNames.length > 0) parts.push(`Square/Portrait → ${portNames.join("/")}`);
  if (mixedNames.length > 0) parts.push(`Smart Split → ${mixedNames.join("/")}`);
  return parts.join(" • ");
}

function sanitizeDocPrefix(raw: string): string {
  return raw.toUpperCase().replace(/[^A-Z0-9]/g, "").slice(0, 8);
}

function derivePrefixFromCompany(name: string): string {
  const words = name
    .trim()
    .replace(/[^a-zA-Z0-9\s]/g, " ")
    .split(/\s+/)
    .filter(Boolean);
  if (words.length === 0) return "";
  if (words.length === 1) {
    return sanitizeDocPrefix(words[0].slice(0, 6));
  }
  const firstWord = sanitizeDocPrefix(words[0]);
  if (firstWord.length >= 2 && firstWord.length <= 6) {
    return firstWord;
  }
  const acronym = words
    .map((w) => w[0])
    .join("")
    .slice(0, 6);
  return sanitizeDocPrefix(acronym || firstWord);
}

function padDocNo(n: number): string {
  const safe = Number.isFinite(n) && n >= 1 ? Math.floor(n) : 1;
  return String(safe).padStart(4, "0");
}

function formatVram(vramMb: number): string {
  if (!vramMb || vramMb <= 0) return "Shared / Auto";
  if (vramMb >= 1024) {
    return `${(vramMb / 1024).toFixed(1)} GB VRAM`;
  }
  return `${vramMb} MB VRAM`;
}

function extractErrorMessage(err: unknown): string {
  if (typeof err === "string") return err;
  if (err && typeof err === "object" && "message" in err) {
    return String((err as { message: unknown }).message);
  }
  return "An unexpected error occurred.";
}

export const OnboardingWizard: React.FC<OnboardingWizardProps> = ({
  mode = "first-run",
  initialWorkspaceRoot,
  initialTemplatesDir,
  hardware,
  hardwareReport,
  bootstrapInfo,
  initialProfile,
  initialLogoDataUrl,
  logoDataUrl,
  companyLogos,
  initialTheme = "dark",
  initialLanguage = "EN",
  reducedMotion = false,
  testingMode = false,
  onComplete,
  onRestoreWorkspace,
  onPickFolder,
  onChangeWorkspaceRoot,
  onUploadLogo,
  onRemoveLogo,
  onRescanHardware,
  onCancel,
  onThemeChange,
  onLanguageChange,
}) => {
  const activeHardware = hardware ?? hardwareReport ?? null;
  const externalLogoUrl = logoDataUrl !== undefined ? logoDataUrl : initialLogoDataUrl ?? null;

  const [step, setStep] = useState<WizardStep>(1);

  // Step 1 fields
  const [companyName, setCompanyName] = useState(
    initialProfile?.company_name ?? ""
  );
  const [docPrefix, setDocPrefix] = useState(
    initialProfile?.doc_prefix ?? ""
  );
  const [prefixManuallyEdited, setPrefixManuallyEdited] = useState(
    Boolean(initialProfile?.doc_prefix)
  );
  const [ssmRegNo, setSsmRegNo] = useState(initialProfile?.ssm_reg_no ?? "");
  const [phone, setPhone] = useState(initialProfile?.phone ?? "");
  const [email, setEmail] = useState(initialProfile?.email ?? "");
  const [addressLine1, setAddressLine1] = useState(
    initialProfile?.address_line1 ?? ""
  );
  const [addressLine2, setAddressLine2] = useState(
    initialProfile?.address_line2 ?? ""
  );
  const [addressLine3, setAddressLine3] = useState(
    initialProfile?.address_line3 ?? ""
  );
  const [correspondenceAddress, setCorrespondenceAddress] = useState(
    initialProfile?.correspondence_address ?? ""
  );

  // Dual-logo upload state (Landscape > 1.15:1 + Square/Portrait <= 1.15:1, empty by default)
  const autoFileInputRef = useRef<HTMLInputElement | null>(null);
  const landscapeFileInputRef = useRef<HTMLInputElement | null>(null);
  const portraitFileInputRef = useRef<HTMLInputElement | null>(null);
  const [localLogoDataUrl, setLocalLogoDataUrl] = useState<string | null>(
    externalLogoUrl
  );
  const [localLogoFilename, setLocalLogoFilename] = useState<string | null>(null);
  const [landscapeSlot, setLandscapeSlot] = useState<LogoSlotInfo | null>(
    companyLogos?.landscape ?? null
  );
  const [portraitSlot, setPortraitSlot] = useState<LogoSlotInfo | null>(
    companyLogos?.portrait ?? null
  );
  const [logoDraggingZone, setLogoDraggingZone] = useState<
    null | "auto" | "landscape" | "portrait"
  >(null);
  const [logoBusy, setLogoBusy] = useState(false);
  const [logoError, setLogoError] = useState<string | null>(null);
  const [logoSyncBanner, setLogoSyncBanner] = useState<string | null>(null);

  useEffect(() => {
    setLocalLogoDataUrl(externalLogoUrl);
  }, [externalLogoUrl]);

  useEffect(() => {
    if (companyLogos !== undefined) {
      setLandscapeSlot(companyLogos?.landscape ?? null);
      setPortraitSlot(companyLogos?.portrait ?? null);
    }
  }, [companyLogos]);

  const activeLogoDataUrl =
    portraitSlot?.data_url ??
    landscapeSlot?.data_url ??
    (onUploadLogo ? externalLogoUrl : localLogoDataUrl);
  const hasAnyLogo = Boolean(landscapeSlot || portraitSlot || activeLogoDataUrl);

  // Step 2 fields
  const [lhdnTin, setLhdnTin] = useState(initialProfile?.lhdn_tin ?? "");
  const [msicCode, setMsicCode] = useState(
    initialProfile?.msic_code ?? "62099"
  );
  const [sstRegistered, setSstRegistered] = useState(
    Boolean(initialProfile?.sst_registered)
  );
  const [sstRegNo, setSstRegNo] = useState(initialProfile?.sst_reg_no ?? "");
  const [bankName, setBankName] = useState(initialProfile?.bank_name ?? "");
  const [bankAccountNo, setBankAccountNo] = useState(
    initialProfile?.bank_account_no ?? ""
  );
  const [bankAccountName, setBankAccountName] = useState(
    initialProfile?.bank_account_name ?? ""
  );
  const [signatoryName, setSignatoryName] = useState(
    initialProfile?.signatory_name ?? ""
  );
  const [signatoryTitle, setSignatoryTitle] = useState(
    initialProfile?.signatory_title ?? ""
  );

  // Step 3 fields
  const resolvedInitialWorkspace =
    bootstrapInfo?.workspace_root || initialWorkspaceRoot || "";
  const resolvedTemplatesDir =
    bootstrapInfo?.templates_dir || initialTemplatesDir || "";

  const [workspaceInput, setWorkspaceInput] = useState(resolvedInitialWorkspace);
  const [workspaceBusy, setWorkspaceBusy] = useState(false);
  const [workspaceMessage, setWorkspaceMessage] = useState<{
    type: "ok" | "err";
    text: string;
  } | null>(null);
  const [hwScanning, setHwScanning] = useState(false);
  const [hwError, setHwError] = useState<string | null>(null);
  const [selectedFramework, setSelectedFramework] = useState<string>(() =>
    resolveEffectiveFramework(
      bootstrapInfo?.active_ai_framework,
      activeHardware
    )
  );
  const [frameworkManuallyPicked, setFrameworkManuallyPicked] = useState(
    Boolean(bootstrapInfo?.active_ai_framework)
  );

  // Step 4 fields (0 -> next 0001, preserves existing sequences in edit mode)
  const [seedDemoData, setSeedDemoData] = useState(false);
  const [startQtNo, setStartQtNo] = useState(0);
  const [startInvNo, setStartInvNo] = useState(0);
  const [startLoNo, setStartLoNo] = useState(0);
  const [startSoNo, setStartSoNo] = useState(0);
  const [selectedTheme, setSelectedTheme] = useState<"dark" | "light">(
    initialTheme
  );
  const [selectedLanguage, setSelectedLanguage] =
    useState<PreferredLanguage>(initialLanguage);

  // Restore modal/drawer state
  const [restoreOpen, setRestoreOpen] = useState(false);
  const [restorePath, setRestorePath] = useState("");
  const [restoreBusy, setRestoreBusy] = useState(false);
  const [restoreError, setRestoreError] = useState<string | null>(null);
  const [restoreSuccess, setRestoreSuccess] = useState<string | null>(null);

  // Submission / validation state
  const [stepError, setStepError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);

  // Sync workspace path when bootstrapInfo or initialWorkspaceRoot updates
  useEffect(() => {
    if (resolvedInitialWorkspace) {
      setWorkspaceInput(resolvedInitialWorkspace);
    }
  }, [resolvedInitialWorkspace]);

  // Auto-select recommended AI framework if user hasn't explicitly chosen one
  useEffect(() => {
    if (!frameworkManuallyPicked && activeHardware) {
      setSelectedFramework(resolveEffectiveFramework(null, activeHardware));
    }
  }, [frameworkManuallyPicked, activeHardware]);

  const effectivePrefix = useMemo(() => {
    const cleaned = sanitizeDocPrefix(docPrefix);
    return cleaned.length >= 2 ? cleaned : "COMP";
  }, [docPrefix]);

  const displayVersion = (bootstrapInfo?.app_version ?? "1.1.1").replace(
    /^v/i,
    ""
  );

  const gpuInventory = useMemo(
    () => classifyGpus(activeHardware),
    [activeHardware]
  );
  const npuDetected = useMemo(
    () => hasRealNpu(activeHardware),
    [activeHardware]
  );
  const recommendedLocalFramework = useMemo(
    () => resolveEffectiveFramework(null, activeHardware),
    [activeHardware]
  );
  const supportsLocalAi = recommendedLocalFramework !== "CLOUD_ONLY";

  const handleCompanyNameChange = (value: string) => {
    setCompanyName(value);
    if (!prefixManuallyEdited) {
      setDocPrefix(derivePrefixFromCompany(value));
    }
    if (stepError) setStepError(null);
  };

  const handleLogoFile = async (
    file: File | undefined,
    requestedSlot: "auto" | "landscape" | "portrait" = "auto"
  ) => {
    if (!file) return;
    setLogoError(null);

    const extOk = /\.(png|jpe?g|webp|svg)$/i.test(file.name);
    if (!ALLOWED_LOGO_TYPES.has(file.type) && !extOk) {
      setLogoError("Please choose a PNG, JPG, WebP, or SVG image.");
      return;
    }
    if (file.size > MAX_LOGO_BYTES) {
      setLogoError("Logo file must be 4 MB or smaller.");
      return;
    }

    setLogoBusy(true);
    try {
      const prepared = await prepareLogoImageForUpload(file);
      const effectiveSlot =
        requestedSlot === "auto" ? prepared.detectedSlot : requestedSlot;
      setLocalLogoDataUrl(prepared.dataUrl);
      setLocalLogoFilename(prepared.filename);

      if (onUploadLogo) {
        const res = await onUploadLogo(
          prepared.filename,
          prepared.dataUrl,
          effectiveSlot
        );
        if (res) {
          setLandscapeSlot(res.landscape ?? null);
          setPortraitSlot(res.portrait ?? null);
          const summary = summarizeTemplateSync(res.template_sync_details ?? []);
          setLogoSyncBanner(
            summary ||
              `Synced ${effectiveSlot === "portrait" ? "Square/Portrait" : "Landscape"} (${prepared.width}×${prepared.height}) to templates.`
          );
        }
      } else {
        const localSlot: LogoSlotInfo = {
          variant: effectiveSlot,
          path: prepared.filename,
          data_url: prepared.dataUrl,
          width: prepared.width,
          height: prepared.height,
          aspect_ratio: prepared.aspectRatio,
        };
        if (effectiveSlot === "landscape") setLandscapeSlot(localSlot);
        else setPortraitSlot(localSlot);
        setLogoSyncBanner(
          `Detected ${prepared.width}×${prepared.height} (${prepared.aspectRatio.toFixed(2)}:1 ${effectiveSlot === "portrait" ? "Square/Portrait" : "Landscape"}).`
        );
      }
    } catch (err) {
      setLogoError(extractErrorMessage(err));
    } finally {
      setLogoBusy(false);
      if (autoFileInputRef.current) autoFileInputRef.current.value = "";
      if (landscapeFileInputRef.current) landscapeFileInputRef.current.value = "";
      if (portraitFileInputRef.current) portraitFileInputRef.current.value = "";
    }
  };

  const handleRemoveLogoClick = async (
    slot: "landscape" | "portrait" | "all" = "all"
  ) => {
    setLogoError(null);
    setLogoBusy(true);
    try {
      if (slot === "all") {
        setLocalLogoDataUrl(null);
        setLocalLogoFilename(null);
        setLandscapeSlot(null);
        setPortraitSlot(null);
      } else if (slot === "landscape") {
        setLandscapeSlot(null);
      } else {
        setPortraitSlot(null);
      }

      if (onRemoveLogo) {
        const res = await onRemoveLogo(slot);
        if (res) {
          setLandscapeSlot(res.landscape ?? null);
          setPortraitSlot(res.portrait ?? null);
          if (res.has_logo) {
            const summary = summarizeTemplateSync(res.template_sync_details ?? []);
            setLogoSyncBanner(summary || "Updated templates with remaining logo.");
          } else {
            setLogoSyncBanner("Cleared logos from all templates (placeholder restored).");
          }
        }
      }
    } catch (err) {
      setLogoError(extractErrorMessage(err));
    } finally {
      setLogoBusy(false);
    }
  };

  const handlePickWorkspaceFolder = async () => {
    if (!onPickFolder) return;
    setWorkspaceBusy(true);
    setWorkspaceMessage(null);
    try {
      const picked = await onPickFolder();
      if (picked) {
        setWorkspaceInput(picked);
        if (onChangeWorkspaceRoot) {
          await onChangeWorkspaceRoot(picked);
          setWorkspaceMessage({
            type: "ok",
            text: "Workspace folder selected and verified.",
          });
        }
      }
    } catch (err) {
      setWorkspaceMessage({
        type: "err",
        text: extractErrorMessage(err),
      });
    } finally {
      setWorkspaceBusy(false);
    }
  };

  const handleApplyWorkspacePath = async () => {
    const trimmed = workspaceInput.trim();
    if (!trimmed) {
      setWorkspaceMessage({
        type: "err",
        text: "Please enter a valid folder path.",
      });
      return;
    }
    if (!onChangeWorkspaceRoot) {
      setWorkspaceMessage({
        type: "ok",
        text: "Workspace path recorded.",
      });
      return;
    }
    setWorkspaceBusy(true);
    setWorkspaceMessage(null);
    try {
      await onChangeWorkspaceRoot(trimmed);
      setWorkspaceMessage({
        type: "ok",
        text: "Workspace folder updated and verified.",
      });
    } catch (err) {
      setWorkspaceMessage({
        type: "err",
        text: extractErrorMessage(err),
      });
    } finally {
      setWorkspaceBusy(false);
    }
  };

  const handleRescanHardwareClick = async () => {
    if (!onRescanHardware) return;
    setHwScanning(true);
    setHwError(null);
    try {
      await onRescanHardware();
    } catch (err) {
      setHwError(extractErrorMessage(err));
    } finally {
      setHwScanning(false);
    }
  };

  const handleRestoreSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const cleaned = restorePath.trim().replace(/^"(.*)"$/, "$1");
    if (!cleaned) {
      setRestoreError(
        "Paste the full path to a workspace.db, admnz_ssm.db, workspace folder, or .zip backup."
      );
      return;
    }
    setRestoreBusy(true);
    setRestoreError(null);
    setRestoreSuccess(null);
    try {
      const result = await onRestoreWorkspace(cleaned);
      setRestoreSuccess(
        typeof result === "string" && result.trim()
          ? result
          : "Backup restored successfully!"
      );
    } catch (err) {
      setRestoreError(extractErrorMessage(err));
    } finally {
      setRestoreBusy(false);
    }
  };

  const validateAndNext = () => {
    setStepError(null);
    if (step === 1) {
      if (!companyName.trim()) {
        setStepError("Please enter your Company Name to continue.");
        return;
      }
      const cleanedPrefix = sanitizeDocPrefix(docPrefix);
      if (cleanedPrefix.length === 1) {
        setStepError("Document Prefix must be 2 to 8 uppercase letters/numbers (or leave blank for COMP).");
        return;
      }
      setStep(2);
      return;
    }
    if (step === 2) {
      setStep(3);
      return;
    }
    if (step === 3) {
      setStep(4);
    }
  };

  const handleFinish = async () => {
    setStepError(null);
    if (!companyName.trim()) {
      setStep(1);
      setStepError("Please enter your Company Name before finishing.");
      return;
    }

    const safeStart = (v: number) =>
      Number.isFinite(v) && v >= 0 ? Math.floor(v) : 0;

    const cleanedPrefix = sanitizeDocPrefix(docPrefix);
    const finalPrefix = cleanedPrefix.length >= 2 ? cleanedPrefix : "COMP";

    const payload: CompanySetupSubmitPayload = {
      company_name: companyName.trim(),
      doc_prefix: finalPrefix,
      ssm_reg_no: ssmRegNo.trim(),
      lhdn_tin: lhdnTin.trim() || null,
      msic_code: msicCode.trim() || "62099",
      sst_registered: sstRegistered,
      sst_reg_no: sstRegistered ? sstRegNo.trim() || null : null,
      address_line1: addressLine1.trim(),
      address_line2: addressLine2.trim(),
      address_line3: addressLine3.trim(),
      correspondence_address: correspondenceAddress.trim() || null,
      phone: phone.trim(),
      email: email.trim(),
      signatory_name: signatoryName.trim(),
      signatory_title: signatoryTitle.trim(),
      bank_name: bankName.trim(),
      bank_account_no: bankAccountNo.trim(),
      bank_account_name: bankAccountName.trim(),
      start_qt_no: safeStart(startQtNo),
      start_inv_no: safeStart(startInvNo),
      start_lo_no: safeStart(startLoNo),
      start_so_no: safeStart(startSoNo),
      seed_demo_data: seedDemoData,
      ai_framework: selectedFramework || null,
      preferred_theme: selectedTheme,
      preferred_language: selectedLanguage,
      logo_data_url: activeLogoDataUrl,
      logo_filename: localLogoFilename,
    };

    setSubmitting(true);
    try {
      await onComplete(payload);
    } catch (err) {
      setStepError(extractErrorMessage(err));
    } finally {
      setSubmitting(false);
    }
  };

  const handleThemePick = (nextTheme: "dark" | "light") => {
    setSelectedTheme(nextTheme);
    onThemeChange?.(nextTheme);
  };

  const handleLanguagePick = (nextLang: PreferredLanguage) => {
    setSelectedLanguage(nextLang);
    onLanguageChange?.(nextLang);
  };

  const inputClass =
    "w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3.5 py-2.5 text-sm text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:border-[var(--border-active)] focus:outline-none focus:ring-2 focus:ring-sky-500/20";

  const labelClass =
    "mb-1.5 block text-xs font-medium text-[var(--text-secondary)]";

  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center overflow-hidden bg-[var(--bg-canvas)]/95 p-4 backdrop-blur-md">
      {/* Subtle Ambient Glow (CSS-only, respects reducedMotion) */}
      {!reducedMotion && (
        <div
          className="animate-aurora pointer-events-none fixed -top-32 left-1/2 h-80 w-[46rem] -translate-x-1/2 rounded-full opacity-25 blur-3xl"
          style={{ background: "var(--aurora-gradient)" }}
        />
      )}

      {/* Main Wizard Shell */}
      <div className="glass-panel window-glass-chrome relative z-10 flex max-h-[92vh] w-full max-w-4xl flex-col overflow-hidden rounded-3xl shadow-2xl">
        {/* Top Header Bar */}
        <header className="border-b border-[var(--border-subtle)] px-6 py-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex items-center gap-3">
              <div className="flex h-10 w-10 items-center justify-center overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-gradient-to-br from-sky-500 to-indigo-600 text-sm font-bold text-white shadow-md shadow-sky-500/20">
                {activeLogoDataUrl ? (
                  <img
                    src={activeLogoDataUrl}
                    alt="Company logo"
                    className="h-full w-full bg-white/95 object-contain p-1 dark:bg-slate-900/90"
                  />
                ) : (
                  <Building2 className="h-5 w-5" />
                )}
              </div>
              <div>
                <div className="flex flex-wrap items-center gap-2">
                  <span className="rounded-md bg-sky-500/15 px-2 py-0.5 text-[10px] font-bold uppercase tracking-wider text-sky-600 dark:text-sky-300">
                    FerroDesk
                  </span>
                  <h1 className="text-base font-semibold tracking-tight text-[var(--text-primary)]">
                    {mode === "edit"
                      ? "Company & Workspace Setup"
                      : "First-Time Workspace Setup"}
                  </h1>
                  <span className="font-mono-num rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] px-2 py-0.5 text-[10px] font-semibold text-[var(--text-muted)]">
                    v{displayVersion}
                  </span>
                </div>
                <p className="text-xs text-[var(--text-muted)]">
                  Step {step} of 4 — {STEPS[step - 1].label}
                </p>
              </div>
            </div>

            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => {
                  setRestoreError(null);
                  setRestoreSuccess(null);
                  setRestoreOpen((prev) => !prev);
                }}
                className="inline-flex items-center gap-1.5 rounded-xl border border-sky-500/35 bg-sky-500/10 px-3 py-2 text-xs font-semibold text-sky-700 transition-colors hover:bg-sky-500/20 dark:text-sky-300"
              >
                <ArchiveRestore className="h-3.5 w-3.5" />
                Restore Existing Database / Backup
              </button>

              {mode === "edit" && onCancel && (
                <button
                  type="button"
                  onClick={onCancel}
                  aria-label="Close setup wizard"
                  className="rounded-xl p-2 text-[var(--text-muted)] transition-colors hover:bg-[var(--bg-surface-elevated)] hover:text-[var(--text-primary)]"
                >
                  <X className="h-4 w-4" />
                </button>
              )}
            </div>
          </div>

          {/* 4-Step Progress Pills */}
          <div className="mt-4 grid grid-cols-2 gap-2 sm:grid-cols-4">
            {STEPS.map((item) => {
              const isActive = step === item.num;
              const isCompleted = step > item.num;
              const canJump =
                item.num < step || (item.num > step && Boolean(companyName.trim()));
              return (
                <button
                  key={item.num}
                  type="button"
                  disabled={!canJump && !isActive}
                  onClick={() => {
                    if (canJump) {
                      setStepError(null);
                      setStep(item.num);
                    }
                  }}
                  className={`flex items-center gap-2 rounded-xl border px-3 py-2 text-left transition-colors ${
                    isActive
                      ? "border-sky-500/45 bg-sky-500/12 text-sky-700 dark:text-sky-200"
                      : isCompleted
                        ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-700 hover:bg-emerald-500/15 dark:text-emerald-300"
                        : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/60 text-[var(--text-muted)] disabled:cursor-default"
                  }`}
                >
                  <span
                    className={`font-mono-num flex h-5 w-5 shrink-0 items-center justify-center rounded-full text-[11px] font-bold ${
                      isActive
                        ? "bg-sky-500 text-white"
                        : isCompleted
                          ? "bg-emerald-500 text-white"
                          : "bg-[var(--bg-surface)] text-[var(--text-muted)]"
                    }`}
                  >
                    {isCompleted ? <Check className="h-3 w-3" /> : item.num}
                  </span>
                  <span className="truncate text-xs font-semibold">
                    {item.num}. {item.pillLabel}
                  </span>
                </button>
              );
            })}
          </div>

          {/* Inline Restore Existing Database / Backup Drawer */}
          {restoreOpen && (
            <form
              onSubmit={(e) => void handleRestoreSubmit(e)}
              className="mt-4 rounded-2xl border border-sky-500/35 bg-[var(--bg-surface)] p-4 shadow-lg"
            >
              <div className="flex items-start justify-between gap-3">
                <div className="flex items-start gap-2.5">
                  <div className="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-xl bg-sky-500/15 text-sky-500">
                    <Database className="h-4 w-4" />
                  </div>
                  <div>
                    <h2 className="text-xs font-semibold text-[var(--text-primary)]">
                      Restore Existing Database, Workspace Folder, or Backup ZIP
                    </h2>
                    <p className="mt-0.5 text-[11px] leading-relaxed text-[var(--text-muted)]">
                      Paste or drop the path to an existing{" "}
                      <span className="font-mono-num text-[var(--text-secondary)]">
                        workspace.db
                      </span>
                      , legacy{" "}
                      <span className="font-mono-num text-[var(--text-secondary)]">
                        admnz_ssm.db
                      </span>
                      , workspace folder, or a{" "}
                      <span className="font-mono-num text-[var(--text-secondary)]">
                        .zip
                      </span>{" "}
                      backup created by Uninstall.exe.
                    </p>
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => setRestoreOpen(false)}
                  aria-label="Close restore panel"
                  className="rounded-lg p-1 text-[var(--text-muted)] hover:bg-[var(--bg-surface-elevated)] hover:text-[var(--text-primary)]"
                >
                  <X className="h-4 w-4" />
                </button>
              </div>

              <div
                className="mt-3 flex flex-col gap-2 sm:flex-row"
                onDragOver={(e) => e.preventDefault()}
                onDrop={(e) => {
                  e.preventDefault();
                  const droppedFile = e.dataTransfer.files?.[0] as
                    | (File & { path?: string })
                    | undefined;
                  if (droppedFile?.path) {
                    setRestorePath(droppedFile.path);
                  } else if (droppedFile?.name) {
                    setRestorePath(droppedFile.name);
                  }
                }}
              >
                <input
                  type="text"
                  value={restorePath}
                  onChange={(e) => {
                    setRestorePath(e.target.value);
                    setRestoreError(null);
                  }}
                  placeholder="e.g. C:\Users\You\Desktop\FerroDesk_Backup.zip or ...\workspace.db"
                  className={`${inputClass} font-mono-num flex-1 text-xs`}
                />
                <button
                  type="submit"
                  disabled={restoreBusy}
                  className="inline-flex shrink-0 items-center justify-center gap-1.5 rounded-xl bg-sky-600 px-4 py-2.5 text-xs font-semibold text-white transition-colors hover:bg-sky-500 disabled:opacity-50"
                >
                  {restoreBusy ? (
                    <Loader2 className="h-3.5 w-3.5 animate-spin" />
                  ) : (
                    <ArchiveRestore className="h-3.5 w-3.5" />
                  )}
                  {restoreBusy ? "Restoring..." : "Restore Now"}
                </button>
              </div>

              {restoreError && (
                <p className="mt-2 flex items-center gap-1.5 text-xs text-rose-500">
                  <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
                  {restoreError}
                </p>
              )}
              {restoreSuccess && (
                <p className="mt-2 flex items-center gap-1.5 text-xs text-emerald-600 dark:text-emerald-400">
                  <CheckCircle2 className="h-3.5 w-3.5 shrink-0" />
                  {restoreSuccess}
                </p>
              )}
            </form>
          )}
        </header>

        {/* Scrollable Step Body */}
        <div className="scroll-region-y flex-1 p-6">
          {stepError && (
            <div className="mb-4 flex items-center gap-2 rounded-xl border border-rose-500/35 bg-rose-500/10 px-4 py-3 text-xs font-medium text-rose-600 dark:text-rose-300">
              <AlertTriangle className="h-4 w-4 shrink-0" />
              <span>{stepError}</span>
            </div>
          )}

          {/* ================= STEP 1: COMPANY IDENTITY & LOGO ================= */}
          {step === 1 && (
            <div className="grid grid-cols-1 gap-6 lg:grid-cols-3">
              {/* Left 2 Columns: Core Company Identity */}
              <div className="space-y-4 lg:col-span-2">
                <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
                  <div className="sm:col-span-2">
                    <label htmlFor="onb-company-name" className={labelClass}>
                      Company / Business Name{" "}
                      <span className="text-rose-500">*</span>
                    </label>
                    <input
                      id="onb-company-name"
                      type="text"
                      value={companyName}
                      onChange={(e) => handleCompanyNameChange(e.target.value)}
                      placeholder="e.g. Acme Tech Sdn Bhd"
                      className={inputClass}
                      autoFocus
                    />
                  </div>

                  <div>
                    <label htmlFor="onb-doc-prefix" className={labelClass}>
                      Doc Prefix (2–8 chars)
                    </label>
                    <input
                      id="onb-doc-prefix"
                      type="text"
                      value={docPrefix}
                      onChange={(e) => {
                        setPrefixManuallyEdited(true);
                        setDocPrefix(sanitizeDocPrefix(e.target.value));
                      }}
                      placeholder="COMP"
                      maxLength={8}
                      className={`${inputClass} font-mono-num uppercase`}
                    />
                  </div>
                </div>

                {/* Live Document Prefix Preview Badge */}
                <div className="flex flex-wrap items-center gap-2 rounded-xl border border-sky-500/25 bg-sky-500/8 px-3.5 py-2 text-xs">
                  <Sparkles className="h-3.5 w-3.5 shrink-0 text-sky-500" />
                  <span className="text-[var(--text-secondary)]">
                    Live numbering preview:
                  </span>
                  <span className="font-mono-num rounded-md bg-[var(--bg-surface)] px-2 py-0.5 text-[11px] font-semibold text-sky-700 ring-1 ring-sky-500/25 dark:text-sky-300">
                    QT-{effectivePrefix}-0001 / INV-{effectivePrefix}-0001
                  </span>
                </div>

                <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
                  <div>
                    <label htmlFor="onb-ssm-reg" className={labelClass}>
                      Business / SSM Reg No.
                    </label>
                    <input
                      id="onb-ssm-reg"
                      type="text"
                      value={ssmRegNo}
                      onChange={(e) => setSsmRegNo(e.target.value)}
                      placeholder="202501012345 (1234567-A)"
                      className={inputClass}
                    />
                  </div>
                  <div>
                    <label htmlFor="onb-phone" className={labelClass}>
                      Phone
                    </label>
                    <input
                      id="onb-phone"
                      type="tel"
                      value={phone}
                      onChange={(e) => setPhone(e.target.value)}
                      placeholder="012-345 6789"
                      className={inputClass}
                    />
                  </div>
                  <div>
                    <label htmlFor="onb-email" className={labelClass}>
                      Email
                    </label>
                    <input
                      id="onb-email"
                      type="email"
                      value={email}
                      onChange={(e) => setEmail(e.target.value)}
                      placeholder="admin@company.com"
                      className={inputClass}
                    />
                  </div>
                </div>

                <div className="space-y-3">
                  <label className={labelClass}>Registered Business Address</label>
                  <input
                    type="text"
                    value={addressLine1}
                    onChange={(e) => setAddressLine1(e.target.value)}
                    placeholder="Address Line 1 (Unit, Building, Street)"
                    className={inputClass}
                  />
                  <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                    <input
                      type="text"
                      value={addressLine2}
                      onChange={(e) => setAddressLine2(e.target.value)}
                      placeholder="Address Line 2 (District / Area)"
                      className={inputClass}
                    />
                    <input
                      type="text"
                      value={addressLine3}
                      onChange={(e) => setAddressLine3(e.target.value)}
                      placeholder="Address Line 3 (Postcode, City, State)"
                      className={inputClass}
                    />
                  </div>
                </div>

                <div>
                  <label htmlFor="onb-corr-addr" className={labelClass}>
                    Correspondence Address{" "}
                    <span className="text-[var(--text-muted)]">(Optional)</span>
                  </label>
                  <input
                    id="onb-corr-addr"
                    type="text"
                    value={correspondenceAddress}
                    onChange={(e) => setCorrespondenceAddress(e.target.value)}
                    placeholder="Leave blank if same as registered address"
                    className={inputClass}
                  />
                </div>
              </div>

              {/* Right Column: Smart Dual-Logo Uploader (Auto Aspect-Ratio + Instant Template Sync) */}
              <div className="surface-card flex flex-col justify-between rounded-2xl p-4">
                <div>
                  <div className="flex items-center justify-between gap-2">
                    <h2 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
                      Company Logos
                    </h2>
                    <span className="rounded-full bg-sky-500/12 px-2 py-0.5 text-[10px] font-semibold text-sky-600 dark:text-sky-300">
                      {hasAnyLogo ? "Smart Fit Active" : "Empty by Default"}
                    </span>
                  </div>
                  <p className="mt-1 text-[11px] leading-relaxed text-[var(--text-muted)]">
                    Upload 1 logo (fits all) or BOTH Landscape + 1:1 Square for automatic best-fit per template. PNG, JPG, WebP, SVG.
                  </p>

                  {/* Auto-Detect Quick Drop Zone */}
                  <div
                    onDragOver={(e) => {
                      e.preventDefault();
                      setLogoDraggingZone("auto");
                    }}
                    onDragLeave={() => setLogoDraggingZone(null)}
                    onDrop={(e) => {
                      e.preventDefault();
                      setLogoDraggingZone(null);
                      void handleLogoFile(e.dataTransfer.files?.[0], "auto");
                    }}
                    onClick={() => !logoBusy && autoFileInputRef.current?.click()}
                    className={`mt-3 flex cursor-pointer items-center justify-center gap-2 rounded-xl border border-dashed px-3 py-2 text-center transition-colors ${
                      logoDraggingZone === "auto"
                        ? "border-sky-500 bg-sky-500/12"
                        : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/55 hover:border-sky-500/50"
                    }`}
                  >
                    {logoBusy ? (
                      <>
                        <Loader2 className="h-4 w-4 animate-spin text-sky-500" />
                        <span className="text-[11px] font-medium text-[var(--text-secondary)]">
                          Syncing logo &amp; templates...
                        </span>
                      </>
                    ) : (
                      <>
                        <ImagePlus className="h-4 w-4 text-sky-500" />
                        <span className="text-[11px] font-medium text-[var(--text-secondary)]">
                          Quick Drop or Click (Auto-Detects Ratio)
                        </span>
                      </>
                    )}
                  </div>

                  {/* Dual Slots: Landscape (> 1.15:1) & Square / Portrait (<= 1.15:1) */}
                  <div className="mt-3 space-y-2.5">
                    {/* Slot 1: Landscape Logo */}
                    <div
                      onDragOver={(e) => {
                        e.preventDefault();
                        setLogoDraggingZone("landscape");
                      }}
                      onDragLeave={() => setLogoDraggingZone(null)}
                      onDrop={(e) => {
                        e.preventDefault();
                        setLogoDraggingZone(null);
                        void handleLogoFile(e.dataTransfer.files?.[0], "landscape");
                      }}
                      className={`rounded-xl border p-2.5 transition-colors ${
                        logoDraggingZone === "landscape"
                          ? "border-sky-500 bg-sky-500/10"
                          : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/45"
                      }`}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-[11px] font-semibold text-[var(--text-primary)]">
                          Landscape (&gt; 1.15:1)
                        </span>
                        {landscapeSlot ? (
                          <span className="font-mono-num rounded bg-emerald-500/15 px-1.5 py-0.5 text-[10px] font-semibold text-emerald-600 dark:text-emerald-300">
                            {landscapeSlot.width}×{landscapeSlot.height} • {landscapeSlot.aspect_ratio.toFixed(2)}:1
                          </span>
                        ) : (
                          <span className="text-[10px] text-[var(--text-muted)]">Wide headers</span>
                        )}
                      </div>

                      <div className="mt-2 flex items-center gap-2.5">
                        <div className="flex h-12 w-24 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-[var(--border-subtle)] bg-slate-950/90 p-1">
                          {landscapeSlot ? (
                            <img
                              src={landscapeSlot.data_url}
                              alt="Landscape company logo"
                              className="max-h-full max-w-full object-contain"
                            />
                          ) : (
                            <span className="text-[9px] text-slate-400">Empty</span>
                          )}
                        </div>
                        <div className="flex flex-1 items-center justify-end gap-1.5">
                          <button
                            type="button"
                            disabled={logoBusy}
                            onClick={() => landscapeFileInputRef.current?.click()}
                            className="inline-flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1 text-[11px] font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-surface-elevated)] disabled:opacity-50"
                          >
                            <Upload className="h-3 w-3" />
                            {landscapeSlot ? "Replace" : "Upload"}
                          </button>
                          {landscapeSlot && (
                            <button
                              type="button"
                              disabled={logoBusy}
                              onClick={() => void handleRemoveLogoClick("landscape")}
                              aria-label="Remove landscape logo"
                              className="rounded-lg border border-rose-500/30 bg-rose-500/10 p-1 text-rose-500 hover:bg-rose-500/20 disabled:opacity-50"
                            >
                              <Trash2 className="h-3 w-3" />
                            </button>
                          )}
                        </div>
                      </div>
                    </div>

                    {/* Slot 2: Square / Portrait Logo */}
                    <div
                      onDragOver={(e) => {
                        e.preventDefault();
                        setLogoDraggingZone("portrait");
                      }}
                      onDragLeave={() => setLogoDraggingZone(null)}
                      onDrop={(e) => {
                        e.preventDefault();
                        setLogoDraggingZone(null);
                        void handleLogoFile(e.dataTransfer.files?.[0], "portrait");
                      }}
                      className={`rounded-xl border p-2.5 transition-colors ${
                        logoDraggingZone === "portrait"
                          ? "border-sky-500 bg-sky-500/10"
                          : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/45"
                      }`}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-[11px] font-semibold text-[var(--text-primary)]">
                          Square / Portrait (≤ 1.15:1)
                        </span>
                        {portraitSlot ? (
                          <span className="font-mono-num rounded bg-emerald-500/15 px-1.5 py-0.5 text-[10px] font-semibold text-emerald-600 dark:text-emerald-300">
                            {portraitSlot.width}×{portraitSlot.height} • {portraitSlot.aspect_ratio.toFixed(2)}:1
                          </span>
                        ) : (
                          <span className="text-[10px] text-[var(--text-muted)]">1:1 &amp; compact boxes</span>
                        )}
                      </div>

                      <div className="mt-2 flex items-center gap-2.5">
                        <div className="flex h-12 w-12 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-[var(--border-subtle)] bg-slate-950/90 p-1">
                          {portraitSlot ? (
                            <img
                              src={portraitSlot.data_url}
                              alt="Square or portrait company logo"
                              className="max-h-full max-w-full object-contain"
                            />
                          ) : (
                            <span className="text-[9px] text-slate-400">1:1</span>
                          )}
                        </div>
                        <div className="flex flex-1 items-center justify-end gap-1.5">
                          <button
                            type="button"
                            disabled={logoBusy}
                            onClick={() => portraitFileInputRef.current?.click()}
                            className="inline-flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1 text-[11px] font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-surface-elevated)] disabled:opacity-50"
                          >
                            <Upload className="h-3 w-3" />
                            {portraitSlot ? "Replace" : "Upload"}
                          </button>
                          {portraitSlot && (
                            <button
                              type="button"
                              disabled={logoBusy}
                              onClick={() => void handleRemoveLogoClick("portrait")}
                              aria-label="Remove square or portrait logo"
                              className="rounded-lg border border-rose-500/30 bg-rose-500/10 p-1 text-rose-500 hover:bg-rose-500/20 disabled:opacity-50"
                            >
                              <Trash2 className="h-3 w-3" />
                            </button>
                          )}
                        </div>
                      </div>
                    </div>
                  </div>

                  {/* Hidden file inputs (PNG, JPG, WebP, SVG) */}
                  <input
                    ref={autoFileInputRef}
                    type="file"
                    accept="image/png,image/jpeg,image/webp,image/svg+xml,.svg"
                    className="hidden"
                    onChange={(e) => void handleLogoFile(e.target.files?.[0], "auto")}
                  />
                  <input
                    ref={landscapeFileInputRef}
                    type="file"
                    accept="image/png,image/jpeg,image/webp,image/svg+xml,.svg"
                    className="hidden"
                    onChange={(e) => void handleLogoFile(e.target.files?.[0], "landscape")}
                  />
                  <input
                    ref={portraitFileInputRef}
                    type="file"
                    accept="image/png,image/jpeg,image/webp,image/svg+xml,.svg"
                    className="hidden"
                    onChange={(e) => void handleLogoFile(e.target.files?.[0], "portrait")}
                  />

                  {logoSyncBanner && (
                    <div className="mt-2.5 flex items-start gap-1.5 rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-2.5 py-1.5 text-[10px] leading-snug text-emerald-700 dark:text-emerald-300">
                      <CheckCircle2 className="mt-0.5 h-3 w-3 shrink-0" />
                      <span>{logoSyncBanner}</span>
                    </div>
                  )}

                  {logoError && (
                    <p className="mt-2 text-[11px] font-medium text-rose-500">
                      {logoError}
                    </p>
                  )}
                </div>

                <div className="mt-3">
                  <button
                    type="button"
                    disabled={logoBusy || !hasAnyLogo}
                    onClick={() => void handleRemoveLogoClick("all")}
                    className={`inline-flex w-full items-center justify-center gap-1.5 rounded-xl border px-3 py-2 text-xs font-semibold transition-colors ${
                      hasAnyLogo
                        ? "border-rose-500/30 bg-rose-500/10 text-rose-600 hover:bg-rose-500/20 dark:text-rose-300"
                        : "border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/50 text-[var(--text-muted)]"
                    }`}
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                    {hasAnyLogo ? "Clear All Logos" : "No Logos (Kept Empty)"}
                  </button>
                </div>
              </div>
            </div>
          )}

          {/* ================= STEP 2: LHDN, BANKING & SIGNATORY ================= */}
          {step === 2 && (
            <div className="space-y-5">
              <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-sky-500/25 bg-sky-500/8 px-4 py-3">
                <div className="flex items-center gap-2.5">
                  <Landmark className="h-4 w-4 shrink-0 text-sky-500" />
                  <p className="text-xs text-[var(--text-secondary)]">
                    Used to auto-fill invoices, quotations, and Malaysia LHDN
                    tax compliance checklists. Every field on this page is
                    optional and editable later in Settings.
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => {
                    setStepError(null);
                    setStep(3);
                  }}
                  className="inline-flex shrink-0 items-center gap-1.5 rounded-xl border border-sky-500/35 bg-[var(--bg-surface)] px-3.5 py-2 text-xs font-semibold text-sky-700 transition-colors hover:bg-sky-500/10 dark:text-sky-300"
                >
                  <SkipForward className="h-3.5 w-3.5" />
                  Skip optional fields &rarr;
                </button>
              </div>

              {/* LHDN & Tax */}
              <div className="surface-card space-y-4 rounded-2xl p-5">
                <h2 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
                  Malaysia LHDN &amp; SST Details
                </h2>

                <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                  <div>
                    <label htmlFor="onb-tin" className={labelClass}>
                      LHDN TIN (Tax Identification No.)
                    </label>
                    <input
                      id="onb-tin"
                      type="text"
                      value={lhdnTin}
                      onChange={(e) => setLhdnTin(e.target.value)}
                      placeholder="e.g. C2000000000 or IG12345678900"
                      className={`${inputClass} font-mono-num`}
                    />
                  </div>
                  <div>
                    <label htmlFor="onb-msic" className={labelClass}>
                      MSIC Code
                    </label>
                    <input
                      id="onb-msic"
                      type="text"
                      value={msicCode}
                      onChange={(e) => setMsicCode(e.target.value)}
                      placeholder="62099"
                      className={`${inputClass} font-mono-num`}
                    />
                  </div>
                </div>

                <div className="flex flex-wrap items-center justify-between gap-4 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/60 px-4 py-3">
                  <div>
                    <p className="text-xs font-semibold text-[var(--text-primary)]">
                      SST Registered Business
                    </p>
                    <p className="text-[11px] text-[var(--text-muted)]">
                      Enable if your business is registered for Sales &amp;
                      Service Tax (Royal Malaysian Customs).
                    </p>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={sstRegistered}
                    onClick={() => setSstRegistered((prev) => !prev)}
                    className={`relative inline-flex h-6 w-11 shrink-0 cursor-pointer items-center rounded-full transition-colors ${
                      sstRegistered
                        ? "bg-sky-500"
                        : "bg-slate-400/40 dark:bg-slate-600"
                    }`}
                  >
                    <span
                      className={`inline-block h-4 w-4 transform rounded-full bg-white shadow-sm transition-transform ${
                        sstRegistered ? "translate-x-6" : "translate-x-1"
                      }`}
                    />
                  </button>
                </div>

                {sstRegistered && (
                  <div>
                    <label htmlFor="onb-sst-no" className={labelClass}>
                      SST Registration No.
                    </label>
                    <input
                      id="onb-sst-no"
                      type="text"
                      value={sstRegNo}
                      onChange={(e) => setSstRegNo(e.target.value)}
                      placeholder="e.g. W10-2501-32000000"
                      className={`${inputClass} font-mono-num`}
                    />
                  </div>
                )}
              </div>

              {/* Banking & Signatory */}
              <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
                <div className="surface-card space-y-3.5 rounded-2xl p-5">
                  <div className="flex items-center justify-between">
                    <h2 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
                      Bank Settlement Account
                    </h2>
                    {companyName.trim() && !bankAccountName.trim() && (
                      <button
                        type="button"
                        onClick={() => setBankAccountName(companyName.trim())}
                        className="text-[11px] font-medium text-sky-600 hover:underline dark:text-sky-400"
                      >
                        Use Company Name
                      </button>
                    )}
                  </div>
                  <div>
                    <label htmlFor="onb-bank-name" className={labelClass}>
                      Bank Name
                    </label>
                    <input
                      id="onb-bank-name"
                      type="text"
                      value={bankName}
                      onChange={(e) => setBankName(e.target.value)}
                      placeholder="e.g. Maybank / CIMB / Public Bank"
                      className={inputClass}
                    />
                  </div>
                  <div>
                    <label htmlFor="onb-bank-acc" className={labelClass}>
                      Bank Account No.
                    </label>
                    <input
                      id="onb-bank-acc"
                      type="text"
                      value={bankAccountNo}
                      onChange={(e) => setBankAccountNo(e.target.value)}
                      placeholder="e.g. 512345678901"
                      className={`${inputClass} font-mono-num`}
                    />
                  </div>
                  <div>
                    <label htmlFor="onb-bank-holder" className={labelClass}>
                      Bank Account Holder Name
                    </label>
                    <input
                      id="onb-bank-holder"
                      type="text"
                      value={bankAccountName}
                      onChange={(e) => setBankAccountName(e.target.value)}
                      placeholder="Account holder name on bank statement"
                      className={inputClass}
                    />
                  </div>
                </div>

                <div className="surface-card space-y-3.5 rounded-2xl p-5">
                  <h2 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
                    Authorized Signatory
                  </h2>
                  <div>
                    <label htmlFor="onb-sig-name" className={labelClass}>
                      Signatory Name
                    </label>
                    <input
                      id="onb-sig-name"
                      type="text"
                      value={signatoryName}
                      onChange={(e) => setSignatoryName(e.target.value)}
                      placeholder="e.g. Alex Tan"
                      className={inputClass}
                    />
                  </div>
                  <div>
                    <label htmlFor="onb-sig-title" className={labelClass}>
                      Signatory Title / Designation
                    </label>
                    <input
                      id="onb-sig-title"
                      type="text"
                      value={signatoryTitle}
                      onChange={(e) => setSignatoryTitle(e.target.value)}
                      placeholder="e.g. Managing Director / Proprietor"
                      className={inputClass}
                    />
                  </div>
                </div>
              </div>
            </div>
          )}

          {/* ================= STEP 3: WORKSPACE, TEMPLATES & HARDWARE AI ================= */}
          {step === 3 && (
            <div className="space-y-5">
              {/* Workspace & Templates Path */}
              <div className="surface-card space-y-3 rounded-2xl p-5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2">
                    <FolderOpen className="h-4 w-4 text-sky-500" />
                    <h2 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
                      Workspace &amp; Excel Templates Directory
                    </h2>
                  </div>
                  <span
                    className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[10px] font-semibold ${
                      resolvedTemplatesDir
                        ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300"
                        : "border-amber-500/30 bg-amber-500/10 text-amber-700 dark:text-amber-300"
                    }`}
                  >
                    <FileSpreadsheet className="h-3 w-3" />
                    {resolvedTemplatesDir
                      ? "Templates Directory Linked"
                      : "Templates Ready on Sync"}
                  </span>
                </div>
                <p className="text-[11px] text-[var(--text-muted)]">
                  Configured via Setup.exe or local runtime. All SQLite records,
                  blank templates, and generated filings remain strictly on your
                  computer.
                </p>

                <div className="flex flex-col gap-2 sm:flex-row">
                  <input
                    type="text"
                    value={workspaceInput}
                    onChange={(e) => {
                      setWorkspaceInput(e.target.value);
                      setWorkspaceMessage(null);
                    }}
                    placeholder="C:\Program Files\FerroDesk\Workspace"
                    className={`${inputClass} font-mono-num flex-1 text-xs`}
                  />
                  {onPickFolder && (
                    <button
                      type="button"
                      disabled={workspaceBusy}
                      onClick={() => void handlePickWorkspaceFolder()}
                      className="inline-flex shrink-0 items-center justify-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3.5 py-2.5 text-xs font-semibold text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-surface-elevated)] hover:text-[var(--text-primary)] disabled:opacity-50"
                    >
                      <FolderOpen className="h-3.5 w-3.5" />
                      Browse
                    </button>
                  )}
                  {onChangeWorkspaceRoot && (
                    <button
                      type="button"
                      disabled={workspaceBusy}
                      onClick={() => void handleApplyWorkspacePath()}
                      className="inline-flex shrink-0 items-center justify-center gap-1.5 rounded-xl border border-sky-500/35 bg-sky-500/12 px-4 py-2.5 text-xs font-semibold text-sky-700 transition-colors hover:bg-sky-500/20 disabled:opacity-50 dark:text-sky-300"
                    >
                      {workspaceBusy ? (
                        <Loader2 className="h-3.5 w-3.5 animate-spin" />
                      ) : (
                        <Check className="h-3.5 w-3.5" />
                      )}
                      Apply Path
                    </button>
                  )}
                </div>

                {resolvedTemplatesDir && (
                  <p className="font-mono-num truncate text-[11px] text-[var(--text-muted)]">
                    Templates folder: {resolvedTemplatesDir}
                  </p>
                )}

                {workspaceMessage && (
                  <p
                    className={`flex items-center gap-1.5 text-xs ${
                      workspaceMessage.type === "ok"
                        ? "text-emerald-600 dark:text-emerald-400"
                        : "text-rose-500"
                    }`}
                  >
                    {workspaceMessage.type === "ok" ? (
                      <CheckCircle2 className="h-3.5 w-3.5 shrink-0" />
                    ) : (
                      <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
                    )}
                    {workspaceMessage.text}
                  </p>
                )}
              </div>

              {/* AI Readiness (Clean Mode) vs Live Hardware Compatibility Card (Dev Mode) */}
              {!testingMode ? (
                <>
                  <div className="surface-card space-y-3 rounded-2xl p-5">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex flex-wrap items-center gap-2">
                        <Sparkles className="h-4 w-4 text-emerald-500" />
                        <h2 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
                          AI Readiness Check
                        </h2>
                        <span
                          className={`rounded-full border px-2.5 py-0.5 text-[10px] font-semibold ${
                            supportsLocalAi
                              ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-700 dark:text-emerald-300"
                              : "border-indigo-500/30 bg-indigo-500/10 text-indigo-700 dark:text-indigo-300"
                          }`}
                        >
                          {supportsLocalAi ? "Local AI Ready" : "Cloud AI Mode"}
                        </span>
                      </div>

                      {onRescanHardware && (
                        <button
                          type="button"
                          disabled={hwScanning}
                          onClick={() => void handleRescanHardwareClick()}
                          className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-1.5 text-xs font-semibold text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-surface-elevated)] hover:text-[var(--text-primary)] disabled:opacity-50"
                        >
                          <RefreshCw
                            className={`h-3.5 w-3.5 ${
                              hwScanning && !reducedMotion ? "animate-spin" : ""
                            }`}
                          />
                          {hwScanning ? "Checking..." : "Re-Scan"}
                        </button>
                      )}
                    </div>

                    {hwError && (
                      <p className="text-xs text-rose-500">{hwError}</p>
                    )}

                    <p className="text-xs leading-relaxed text-[var(--text-secondary)]">
                      {supportsLocalAi
                        ? "This computer supports private, offline AI models with zero monthly cloud fees. You can also connect a Cloud AI token anytime in Settings."
                        : "Cloud AI mode is recommended for this computer. Connect a Google Gemini, OpenAI, or OpenRouter API token in Settings whenever you are ready."}
                    </p>
                  </div>

                  {/* Clean Mode AI Preference Cards */}
                  <div className="space-y-3">
                    <div className="flex items-center justify-between">
                      <h2 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
                        Preferred AI Mode
                      </h2>
                      <span className="text-[11px] text-[var(--text-muted)]">
                        Switchable anytime in Settings
                      </span>
                    </div>

                    <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                      <button
                        type="button"
                        disabled={!supportsLocalAi}
                        onClick={() => {
                          setFrameworkManuallyPicked(true);
                          setSelectedFramework(recommendedLocalFramework);
                        }}
                        className={`flex items-start gap-3 rounded-2xl border p-4 text-left transition-all disabled:opacity-55 ${
                          selectedFramework !== "CLOUD_ONLY"
                            ? "border-sky-500 bg-sky-500/10 ring-1 ring-sky-500/40"
                            : "border-[var(--border-subtle)] bg-[var(--bg-surface)]/80 hover:border-sky-500/40 hover:bg-[var(--bg-surface-elevated)]/70"
                        }`}
                      >
                        <div className="mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--bg-surface-elevated)] text-emerald-500">
                          <Sparkles className="h-4 w-4" />
                        </div>
                        <div className="min-w-0 flex-1">
                          <div className="flex flex-wrap items-center gap-1.5">
                            <span className="text-xs font-semibold text-[var(--text-primary)]">
                              Private Local AI
                            </span>
                            <span
                              className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                                supportsLocalAi
                                  ? "bg-emerald-500/15 text-emerald-700 dark:text-emerald-300"
                                  : "bg-rose-500/15 text-rose-500"
                              }`}
                            >
                              {supportsLocalAi ? "Recommended" : "Not supported"}
                            </span>
                          </div>
                          <p className="mt-0.5 text-[11px] font-medium text-[var(--text-secondary)]">
                            Private on-device business assistant
                          </p>
                          <p className="mt-1 text-[10px] leading-snug text-[var(--text-muted)]">
                            Runs directly on this computer so your business data stays private and offline.
                          </p>
                        </div>
                        <span
                          className={`mt-1 flex h-4 w-4 shrink-0 items-center justify-center rounded-full border ${
                            selectedFramework !== "CLOUD_ONLY"
                              ? "border-sky-500 bg-sky-500 text-white"
                              : "border-[var(--border-subtle)]"
                          }`}
                        >
                          {selectedFramework !== "CLOUD_ONLY" && (
                            <Check className="h-2.5 w-2.5" />
                          )}
                        </span>
                      </button>

                      <button
                        type="button"
                        onClick={() => {
                          setFrameworkManuallyPicked(true);
                          setSelectedFramework("CLOUD_ONLY");
                        }}
                        className={`flex items-start gap-3 rounded-2xl border p-4 text-left transition-all ${
                          selectedFramework === "CLOUD_ONLY"
                            ? "border-sky-500 bg-sky-500/10 ring-1 ring-sky-500/40"
                            : "border-[var(--border-subtle)] bg-[var(--bg-surface)]/80 hover:border-sky-500/40 hover:bg-[var(--bg-surface-elevated)]/70"
                        }`}
                      >
                        <div className="mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--bg-surface-elevated)] text-indigo-500">
                          <Cloud className="h-4 w-4" />
                        </div>
                        <div className="min-w-0 flex-1">
                          <div className="flex flex-wrap items-center gap-1.5">
                            <span className="text-xs font-semibold text-[var(--text-primary)]">
                              Cloud AI Only
                            </span>
                            {!supportsLocalAi && (
                              <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-[10px] font-semibold text-emerald-700 dark:text-emerald-300">
                                Recommended
                              </span>
                            )}
                          </div>
                          <p className="mt-0.5 text-[11px] font-medium text-[var(--text-secondary)]">
                            Online AI via your own API token
                          </p>
                          <p className="mt-1 text-[10px] leading-snug text-[var(--text-muted)]">
                            Lightweight mode that connects to Google Gemini, OpenAI, or OpenRouter.
                          </p>
                        </div>
                        <span
                          className={`mt-1 flex h-4 w-4 shrink-0 items-center justify-center rounded-full border ${
                            selectedFramework === "CLOUD_ONLY"
                              ? "border-sky-500 bg-sky-500 text-white"
                              : "border-[var(--border-subtle)]"
                          }`}
                        >
                          {selectedFramework === "CLOUD_ONLY" && (
                            <Check className="h-2.5 w-2.5" />
                          )}
                        </span>
                      </button>
                    </div>

                    <div className="flex items-start gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/60 px-3.5 py-2.5 text-[11px] text-[var(--text-secondary)]">
                      <Info className="mt-0.5 h-3.5 w-3.5 shrink-0 text-sky-500" />
                      <span>
                        FerroDesk v{displayVersion} automatically optimizes AI settings for your computer. You can adjust models or connect a Cloud API token anytime in Settings.
                      </span>
                    </div>
                  </div>
                </>
              ) : (
                <>
                  {/* Live Hardware Compatibility Card (Dev Mode) */}
                  <div className="surface-card space-y-4 rounded-2xl p-5">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex items-center gap-2">
                        <Cpu className="h-4 w-4 text-emerald-500" />
                        <h2 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
                          Hardware Compatibility Check
                        </h2>
                        {activeHardware?.recommended_model_tier && (
                          <span className="font-mono-num rounded-full border border-emerald-500/30 bg-emerald-500/10 px-2.5 py-0.5 text-[10px] font-semibold text-emerald-700 dark:text-emerald-300">
                            Recommended Tier: {activeHardware.recommended_model_tier}
                          </span>
                        )}
                      </div>

                      {onRescanHardware && (
                        <button
                          type="button"
                          disabled={hwScanning}
                          onClick={() => void handleRescanHardwareClick()}
                          className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-1.5 text-xs font-semibold text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-surface-elevated)] hover:text-[var(--text-primary)] disabled:opacity-50"
                        >
                          <RefreshCw
                            className={`h-3.5 w-3.5 ${
                              hwScanning && !reducedMotion ? "animate-spin" : ""
                            }`}
                          />
                          {hwScanning ? "Scanning..." : "Re-Scan Hardware"}
                        </button>
                      )}
                    </div>

                    {hwError && (
                      <p className="text-xs text-rose-500">{hwError}</p>
                    )}

                    {activeHardware ? (
                      <div className="space-y-3">
                        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
                          <div className="rounded-xl bg-[var(--bg-surface-elevated)]/80 p-3">
                            <p className="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                              Processor (CPU)
                            </p>
                            <p
                              className="mt-1 truncate text-xs font-semibold text-[var(--text-primary)]"
                              title={activeHardware.cpu_name}
                            >
                              {activeHardware.cpu_name || "Unknown CPU"}
                            </p>
                            <p className="font-mono-num mt-0.5 text-[11px] text-[var(--text-muted)]">
                              {activeHardware.cpu_cores} Cores •{" "}
                              {activeHardware.cpu_vendor || "x64"}
                            </p>
                          </div>

                          <div className="rounded-xl bg-[var(--bg-surface-elevated)]/80 p-3">
                            <p className="flex items-center gap-1 text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                              <MemoryStick className="h-3 w-3" />
                              Memory (RAM)
                            </p>
                            <p className="font-mono-num mt-1 text-xs font-semibold text-[var(--text-primary)]">
                              {activeHardware.ram_gb.toFixed(1)} GB
                            </p>
                            <p
                              className="mt-0.5 truncate text-[11px] text-[var(--text-muted)]"
                              title={activeHardware.os_version}
                            >
                              {activeHardware.os_version || "Windows"}
                            </p>
                          </div>

                          <div className="rounded-xl bg-[var(--bg-surface-elevated)]/80 p-3">
                            <p className="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                              Graphics (GPU)
                            </p>
                            {gpuInventory.primary ? (
                              <>
                                <p
                                  className="mt-1 truncate text-xs font-semibold text-[var(--text-primary)]"
                                  title={gpuInventory.primary.name}
                                >
                                  {gpuInventory.primary.name}
                                </p>
                                <p className="font-mono-num mt-0.5 text-[11px] text-[var(--text-muted)]">
                                  {formatVram(gpuInventory.primary.vram_mb)}
                                  {gpuInventory.physical.length > 1
                                    ? ` (+${gpuInventory.physical.length - 1} more)`
                                    : ""}
                                </p>
                              </>
                            ) : (
                              <p className="mt-1 text-xs text-[var(--text-muted)]">
                                Standard Display Adapter
                              </p>
                            )}
                          </div>

                          <div className="rounded-xl bg-[var(--bg-surface-elevated)]/80 p-3">
                            <p className="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                              Neural Processor (NPU)
                            </p>
                            <p className="mt-1 truncate text-xs font-semibold text-[var(--text-primary)]">
                              {npuDetected ? activeHardware.npu_name : "Not detected"}
                            </p>
                            <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
                              {npuDetected
                                ? activeHardware.npu_vendor || "Hardware NPU"
                                : "Optional for local AI"}
                            </p>
                          </div>
                        </div>

                        {/* Detected Runtimes */}
                        <div className="flex flex-wrap items-center gap-2 text-[11px]">
                          <span className="font-medium text-[var(--text-muted)]">
                            Detected Runtimes:
                          </span>
                          {activeHardware.detected_runtimes.length > 0 ? (
                            activeHardware.detected_runtimes.map((rt) => (
                              <span
                                key={rt}
                                className="font-mono-num rounded-md border border-emerald-500/25 bg-emerald-500/10 px-2 py-0.5 text-[10px] font-semibold text-emerald-700 dark:text-emerald-300"
                              >
                                {rt}
                              </span>
                            ))
                          ) : (
                            <span className="text-[var(--text-muted)]">
                              None installed yet (Cloud-Only works immediately)
                            </span>
                          )}
                        </div>
                      </div>
                    ) : (
                      <div className="flex items-center gap-2.5 rounded-xl bg-[var(--bg-surface-elevated)]/70 p-4 text-xs text-[var(--text-muted)]">
                        <Loader2
                          className={`h-4 w-4 text-sky-500 ${
                            reducedMotion ? "" : "animate-spin"
                          }`}
                        />
                        <span>
                          Hardware compatibility probe not loaded yet. Click
                          &quot;Re-Scan Hardware&quot; to inspect CPU, GPU, NPU, and
                          RAM.
                        </span>
                      </div>
                    )}
                  </div>

                  {/* AI Framework Selector Cards */}
                  <div className="space-y-3">
                    <div className="flex items-center justify-between">
                      <h2 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
                        Preferred AI Framework
                      </h2>
                      <span className="text-[11px] text-[var(--text-muted)]">
                        Switchable anytime in Settings
                      </span>
                    </div>

                    <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                      {AI_FRAMEWORKS.map((fw) => {
                        const Icon = fw.icon;
                        const isSelected = selectedFramework === fw.id;
                        const isRecommended =
                          activeHardware?.recommended_framework === fw.id;
                        return (
                          <button
                            key={fw.id}
                            type="button"
                            onClick={() => {
                              setFrameworkManuallyPicked(true);
                              setSelectedFramework(fw.id);
                            }}
                            className={`flex items-start gap-3 rounded-2xl border p-4 text-left transition-all ${
                              isSelected
                                ? "border-sky-500 bg-sky-500/10 ring-1 ring-sky-500/40"
                                : "border-[var(--border-subtle)] bg-[var(--bg-surface)]/80 hover:border-sky-500/40 hover:bg-[var(--bg-surface-elevated)]/70"
                            }`}
                          >
                            <div
                              className={`mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--bg-surface-elevated)] ${fw.accent}`}
                            >
                              <Icon className="h-4 w-4" />
                            </div>
                            <div className="min-w-0 flex-1">
                              <div className="flex flex-wrap items-center gap-1.5">
                                <span className="text-xs font-semibold text-[var(--text-primary)]">
                                  {fw.label}
                                </span>
                                {isRecommended && (
                                  <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-[10px] font-semibold text-emerald-700 dark:text-emerald-300">
                                    Auto-Recommended
                                  </span>
                                )}
                              </div>
                              <p className="mt-0.5 text-[11px] font-medium text-[var(--text-secondary)]">
                                {fw.subtitle}
                              </p>
                              <p className="mt-1 text-[10px] leading-snug text-[var(--text-muted)]">
                                {fw.hardwareHint}
                              </p>
                            </div>
                            <span
                              className={`mt-1 flex h-4 w-4 shrink-0 items-center justify-center rounded-full border ${
                                isSelected
                                  ? "border-sky-500 bg-sky-500 text-white"
                                  : "border-[var(--border-subtle)]"
                              }`}
                            >
                              {isSelected && <Check className="h-2.5 w-2.5" />}
                            </span>
                          </button>
                        );
                      })}
                    </div>

                    <div className="flex items-start gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/60 px-3.5 py-2.5 text-[11px] text-[var(--text-secondary)]">
                      <Info className="mt-0.5 h-3.5 w-3.5 shrink-0 text-sky-500" />
                      <span>
                        FerroDesk v{displayVersion} Dual-Framework Edition supports both AMD Lemonade and NVIDIA CUDA out of the box.
                      </span>
                    </div>
                  </div>
                </>
              )}
            </div>
          )}

          {/* ================= STEP 4: STARTING MODE & PREFERENCES ================= */}
          {step === 4 && (
            <div className="space-y-5">
              {/* Starting Data Mode */}
              <div className="space-y-2.5">
                <h2 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
                  Starting Ledger Mode
                </h2>
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <button
                    type="button"
                    onClick={() => setSeedDemoData(false)}
                    className={`flex items-start gap-3 rounded-2xl border p-4 text-left transition-all ${
                      !seedDemoData
                        ? "border-sky-500 bg-sky-500/10 ring-1 ring-sky-500/40"
                        : "border-[var(--border-subtle)] bg-[var(--bg-surface)]/80 hover:border-sky-500/35"
                    }`}
                  >
                    <div className="mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-emerald-500/15 text-emerald-500">
                      <ShieldCheck className="h-4 w-4" />
                    </div>
                    <div className="flex-1">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <p className="text-xs font-semibold text-[var(--text-primary)]">
                          Start Clean (Blank Ledger)
                        </p>
                        <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-[10px] font-semibold text-emerald-700 dark:text-emerald-300">
                          Recommended
                        </span>
                      </div>
                      <p className="mt-1 text-[11px] leading-relaxed text-[var(--text-muted)]">
                        Starts with zero sample invoices or contacts while
                        keeping Malaysia LHDN tax categories ready for live
                        business use.
                      </p>
                    </div>
                  </button>

                  <button
                    type="button"
                    onClick={() => setSeedDemoData(true)}
                    className={`flex items-start gap-3 rounded-2xl border p-4 text-left transition-all ${
                      seedDemoData
                        ? "border-sky-500 bg-sky-500/10 ring-1 ring-sky-500/40"
                        : "border-[var(--border-subtle)] bg-[var(--bg-surface)]/80 hover:border-sky-500/35"
                    }`}
                  >
                    <div className="mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-indigo-500/15 text-indigo-500">
                      <Sparkles className="h-4 w-4" />
                    </div>
                    <div className="flex-1">
                      <p className="text-xs font-semibold text-[var(--text-primary)]">
                        Load Neutral Demo Data
                      </p>
                      <p className="mt-1 text-[11px] leading-relaxed text-[var(--text-muted)]">
                        Adds neutral synthetic demo customers and sample filings
                        so you can explore analytics, charts, and workflows
                        right away.
                      </p>
                    </div>
                  </button>
                </div>
              </div>

              {/* Optional Custom Starting Document Numbers */}
              <div className="surface-card space-y-3.5 rounded-2xl p-5">
                <div>
                  <h2 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
                    Starting Document Numbers (Optional)
                  </h2>
                  <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
                    Default <span className="font-mono-num font-semibold">0</span>{" "}
                    starts at <span className="font-mono-num font-semibold">0001</span>{" "}
                    (or preserves existing counters when editing). Enter a
                    higher number to continue an existing sequence.
                  </p>
                </div>

                <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
                  {[
                    {
                      code: "QT",
                      label: "Quotation",
                      value: startQtNo,
                      setter: setStartQtNo,
                    },
                    {
                      code: "INV",
                      label: "Invoice",
                      value: startInvNo,
                      setter: setStartInvNo,
                    },
                    {
                      code: "LO",
                      label: "Local Order",
                      value: startLoNo,
                      setter: setStartLoNo,
                    },
                    {
                      code: "SO",
                      label: "Service Order",
                      value: startSoNo,
                      setter: setStartSoNo,
                    },
                  ].map((seq) => (
                    <div
                      key={seq.code}
                      className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)]/65 p-3"
                    >
                      <label className="block text-[11px] font-semibold text-[var(--text-secondary)]">
                        {seq.label} ({seq.code})
                      </label>
                      <input
                        type="number"
                        min={0}
                        step={1}
                        value={seq.value}
                        onChange={(e) => {
                          const parsed = parseInt(e.target.value, 10);
                          seq.setter(
                            Number.isFinite(parsed) && parsed >= 0 ? parsed : 0
                          );
                        }}
                        className="font-mono-num mt-1.5 w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-sm font-semibold text-[var(--text-primary)] focus:border-[var(--border-active)] focus:outline-none"
                      />
                      <p className="font-mono-num mt-1.5 truncate text-[10px] font-medium text-sky-600 dark:text-sky-400">
                        Next: {seq.code}-{effectivePrefix}-
                        {padDocNo(seq.value === 0 ? 1 : seq.value)}
                      </p>
                    </div>
                  ))}
                </div>
              </div>

              {/* Default Theme & Language Toggles */}
              <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                <div className="surface-card flex flex-wrap items-center justify-between gap-3 rounded-2xl p-4">
                  <div>
                    <h2 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
                      Default Theme
                    </h2>
                    <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
                      Dark or Light glass surface
                    </p>
                  </div>

                  <div className="inline-flex rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] p-1">
                    <button
                      type="button"
                      onClick={() => handleThemePick("dark")}
                      className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-semibold transition-colors ${
                        selectedTheme === "dark"
                          ? "bg-sky-600 text-white shadow-sm"
                          : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                      }`}
                    >
                      <Moon className="h-3.5 w-3.5" />
                      Dark
                    </button>
                    <button
                      type="button"
                      onClick={() => handleThemePick("light")}
                      className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-semibold transition-colors ${
                        selectedTheme === "light"
                          ? "bg-sky-600 text-white shadow-sm"
                          : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                      }`}
                    >
                      <Sun className="h-3.5 w-3.5" />
                      Light
                    </button>
                  </div>
                </div>

                <div className="surface-card flex flex-wrap items-center justify-between gap-3 rounded-2xl p-4">
                  <div>
                    <h2 className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
                      <Globe className="h-3.5 w-3.5 text-sky-500" />
                      Default Language
                    </h2>
                    <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
                      English (EN) or Bahasa Malaysia (BM)
                    </p>
                  </div>

                  <div className="inline-flex rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface-elevated)] p-1">
                    <button
                      type="button"
                      onClick={() => handleLanguagePick("EN")}
                      className={`rounded-lg px-3.5 py-1.5 text-xs font-semibold transition-colors ${
                        selectedLanguage === "EN"
                          ? "bg-sky-600 text-white shadow-sm"
                          : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                      }`}
                    >
                      EN
                    </button>
                    <button
                      type="button"
                      onClick={() => handleLanguagePick("BM")}
                      className={`rounded-lg px-3.5 py-1.5 text-xs font-semibold transition-colors ${
                        selectedLanguage === "BM"
                          ? "bg-sky-600 text-white shadow-sm"
                          : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                      }`}
                    >
                      BM
                    </button>
                  </div>
                </div>
              </div>

              {/* Compact Review Summary */}
              <div className="rounded-2xl border border-emerald-500/25 bg-emerald-500/8 px-4 py-3 text-xs text-[var(--text-secondary)]">
                <span className="font-semibold text-emerald-700 dark:text-emerald-300">
                  Ready to sync:
                </span>{" "}
                <span className="font-semibold text-[var(--text-primary)]">
                  {companyName.trim() || "Your Company"}
                </span>{" "}
                • Prefix{" "}
                <span className="font-mono-num font-semibold">
                  {effectivePrefix}
                </span>{" "}
                • AI{" "}
                <span className="font-mono-num font-semibold">
                  {selectedFramework}
                </span>{" "}
                • {selectedLanguage} •{" "}
                {seedDemoData ? "Neutral Demo Data" : "Clean Blank Ledger"}
              </div>
            </div>
          )}
        </div>

        {/* Footer Controls */}
        <footer className="flex items-center justify-between gap-3 border-t border-[var(--border-subtle)] px-6 py-4">
          <div>
            {step > 1 ? (
              <button
                type="button"
                disabled={submitting}
                onClick={() => {
                  setStepError(null);
                  setStep((s) => (s > 1 ? ((s - 1) as WizardStep) : s));
                }}
                className="inline-flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-4 py-2.5 text-xs font-semibold text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-surface-elevated)] hover:text-[var(--text-primary)] disabled:opacity-50"
              >
                <ChevronLeft className="h-4 w-4" />
                Back
              </button>
            ) : mode === "edit" && onCancel ? (
              <button
                type="button"
                disabled={submitting}
                onClick={onCancel}
                className="rounded-xl border border-[var(--border-subtle)] px-4 py-2.5 text-xs font-semibold text-[var(--text-secondary)] hover:bg-[var(--bg-surface-elevated)]"
              >
                Cancel
              </button>
            ) : (
              <span className="text-[11px] text-[var(--text-muted)]">
                100% offline • Stored locally on your device
              </span>
            )}
          </div>

          <div className="flex items-center gap-2.5">
            {step < 4 ? (
              <button
                type="button"
                onClick={validateAndNext}
                className="inline-flex items-center gap-1.5 rounded-xl bg-sky-600 px-5 py-2.5 text-xs font-semibold text-white shadow-md shadow-sky-500/20 transition-colors hover:bg-sky-500"
              >
                Continue
                <ChevronRight className="h-4 w-4" />
              </button>
            ) : (
              <button
                type="button"
                disabled={submitting}
                onClick={() => void handleFinish()}
                className="inline-flex items-center gap-2 rounded-xl bg-gradient-to-r from-sky-600 to-indigo-600 px-5 py-2.5 text-xs font-semibold text-white shadow-lg shadow-sky-500/25 transition-opacity hover:opacity-95 disabled:cursor-not-allowed disabled:opacity-60"
              >
                {submitting ? (
                  <Loader2 className="h-4 w-4 animate-spin" />
                ) : (
                  <Rocket className="h-4 w-4" />
                )}
                {submitting
                  ? "Saving & Syncing Templates..."
                  : "Complete Setup & Sync Templates"}
              </button>
            )}
          </div>
        </footer>
      </div>
    </div>
  );
};
