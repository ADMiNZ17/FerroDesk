import React, { useCallback, useEffect, useState } from "react";
import { CheckCircle2, ExternalLink, X } from "lucide-react";
import { Sidebar } from "./components/Sidebar";
import { TopBar } from "./components/TopBar";
import { JobDrawer } from "./components/JobDrawer";
import { FilingBuilderModal } from "./components/FilingBuilderModal";
import { SplashScreen } from "./components/SplashScreen";
import {
  OnboardingWizard,
  type CompanySetupSubmitPayload,
} from "./components/OnboardingWizard";
import { WhatsNewModal } from "./components/WhatsNewModal";
import { OverviewView } from "./views/OverviewView";
import { FilingsView } from "./views/FilingsView";
import { ExpenseClaimsView } from "./views/ExpenseClaimsView";
import { WarehouseView } from "./views/WarehouseView";
import { GridCraftView } from "./views/GridCraftView";
import { CashflowTccView } from "./views/CashflowTccView";
import { AssetsView } from "./views/AssetsView";
import { CustomersView } from "./views/CustomersView";
import { AnalyticsAiView } from "./views/AnalyticsAiView";
import { SettingsView } from "./views/SettingsView";
import { CityWindowScenery } from "./components/CityWindowScenery";
import {
  detectSystemHardware,
  fetchDashboardSnapshot,
  fetchWorkspaceStatus,
  getBootstrapStatus,
  getCompanyLogoDataUrl,
  getCompanyLogos,
  getCompanyProfile,
  getDocumentDetail,
  mapJobToActivityState,
  openWorkspaceFile,
  removeCompanyLogo,
  restoreExistingWorkspace,
  saveCompanySetup,
  setActiveAiFramework,
  setWorkspaceRoot,
  subscribeJobProgress,
  syncWorkspaceDatabase,
  triggerBackgroundJob,
  uploadCompanyLogo,
} from "./lib/tauri";
import {
  classifyGpus,
  getFrameworkUiProfile,
  resolveEffectiveFramework,
  type FrameworkId,
} from "./lib/hardwareUi";
import type {
  ActivityState,
  AppPreferences,
  BackgroundJobRecord,
  BootstrapStatus,
  CompanyLogoResult,
  CompanyProfile,
  DashboardSnapshot,
  DocType,
  DocumentDetail,
  DocumentSummary,
  FontSizeScale,
  JobProgressEvent,
  NavSection,
  SystemHardwareReport,
  WindowSceneryPrefs,
  WorkspaceStatus,
} from "./types/app";

const THEME_KEY = "ferrodesk_theme";
const PREFS_KEY = "ferrodesk_prefs_v1";
const LEGACY_THEME_KEY = "admnz_ssm_theme";
const LEGACY_PREFS_KEY = "admnz_ssm_prefs_v1";

const DEFAULT_WINDOW_SCENERY: WindowSceneryPrefs = {
  city: "Shah Alam",
  latitude: 3.0733,
  longitude: 101.5185,
  timeMode: "auto",
  weatherMode: "auto",
  windowTint: "cool-blue",
  curtainClosedPct: 18,
  curtainColor: "charcoal",
  officeLighting: "warm-desk",
};

const DEFAULT_PREFS: AppPreferences = {
  theme: "dark",
  fontSize: "md",
  accent: "sky",
  highContrast: false,
  reducedMotion: false,
  qosMode: "full",
  testingMode: false,
  windowScenery: DEFAULT_WINDOW_SCENERY,
};

function mergeWindowScenery(raw: unknown): WindowSceneryPrefs {
  if (!raw || typeof raw !== "object") return { ...DEFAULT_WINDOW_SCENERY };
  const p = raw as Partial<WindowSceneryPrefs>;
  const num = (v: unknown, fallback: number) =>
    typeof v === "number" && Number.isFinite(v) ? v : fallback;
  return {
    ...DEFAULT_WINDOW_SCENERY,
    ...p,
    city:
      typeof p.city === "string" && p.city.trim()
        ? p.city
        : DEFAULT_WINDOW_SCENERY.city,
    latitude: num(p.latitude, DEFAULT_WINDOW_SCENERY.latitude),
    longitude: num(p.longitude, DEFAULT_WINDOW_SCENERY.longitude),
    curtainClosedPct: Math.min(
      100,
      Math.max(0, num(p.curtainClosedPct, DEFAULT_WINDOW_SCENERY.curtainClosedPct))
    ),
  };
}

const FONT_SIZE_PX: Record<FontSizeScale, string> = {
  sm: "14.4px",
  md: "16px",
  lg: "17.92px",
  xl: "20px",
};

function loadInitialPreferences(): AppPreferences {
  try {
    const raw =
      window.localStorage.getItem(PREFS_KEY) ??
      window.localStorage.getItem(LEGACY_PREFS_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<AppPreferences>;
      return {
        ...DEFAULT_PREFS,
        ...parsed,
        theme: parsed.theme === "light" ? "light" : "dark",
        windowScenery: mergeWindowScenery(parsed.windowScenery),
      };
    }
  } catch {
    // Fallback to legacy theme key
  }
  const legacyTheme =
    window.localStorage.getItem(THEME_KEY) ??
    window.localStorage.getItem(LEGACY_THEME_KEY);
  return {
    ...DEFAULT_PREFS,
    theme: legacyTheme === "light" ? "light" : "dark",
  };
}

interface ToastState {
  message: string;
  isError?: boolean;
  openPath?: string;
}

export const App: React.FC = () => {
  const [prefs, setPrefs] = useState<AppPreferences>(loadInitialPreferences);
  const [aiSettingsVersion, setAiSettingsVersion] = useState(0);
  const [activeSection, setActiveSection] = useState<NavSection>("overview");
  const [workspace, setWorkspace] = useState<WorkspaceStatus | null>(null);
  const [dashboard, setDashboard] = useState<DashboardSnapshot | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [toast, setToast] = useState<ToastState | null>(null);

  // Startup Splash, Bootstrap, Hardware, Onboarding & What's New state
  const [booting, setBooting] = useState(true);
  const [bootStage, setBootStage] = useState("Resolving workspace...");
  const [bootProgress, setBootProgress] = useState(12);
  const [bootstrap, setBootstrap] = useState<BootstrapStatus | null>(null);
  const [logoDataUrl, setLogoDataUrl] = useState<string | null>(null);
  const [companyLogos, setCompanyLogos] = useState<CompanyLogoResult | null>(null);
  const [hardwareReport, setHardwareReport] =
    useState<SystemHardwareReport | null>(null);
  const [selectedAiFramework, setSelectedAiFramework] =
    useState<FrameworkId>("CLOUD_ONLY");
  const [initialCompanyProfile, setInitialCompanyProfile] =
    useState<CompanyProfile | null>(null);
  const [setupWizardOpen, setSetupWizardOpen] = useState(false);
  const [whatsNewOpen, setWhatsNewOpen] = useState(false);
  const [studioFilePath, setStudioFilePath] = useState<string | null>(null);

  const [jobsOpen, setJobsOpen] = useState(false);
  const [activityState, setActivityState] = useState<ActivityState>("idle");
  const [activeJob, setActiveJob] = useState<JobProgressEvent | null>(null);
  const [recentJobs, setRecentJobs] = useState<BackgroundJobRecord[]>([]);

  // Phase 2 Filing Builder state
  const [builderOpen, setBuilderOpen] = useState(false);
  const [builderDocType, setBuilderDocType] = useState<DocType>("QT");
  const [convertDetail, setConvertDetail] = useState<DocumentDetail | null>(null);
  const [syncing, setSyncing] = useState(false);

  const updatePreferences = useCallback((patch: Partial<AppPreferences>) => {
    setPrefs((prev) => ({ ...prev, ...patch }));
  }, []);

  useEffect(() => {
    const root = document.documentElement;
    if (prefs.theme === "dark") {
      root.classList.add("dark");
    } else {
      root.classList.remove("dark");
    }
    root.style.fontSize = FONT_SIZE_PX[prefs.fontSize];
    root.setAttribute("data-accent", prefs.accent);
    root.setAttribute("data-contrast", prefs.highContrast ? "high" : "normal");
    root.setAttribute("data-motion", prefs.reducedMotion ? "reduced" : "normal");
    root.setAttribute("data-qos", prefs.qosMode);
    window.localStorage.setItem(THEME_KEY, prefs.theme);
    window.localStorage.setItem(PREFS_KEY, JSON.stringify(prefs));
  }, [prefs]);

  const notify = useCallback(
    (message: string, isError = false, openPath?: string) => {
      setToast({ message, isError, openPath });
      window.setTimeout(() => {
        setToast((cur) => (cur?.message === message ? null : cur));
      }, 6500);
    },
    []
  );

  const loadData = useCallback(async () => {
    try {
      const [ws, dash] = await Promise.all([
        fetchWorkspaceStatus(),
        fetchDashboardSnapshot(),
      ]);
      setWorkspace(ws);
      setDashboard(dash);
      setInitialCompanyProfile(dash.company);
      setRecentJobs(dash.recent_jobs);
      setError(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }, []);

  const handleJobEvent = useCallback((ev: JobProgressEvent) => {
    setActiveJob(ev.status === "RUNNING" ? ev : null);
    setActivityState(ev.status === "RUNNING" ? ev.activity_state : "idle");

    setRecentJobs((prev) => {
      const exists = prev.some((j) => j.id === ev.job_id);
      if (exists) {
        return prev.map((j) =>
          j.id === ev.job_id
            ? {
                ...j,
                status: ev.status,
                progress_pct: ev.progress_pct,
                message: ev.message,
                finished_at:
                  ev.status !== "RUNNING" ? new Date().toISOString() : null,
              }
            : j
        );
      }
      return [
        {
          id: ev.job_id,
          job_type: ev.job_type,
          status: ev.status,
          progress_pct: ev.progress_pct,
          accelerator: ev.accelerator,
          message: ev.message,
          started_at: new Date().toISOString(),
          finished_at:
            ev.status !== "RUNNING" ? new Date().toISOString() : null,
        },
        ...prev,
      ].slice(0, 15);
    });
  }, []);

  // Live Startup Boot Flow with SplashScreen
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;

    void subscribeJobProgress(handleJobEvent).then((fn) => {
      if (cancelled) {
        fn();
      } else {
        unlisten = fn;
      }
    });

    const runBoot = async () => {
      // Stage 1: Resolving workspace
      setBootStage("Resolving workspace...");
      setBootProgress(20);
      let status: BootstrapStatus | null = null;
      try {
        status = await getBootstrapStatus();
        if (!cancelled) setBootstrap(status);
      } catch (err) {
        if (!cancelled) {
          setError(err instanceof Error ? err.message : String(err));
        }
      }

      // Stage 2: Checking company branding
      if (!cancelled) {
        setBootStage("Checking company branding...");
        setBootProgress(45);
      }
      try {
        const logos = await getCompanyLogos();
        if (!cancelled) {
          setCompanyLogos(logos);
          setLogoDataUrl(logos.data_url ?? null);
        }
      } catch {
        try {
          const logo = await getCompanyLogoDataUrl();
          if (!cancelled) setLogoDataUrl(logo);
        } catch {
          // Empty logo by default is valid
        }
      }

      // Stage 3: Probing hardware & AI runtimes
      if (!cancelled) {
        setBootStage("Probing hardware & AI runtimes...");
        setBootProgress(70);
      }
      try {
        const hw = await detectSystemHardware();
        if (!cancelled) setHardwareReport(hw);
      } catch {
        // Non-fatal hardware probe fallback
      }

      // Stage 4: Loading SQLite database & templates
      if (!cancelled) {
        setBootStage("Loading SQLite database & templates...");
        setBootProgress(90);
      }
      if (!status || status.setup_completed) {
        await loadData();
      } else {
        try {
          const profile = await getCompanyProfile();
          if (!cancelled) setInitialCompanyProfile(profile);
        } catch {
          // Fresh workspace starts with clean wizard defaults
        }
      }

      // Stage 5: Ready
      if (!cancelled) {
        setBootStage("Ready");
        setBootProgress(100);
        window.setTimeout(
          () => {
            if (!cancelled) setBooting(false);
          },
          prefs.reducedMotion ? 0 : 220
        );
      }
    };

    void runBoot();

    return () => {
      cancelled = true;
      unlisten?.();
    };
    // Boot sequence runs once on initial mount
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleUploadLogo = useCallback(
    async (
      filename: string,
      base64Data: string,
      slot?: "landscape" | "portrait" | "auto"
    ): Promise<CompanyLogoResult> => {
      const res = await uploadCompanyLogo(filename, base64Data, slot);
      setCompanyLogos(res);
      setLogoDataUrl(res.data_url ?? null);
      setBootstrap((prev) =>
        prev ? { ...prev, has_company_logo: res.has_logo } : prev
      );
      if (res.templates_synced && res.templates_synced > 0) {
        notify(
          `Logo saved (${res.uploaded_variant === "portrait" ? "Square/Portrait" : "Landscape"}) & synced to ${res.templates_synced} template(s).`
        );
      }
      return res;
    },
    [notify]
  );

  const handleRemoveLogo = useCallback(
    async (slot?: "landscape" | "portrait" | "all"): Promise<CompanyLogoResult> => {
      const res = await removeCompanyLogo(slot);
      setCompanyLogos(res);
      setLogoDataUrl(res.data_url ?? null);
      setBootstrap((prev) =>
        prev ? { ...prev, has_company_logo: res.has_logo } : prev
      );
      return res;
    },
    []
  );

  const handleRestoreWorkspace = useCallback(
    async (sourcePath: string) => {
      const nextBootstrap = await restoreExistingWorkspace(sourcePath);
      setBootstrap(nextBootstrap);
      const [logos] = await Promise.all([
        getCompanyLogos().catch(() => null),
        loadData(),
      ]);
      setCompanyLogos(logos);
      setLogoDataUrl(logos?.data_url ?? null);
      if (nextBootstrap.setup_completed) {
        setSetupWizardOpen(false);
      }
      notify("Existing workspace & database restored cleanly.");
    },
    [loadData, notify]
  );

  const handleChangeWorkspaceRoot = useCallback(async (path: string) => {
    const nextBootstrap = await setWorkspaceRoot(path);
    setBootstrap(nextBootstrap);
  }, []);

  const handleRescanHardware = useCallback(async () => {
    const hw = await detectSystemHardware();
    setHardwareReport(hw);
  }, []);

  useEffect(() => {
    setSelectedAiFramework(
      resolveEffectiveFramework(bootstrap?.active_ai_framework, hardwareReport)
    );
  }, [bootstrap?.active_ai_framework, hardwareReport]);

  const handleFrameworkChange = useCallback(
    async (fwId: string) => {
      const resolved = resolveEffectiveFramework(fwId, hardwareReport);
      setSelectedAiFramework(resolved);
      setBootstrap((prev) =>
        prev ? { ...prev, active_ai_framework: resolved } : prev
      );
      try {
        const updated = await setActiveAiFramework(resolved);
        setBootstrap(updated);
        setSelectedAiFramework(
          resolveEffectiveFramework(updated.active_ai_framework, hardwareReport)
        );
        setAiSettingsVersion((v) => v + 1);
      } catch (err) {
        notify(err instanceof Error ? err.message : String(err), true);
      }
    },
    [hardwareReport, notify]
  );

  const handleCompleteOnboarding = useCallback(
    async (payload: CompanySetupSubmitPayload) => {
      await saveCompanySetup(payload);
      const [nextBootstrap, logos] = await Promise.all([
        getBootstrapStatus(),
        getCompanyLogos().catch(() => null),
      ]);
      setBootstrap(nextBootstrap);
      setCompanyLogos(logos);
      setLogoDataUrl(logos?.data_url ?? null);
      await loadData();
      setSetupWizardOpen(false);
      notify("Company profile saved and Excel templates synced.");
    },
    [loadData, notify]
  );

  const handleTriggerTest = useCallback(
    async (jobType: string, accelerator: string) => {
      const state = mapJobToActivityState(jobType, accelerator);
      try {
        const created = await triggerBackgroundJob(
          jobType,
          accelerator,
          handleJobEvent
        );
        setActivityState(state);
        setActiveJob({
          job_id: created.id,
          job_type: created.job_type,
          status: "RUNNING",
          progress_pct: created.progress_pct,
          accelerator: created.accelerator,
          message: created.message ?? `Starting ${jobType}...`,
          activity_state: state,
        });
        setRecentJobs((prev) => {
          const filtered = prev.filter((j) => j.id !== created.id);
          return [created, ...filtered].slice(0, 15);
        });
      } catch (err) {
        setActivityState("idle");
        setActiveJob(null);
        setError(err instanceof Error ? err.message : String(err));
      }
    },
    [handleJobEvent]
  );

  const openBuilder = useCallback((docType: DocType = "QT") => {
    // Expense Claim Forms are managed in the dedicated Expense Claims tab (not the filing builder).
    if ((docType as string) === "CLM") {
      setBuilderOpen(false);
      setActiveSection("claims");
      return;
    }
    setConvertDetail(null);
    setBuilderDocType(docType);
    setBuilderOpen(true);
  }, []);

  const handleConvertQt = useCallback(
    async (qtId: number, targetType: DocType) => {
      try {
        const detail = await getDocumentDetail(qtId);
        setConvertDetail(detail);
        setBuilderDocType(targetType);
        setBuilderOpen(true);
      } catch (err) {
        notify(err instanceof Error ? err.message : String(err), true);
      }
    },
    [notify]
  );

  const handleFilingCreated = useCallback(
    (doc: DocumentSummary) => {
      notify(
        `Saved ${doc.doc_no}${doc.xlsx_path ? ` → ${doc.xlsx_path}` : ""}`,
        false,
        doc.xlsx_path ?? undefined
      );
      setActiveSection("filings");
      void loadData();
    },
    [loadData, notify]
  );

  const handleSyncDatabase = useCallback(async () => {
    setSyncing(true);
    try {
      const report = await syncWorkspaceDatabase();
      notify(report.message, !report.integrity_ok);
      await loadData();
    } catch (err) {
      notify(err instanceof Error ? err.message : String(err), true);
    } finally {
      setSyncing(false);
    }
  }, [loadData, notify]);

  const appVersion = bootstrap?.app_version ?? "0.1.0";
  const isFullQos = prefs.qosMode === "full";
  const activeCompanyName =
    dashboard?.company.company_name?.trim() ||
    initialCompanyProfile?.company_name?.trim() ||
    "FerroDesk";
  const activeAiFramework = selectedAiFramework;
  const primaryGpu = classifyGpus(hardwareReport).primary;
  const activeFwProfile = getFrameworkUiProfile(activeAiFramework, hardwareReport);
  const hardwareSummary = hardwareReport
    ? `${hardwareReport.cpu_name.split(" ").slice(0, 3).join(" ")} • ${
        primaryGpu?.name ?? `${hardwareReport.ram_gb.toFixed(0)} GB RAM`
      }`
    : undefined;
  const acceleratorStatus = hardwareReport
    ? `${activeFwProfile.id} Ready`
    : undefined;

  // 1. Startup Splash Screen
  if (booting) {
    return (
      <SplashScreen
        visible={booting}
        stageLabel={bootStage}
        progressPct={bootProgress}
        companyName={
          dashboard?.company.company_name ?? initialCompanyProfile?.company_name
        }
        logoDataUrl={logoDataUrl}
        version={appVersion}
        reducedMotion={prefs.reducedMotion}
      />
    );
  }

  // 2. First-Run Onboarding Wizard (before entering main workspace)
  if (bootstrap && !bootstrap.setup_completed) {
    return (
      <OnboardingWizard
        mode="first-run"
        initialWorkspaceRoot={bootstrap.workspace_root}
        initialTemplatesDir={bootstrap.templates_dir}
        initialProfile={initialCompanyProfile ?? undefined}
        bootstrapInfo={bootstrap}
        hardware={hardwareReport}
        logoDataUrl={logoDataUrl}
        companyLogos={companyLogos}
        initialTheme={prefs.theme}
        reducedMotion={prefs.reducedMotion}
        onUploadLogo={handleUploadLogo}
        onRemoveLogo={handleRemoveLogo}
        onRestoreWorkspace={handleRestoreWorkspace}
        onChangeWorkspaceRoot={handleChangeWorkspaceRoot}
        onRescanHardware={handleRescanHardware}
        onComplete={handleCompleteOnboarding}
        onThemeChange={(theme) => updatePreferences({ theme })}
      />
    );
  }

  // 3. Main Workspace Shell
  return (
    <div
      className={`app-shell-glass fixed inset-0 flex h-full w-full overflow-hidden overscroll-none bg-[var(--bg-canvas)] text-[var(--text-primary)] ${
        isFullQos ? "gap-2.5 p-2.5" : ""
      }`}
    >
      {/* Live city window scenery — fixed behind the glass shell (Full QoS only) */}
      {isFullQos && (
        <div className="pointer-events-none fixed inset-0 z-0" aria-hidden="true">
          <CityWindowScenery
            scenery={prefs.windowScenery}
            reducedMotion={prefs.reducedMotion}
            theme={prefs.theme}
          />
        </div>
      )}

      {/* Subtle Ambient Corner Glow ONLY when a job is actively running & QoS allows */}
      {activityState !== "idle" &&
        prefs.qosMode === "full" &&
        !prefs.reducedMotion && (
          <div
            className="animate-aurora pointer-events-none fixed inset-x-0 top-0 z-0 h-56 opacity-25 blur-3xl"
            style={{ background: "var(--aurora-gradient)" }}
          />
        )}

      <Sidebar
        activeSection={activeSection}
        onSelect={setActiveSection}
        companyName={activeCompanyName}
        ssmRegNo={dashboard?.company.ssm_reg_no ?? ""}
        databaseMode={workspace?.database_mode ?? "SQLite WAL • Initializing"}
        templatesLinked={workspace?.templates_linked_count ?? 5}
        templatesTotal={workspace?.templates_total_count ?? 5}
        testingMode={prefs.testingMode}
        qosMode={prefs.qosMode}
        logoDataUrl={logoDataUrl}
        appVersion={appVersion}
        hardwareSummary={hardwareSummary}
        acceleratorStatus={acceleratorStatus}
        onOpenWhatsNew={() => setWhatsNewOpen(true)}
        onOpenXlsxStudio={() => {
          setStudioFilePath(null);
          setActiveSection("xlsx_studio");
        }}
        isXlsxStudioActive={
          activeSection === "xlsx_studio" || activeSection === "xlsx-studio"
        }
      />

      <div
        className={`relative z-10 flex min-w-0 flex-1 flex-col overflow-hidden ${
          isFullQos ? "gap-2.5" : ""
        }`}
      >
        <TopBar
          activeSection={activeSection}
          activityState={activityState}
          activeJob={activeJob}
          onOpenJobs={() => setJobsOpen(true)}
          onSyncDatabase={() => void handleSyncDatabase()}
          syncing={syncing}
          onNewFiling={() => openBuilder("QT")}
          qosMode={prefs.qosMode}
          testingMode={prefs.testingMode}
          companyShortName={activeCompanyName}
        />

        <main
          className={`scroll-region-y flex-1 ${
            isFullQos ? "rounded-2xl px-4 py-4" : "px-6 py-6"
          }`}
        >
          {error && (
            <div className="mb-4 rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-3 text-xs text-rose-500">
              {error}
            </div>
          )}

          {!workspace || !dashboard ? (
            <div className="flex h-full items-center justify-center">
              <div className="flex items-center gap-3 text-sm text-[var(--text-muted)]">
                <span className="animate-orbit h-5 w-5 rounded-full border-2 border-sky-400/30 border-t-sky-400" />
                Loading workspace &amp; SQLite database...
              </div>
            </div>
          ) : (
            <div className="mx-auto max-w-7xl">
              {activeSection === "overview" && (
                <OverviewView
                  workspace={workspace}
                  dashboard={dashboard}
                  theme={prefs.theme}
                  onNavigate={setActiveSection}
                />
              )}
              {activeSection === "filings" && (
                <FilingsView
                  workspace={workspace}
                  dashboard={dashboard}
                  testingMode={prefs.testingMode}
                  onOpenBuilder={openBuilder}
                  onConvertQt={(id, target) => void handleConvertQt(id, target)}
                  onGenerateTest={() =>
                    void handleTriggerTest("EXCEL_GEN", "RUST_CPU")
                  }
                  onRefresh={() => void loadData()}
                  onNotify={(msg, isErr) => notify(msg, isErr)}
                  onOpenInStudio={(relPath) => {
                    setStudioFilePath(relPath);
                    setActiveSection("xlsx_studio");
                  }}
                />
              )}
              {activeSection === "claims" && (
                <ExpenseClaimsView
                  onOpenInGridCraft={(relPath) => {
                    setStudioFilePath(relPath);
                    setActiveSection("xlsx_studio");
                  }}
                  onRefreshDashboard={() => void loadData()}
                  onNotify={(msg, isErr) => notify(msg, isErr)}
                />
              )}
              {activeSection === "warehouse" && (
                <WarehouseView
                  contacts={dashboard.contacts}
                  onRefreshDashboard={() => void loadData()}
                  onNotify={(msg, isErr) => notify(msg, isErr)}
                />
              )}
              {(activeSection === "xlsx_studio" ||
                activeSection === "xlsx-studio") && (
                <GridCraftView
                  initialFilePath={studioFilePath}
                  onNotify={(msg, isErr) => notify(msg, isErr)}
                  onDatabaseSynced={() => void loadData()}
                />
              )}
              {activeSection === "cashflow" && (
                <CashflowTccView
                  dashboard={dashboard}
                  onRefresh={() => void loadData()}
                  onNotify={(msg, isErr, openPath) => notify(msg, isErr, openPath)}
                />
              )}
              {activeSection === "assets" && (
                <AssetsView
                  dashboard={dashboard}
                  onRefresh={() => void loadData()}
                  onNotify={(msg, isErr) => notify(msg, isErr)}
                />
              )}
              {activeSection === "customers" && (
                <CustomersView
                  dashboard={dashboard}
                  onRefresh={() => void loadData()}
                />
              )}
              {activeSection === "analytics" && (
                <AnalyticsAiView
                  workspace={workspace}
                  dashboard={dashboard}
                  theme={prefs.theme}
                  activityState={activityState}
                  testingMode={prefs.testingMode}
                  qosMode={prefs.qosMode}
                  reducedMotion={prefs.reducedMotion}
                  aiSettingsVersion={aiSettingsVersion}
                  hardwareReport={hardwareReport}
                  activeAiFramework={activeAiFramework}
                  onTriggerTest={(jt, acc) => void handleTriggerTest(jt, acc)}
                  onOpenSettings={() => setActiveSection("settings")}
                  onNotify={(msg, isErr) => notify(msg, isErr)}
                />
              )}
              {activeSection === "settings" && (
                <SettingsView
                  preferences={prefs}
                  onUpdatePreferences={updatePreferences}
                  onAiSettingsSaved={() => setAiSettingsVersion((v) => v + 1)}
                  onNotify={(msg, isErr) => notify(msg, isErr)}
                  onOpenCompanySetup={() => setSetupWizardOpen(true)}
                  onOpenWhatsNew={() => setWhatsNewOpen(true)}
                  hardwareReport={hardwareReport}
                  onRescanHardware={handleRescanHardware}
                  activeAiFramework={activeAiFramework}
                  onFrameworkChange={handleFrameworkChange}
                  appVersion={appVersion}
                />
              )}
            </div>
          )}
        </main>
      </div>

      {/* Floating Toast Notification */}
      {toast && (
        <div
          className={`fixed bottom-5 right-5 z-50 flex max-w-md items-center gap-3 rounded-xl border px-4 py-3 text-xs shadow-2xl backdrop-blur-md ${
            toast.isError
              ? "border-rose-500/40 bg-rose-950/90 text-rose-200"
              : "border-emerald-500/40 bg-slate-900/95 text-slate-100"
          }`}
        >
          {!toast.isError && (
            <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-400" />
          )}
          <span className="min-w-0 flex-1 truncate">{toast.message}</span>
          {toast.openPath && (
            <button
              type="button"
              onClick={() =>
                void openWorkspaceFile(toast.openPath!).catch(() => {})
              }
              className="inline-flex shrink-0 items-center gap-1 rounded-md bg-emerald-500/20 px-2 py-1 text-[10px] font-semibold text-emerald-300 hover:bg-emerald-500/30"
            >
              <ExternalLink className="h-3 w-3" />
              Open
            </button>
          )}
          <button
            type="button"
            onClick={() => setToast(null)}
            className="shrink-0 text-slate-400 hover:text-white"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      <JobDrawer
        open={jobsOpen}
        onClose={() => setJobsOpen(false)}
        activeJob={activeJob}
        recentJobs={recentJobs}
        testingMode={prefs.testingMode}
        localAcceleratorTag={activeFwProfile.primaryAcceleratorTag}
        onTriggerTest={(jt, acc) => void handleTriggerTest(jt, acc)}
      />

      <FilingBuilderModal
        open={builderOpen}
        onClose={() => setBuilderOpen(false)}
        initialDocType={builderDocType}
        convertFrom={convertDetail}
        contacts={dashboard?.contacts ?? []}
        onCreated={handleFilingCreated}
        onContactAdded={() => void loadData()}
      />

      {/* Re-openable Company Setup & Logo Wizard (Edit Mode) */}
      {setupWizardOpen && (
        <OnboardingWizard
          mode="edit"
          initialWorkspaceRoot={bootstrap?.workspace_root}
          initialTemplatesDir={bootstrap?.templates_dir}
          initialProfile={dashboard?.company ?? initialCompanyProfile ?? undefined}
          bootstrapInfo={bootstrap}
          hardware={hardwareReport}
          logoDataUrl={logoDataUrl}
          initialTheme={prefs.theme}
          reducedMotion={prefs.reducedMotion}
          onUploadLogo={handleUploadLogo}
          onRemoveLogo={handleRemoveLogo}
          onRestoreWorkspace={handleRestoreWorkspace}
          onChangeWorkspaceRoot={handleChangeWorkspaceRoot}
          onRescanHardware={handleRescanHardware}
          onComplete={handleCompleteOnboarding}
          onCancel={() => setSetupWizardOpen(false)}
          onThemeChange={(theme) => updatePreferences({ theme })}
        />
      )}

      {/* What's New & Systematic Version Modal */}
      <WhatsNewModal
        open={whatsNewOpen}
        currentVersion={appVersion}
        onClose={() => setWhatsNewOpen(false)}
        reducedMotion={prefs.reducedMotion}
      />
    </div>
  );
};
