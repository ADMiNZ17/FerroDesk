use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct GpuDeviceInfo {
    pub name: String,
    pub vendor: String,
    pub vram_mb: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SystemHardwareReport {
    pub cpu_name: String,
    pub cpu_vendor: String,
    pub cpu_cores: u32,
    pub ram_gb: f64,
    pub gpus: Vec<GpuDeviceInfo>,
    pub npu_name: Option<String>,
    pub npu_vendor: Option<String>,
    pub os_version: String,
    pub detected_runtimes: Vec<String>,
    pub recommended_framework: String,
    pub recommended_model_tier: String,
    pub enabled_compile_features: Vec<String>,
}

/// Normalized hardware summary DTO exported for FerroDesk setup & diagnostics.
#[allow(dead_code)]
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DetectedHardware {
    pub cpu: String,
    pub cpu_vendor: String,
    pub cpu_cores: u32,
    pub gpus: Vec<String>,
    pub gpu_vendor: String,
    pub vram_gb: f64,
    pub npu: String,
    pub npu_vendor: String,
    pub ram_gb: f64,
    pub os: String,
    pub rust_backend: String,
    pub recommended_framework: String,
    pub recommended_tier: String,
    pub available_runtimes: Vec<String>,
}

#[allow(dead_code)]
impl DetectedHardware {
    pub fn from_report(report: &SystemHardwareReport) -> Self {
        let physical_gpus: Vec<&GpuDeviceInfo> = report
            .gpus
            .iter()
            .filter(|g| !is_virtual_display_adapter(g))
            .collect();

        let primary_gpu = physical_gpus
            .iter()
            .find(|g| g.vendor.eq_ignore_ascii_case("NVIDIA"))
            .or_else(|| {
                physical_gpus
                    .iter()
                    .find(|g| g.vendor.eq_ignore_ascii_case("AMD"))
            })
            .or_else(|| {
                physical_gpus
                    .iter()
                    .find(|g| g.vendor.eq_ignore_ascii_case("Intel"))
            })
            .or_else(|| physical_gpus.first())
            .copied()
            .or_else(|| report.gpus.first());

        let gpu_vendor = primary_gpu
            .map(|g| g.vendor.clone())
            .unwrap_or_else(|| "Unknown".to_string());

        let max_vram_mb = physical_gpus
            .iter()
            .map(|g| g.vram_mb)
            .max()
            .or_else(|| report.gpus.iter().map(|g| g.vram_mb).max())
            .unwrap_or(0);
        let vram_gb = ((max_vram_mb as f64 / 1024.0) * 10.0).round() / 10.0;

        let features_label = if report.enabled_compile_features.is_empty() {
            "cloud-only".to_string()
        } else {
            report.enabled_compile_features.join(", ")
        };

        DetectedHardware {
            cpu: report.cpu_name.clone(),
            cpu_vendor: report.cpu_vendor.clone(),
            cpu_cores: report.cpu_cores,
            gpus: report.gpus.iter().map(|g| g.name.clone()).collect(),
            gpu_vendor,
            vram_gb,
            npu: report
                .npu_name
                .clone()
                .unwrap_or_else(|| "None detected".to_string()),
            npu_vendor: report
                .npu_vendor
                .clone()
                .unwrap_or_else(|| "None".to_string()),
            ram_gb: report.ram_gb,
            os: report.os_version.clone(),
            rust_backend: format!(
                "FerroDesk Rust + Tauri v2 ({features_label})"
            ),
            recommended_framework: report.recommended_framework.clone(),
            recommended_tier: report.recommended_model_tier.clone(),
            available_runtimes: report.detected_runtimes.clone(),
        }
    }
}

#[derive(Deserialize, Debug, Default)]
struct CimRawGpu {
    #[serde(default)]
    name: String,
    #[serde(default)]
    vendor: String,
    #[serde(default)]
    vram_mb: u64,
}

#[derive(Deserialize, Debug, Default)]
struct CimRawReport {
    #[serde(default)]
    cpu_name: String,
    #[serde(default)]
    cpu_vendor: String,
    #[serde(default)]
    cpu_cores: u32,
    #[serde(default)]
    ram_gb: f64,
    #[serde(default, deserialize_with = "deserialize_gpus_lenient")]
    gpus: Vec<CimRawGpu>,
    #[serde(default)]
    npu_name: Option<String>,
    #[serde(default)]
    os_version: String,
}

fn deserialize_gpus_lenient<'de, D>(deserializer: D) -> Result<Vec<CimRawGpu>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        Many(Vec<CimRawGpu>),
        One(CimRawGpu),
        Null,
    }
    match Option::<OneOrMany>::deserialize(deserializer)? {
        Some(OneOrMany::Many(v)) => Ok(v),
        Some(OneOrMany::One(one)) => Ok(vec![one]),
        Some(OneOrMany::Null) | None => Ok(Vec::new()),
    }
}

pub fn normalize_vendor(raw: &str, name_hint: &str) -> String {
    let combined = format!("{} {}", raw, name_hint).to_lowercase();
    if combined.contains("nvidia")
        || combined.contains("geforce")
        || combined.contains("quadro")
        || combined.contains("rtx ")
        || combined.contains("gtx ")
        || combined.contains("tesla")
    {
        "NVIDIA".to_string()
    } else if combined.contains("amd")
        || combined.contains("authenticamd")
        || combined.contains("radeon")
        || combined.contains("ryzen")
        || combined.contains("xdna")
        || combined.contains("ati technologies")
    {
        "AMD".to_string()
    } else if combined.contains("intel")
        || combined.contains("genuineintel")
        || combined.contains("iris")
        || combined.contains("arc(")
        || combined.contains("arc ")
        || combined.contains("ai boost")
        || combined.contains("uhd graphics")
    {
        "Intel".to_string()
    } else if combined.contains("qualcomm")
        || combined.contains("snapdragon")
        || combined.contains("hexagon")
        || combined.contains("adreno")
    {
        "Qualcomm".to_string()
    } else if combined.contains("microsoft") {
        "Microsoft".to_string()
    } else if raw.trim().is_empty() {
        "Unknown".to_string()
    } else {
        raw.trim().to_string()
    }
}

fn infer_npu_vendor(npu_name: Option<&str>, cpu_vendor: &str) -> Option<String> {
    let name = npu_name?.trim();
    if name.is_empty() {
        return None;
    }
    let lower = name.to_lowercase();
    if lower.contains("amd")
        || lower.contains("xdna")
        || lower.contains("ipu")
        || lower.contains("ryzen")
    {
        Some("AMD".to_string())
    } else if lower.contains("intel") || lower.contains("ai boost") || lower.contains("movidius") {
        Some("Intel".to_string())
    } else if lower.contains("qualcomm")
        || lower.contains("hexagon")
        || lower.contains("snapdragon")
    {
        Some("Qualcomm".to_string())
    } else if !cpu_vendor.is_empty() && cpu_vendor != "Unknown" {
        Some(cpu_vendor.to_string())
    } else {
        Some("Unknown".to_string())
    }
}

fn is_virtual_display_adapter(gpu: &GpuDeviceInfo) -> bool {
    let lower = format!("{} {}", gpu.name, gpu.vendor).to_lowercase();
    lower.contains("microsoft basic display")
        || lower.contains("microsoft remote display")
        || lower.contains("parsec virtual")
        || lower.contains("virtual desktop")
        || lower.contains("citrix indirect")
        || lower.contains("meta virtual")
        || lower.contains("extension graphics adapter")
        || lower.contains("actions microelectronics")
        || lower.contains("virtual display")
        || lower.contains("spacedesk")
        || lower.contains("iddsampledriver")
}

fn gpu_priority_rank(gpu: &GpuDeviceInfo) -> u8 {
    if is_virtual_display_adapter(gpu) {
        return 4;
    }
    let lower = gpu.name.to_lowercase();
    if gpu.vendor.eq_ignore_ascii_case("NVIDIA") {
        return 0;
    }
    // Discrete AMD/Intel GPUs (RX / Arc / > 2 GB dedicated VRAM) ahead of integrated APUs
    let looks_integrated = lower.contains("radeon(tm) graphics")
        || lower.contains("radeon graphics")
        || lower.contains("uhd graphics")
        || lower.contains("iris")
        || lower.contains("vega")
        || lower.contains("780m")
        || lower.contains("880m")
        || lower.contains("890m");
    if !looks_integrated && gpu.vram_mb >= 3072 {
        return 1;
    }
    if gpu.vendor.eq_ignore_ascii_case("AMD") || gpu.vendor.eq_ignore_ascii_case("Intel") {
        return 2;
    }
    3
}

fn sort_gpus_by_priority(gpus: &mut [GpuDeviceInfo]) {
    gpus.sort_by(|a, b| {
        gpu_priority_rank(a)
            .cmp(&gpu_priority_rank(b))
            .then_with(|| b.vram_mb.cmp(&a.vram_mb))
    });
}

fn is_capable_nvidia_gpu(gpu: &GpuDeviceInfo) -> bool {
    if !gpu.vendor.eq_ignore_ascii_case("NVIDIA") {
        return false;
    }
    if gpu.vram_mb >= 4096 {
        return true;
    }
    // WMI AdapterRAM can occasionally report 0 on headless/TCC NVIDIA cards; match modern GPU families.
    if gpu.vram_mb == 0 {
        let lower = gpu.name.to_lowercase();
        return lower.contains("rtx")
            || lower.contains("gtx")
            || lower.contains("quadro")
            || lower.contains("tesla")
            || lower.contains("titan")
            || lower.contains("a100")
            || lower.contains("h100")
            || lower.contains("l40");
    }
    false
}

/// Deterministic AI framework and model tier recommendation based on CPU, RAM, GPU(s), and NPU.
/// Returns `(recommended_framework, recommended_model_tier)`:
/// - Framework: `CUDA_NVIDIA`, `LEMONADE_AMD`, `OPENVINO_INTEL`, or `CLOUD_ONLY`
/// - Model tier: `1.5B`, `4B`, or `8B`
pub fn recommend_framework_and_tier(
    cpu_vendor: &str,
    ram_gb: f64,
    gpus: &[GpuDeviceInfo],
    npu_vendor: Option<&str>,
) -> (String, String) {
    let physical_gpus: Vec<&GpuDeviceInfo> = gpus
        .iter()
        .filter(|g| !is_virtual_display_adapter(g))
        .collect();

    let max_vram_mb = physical_gpus
        .iter()
        .map(|g| g.vram_mb)
        .max()
        .unwrap_or(0);

    let has_nvidia_cuda = physical_gpus.iter().any(|g| is_capable_nvidia_gpu(g));
    let has_amd_gpu = physical_gpus
        .iter()
        .any(|g| g.vendor.eq_ignore_ascii_case("AMD"));
    let has_intel_gpu = physical_gpus
        .iter()
        .any(|g| g.vendor.eq_ignore_ascii_case("Intel"));

    let npu_is_amd = npu_vendor
        .map(|v| v.eq_ignore_ascii_case("AMD"))
        .unwrap_or(false);
    let npu_is_intel = npu_vendor
        .map(|v| v.eq_ignore_ascii_case("Intel"))
        .unwrap_or(false);

    let has_local_memory_headroom = ram_gb >= 8.0 || max_vram_mb >= 4096;

    let framework = if has_nvidia_cuda {
        "CUDA_NVIDIA".to_string()
    } else if !has_local_memory_headroom {
        "CLOUD_ONLY".to_string()
    } else if npu_is_amd || has_amd_gpu {
        "LEMONADE_AMD".to_string()
    } else if npu_is_intel || has_intel_gpu {
        "OPENVINO_INTEL".to_string()
    } else if ram_gb >= 12.0 && cpu_vendor.eq_ignore_ascii_case("AMD") {
        "LEMONADE_AMD".to_string()
    } else if ram_gb >= 12.0 && cpu_vendor.eq_ignore_ascii_case("Intel") {
        "OPENVINO_INTEL".to_string()
    } else {
        "CLOUD_ONLY".to_string()
    };

    let model_tier = if max_vram_mb >= 8192 || ram_gb >= 24.0 {
        "8B".to_string()
    } else if max_vram_mb >= 4096 || ram_gb >= 12.0 {
        "4B".to_string()
    } else {
        "1.5B".to_string()
    };

    (framework, model_tier)
}

fn run_hidden_command(program: &str, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn find_command_on_path(exe_name: &str) -> bool {
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            if dir.join(exe_name).is_file() {
                return true;
            }
            #[cfg(windows)]
            {
                if !exe_name.to_lowercase().ends_with(".exe")
                    && dir.join(format!("{exe_name}.exe")).is_file()
                {
                    return true;
                }
            }
        }
    }
    false
}

/// Queries `nvidia-smi` (if installed) for accurate discrete GPU VRAM in MB.
fn probe_nvidia_smi_gpus() -> Vec<(String, u64)> {
    let candidates = [
        "nvidia-smi",
        r"C:\Windows\System32\nvidia-smi.exe",
        r"C:\Program Files\NVIDIA Corporation\NVSMI\nvidia-smi.exe",
    ];
    for bin in candidates {
        if let Some(out) = run_hidden_command(
            bin,
            &[
                "--query-gpu=name,memory.total",
                "--format=csv,noheader,nounits",
            ],
        ) {
            let mut results = Vec::new();
            for line in out.lines() {
                let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
                if parts.len() >= 2 {
                    let name = parts[0].to_string();
                    let vram_mb = parts[1].parse::<u64>().unwrap_or(0);
                    if !name.is_empty() {
                        results.push((name, vram_mb));
                    }
                }
            }
            if !results.is_empty() {
                return results;
            }
        }
    }
    Vec::new()
}

pub fn detect_installed_runtimes() -> Vec<String> {
    let mut runtimes = Vec::new();

    // 1. AMD Lemonade Server CLI
    let has_lemonade = std::env::var("LOCALAPPDATA")
        .ok()
        .map(|d| {
            PathBuf::from(d)
                .join("lemonade_server")
                .join("bin")
                .join("lemonade.exe")
                .is_file()
        })
        .unwrap_or(false)
        || find_command_on_path("lemonade.exe")
        || find_command_on_path("lemonade");
    if has_lemonade {
        runtimes.push("lemonade".to_string());
    }

    // 2. AMD Ryzen AI Software
    let has_ryzen_ai = std::env::var("RYZEN_AI_INSTALLATION_PATH")
        .ok()
        .map(|p| !p.trim().is_empty() && Path::new(p.trim()).is_dir())
        .unwrap_or(false)
        || Path::new(r"C:\Program Files\RyzenAI").is_dir();
    if has_ryzen_ai {
        runtimes.push("ryzen_ai".to_string());
    }

    // 3. NVIDIA CUDA / nvidia-smi
    let has_nvidia_smi = Path::new(r"C:\Windows\System32\nvidia-smi.exe").is_file()
        || Path::new(r"C:\Program Files\NVIDIA Corporation\NVSMI\nvidia-smi.exe").is_file()
        || find_command_on_path("nvidia-smi.exe");
    let has_cuda_sdk = std::env::var("CUDA_PATH")
        .ok()
        .map(|p| !p.trim().is_empty() && Path::new(p.trim()).is_dir())
        .unwrap_or(false)
        || find_command_on_path("nvcc.exe");
    if has_nvidia_smi || has_cuda_sdk {
        runtimes.push("nvidia_cuda".to_string());
    }

    // 4. Ollama / llama-server (often used with CUDA/Vulkan)
    let has_ollama = std::env::var("LOCALAPPDATA")
        .ok()
        .map(|d| {
            PathBuf::from(d)
                .join("Programs")
                .join("Ollama")
                .join("ollama.exe")
                .is_file()
        })
        .unwrap_or(false)
        || find_command_on_path("ollama.exe");
    if has_ollama {
        runtimes.push("ollama".to_string());
    }
    if find_command_on_path("llama-server.exe") {
        runtimes.push("llama_server".to_string());
    }

    // 5. Intel OpenVINO Runtime / Model Server
    let has_openvino_env = std::env::var("INTEL_OPENVINO_DIR")
        .ok()
        .map(|p| !p.trim().is_empty() && Path::new(p.trim()).is_dir())
        .unwrap_or(false);
    let has_openvino_dir = [
        r"C:\Program Files (x86)\Intel",
        r"C:\Program Files\Intel",
        r"C:\Intel",
    ]
    .iter()
    .any(|root| {
        std::fs::read_dir(root)
            .ok()
            .map(|entries| {
                entries.filter_map(Result::ok).any(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .to_lowercase()
                        .contains("openvino")
                })
            })
            .unwrap_or(false)
    });
    if has_openvino_env || has_openvino_dir || find_command_on_path("ovms.exe") {
        runtimes.push("openvino".to_string());
    }

    runtimes
}

#[cfg(windows)]
fn probe_windows_cim() -> Option<CimRawReport> {
    // Lightweight single-invocation PowerShell CIM query (no WMIC deprecation, hidden console)
    let ps_script = r#"
$ErrorActionPreference = 'SilentlyContinue'
$cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
$cs  = Get-CimInstance Win32_ComputerSystem | Select-Object -First 1
$os  = Get-CimInstance Win32_OperatingSystem | Select-Object -First 1
$regVram = @{}
Get-ItemProperty 'HKLM:\SYSTEM\ControlSet001\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0*' -ErrorAction SilentlyContinue | ForEach-Object {
    if ($_.DriverDesc -and $_.'HardwareInformation.qwMemorySize') {
        $mb = [math]::Round(([uint64]$_.'HardwareInformation.qwMemorySize') / 1MB)
        if ($mb -gt 0) { $regVram[$_.DriverDesc.Trim()] = $mb }
    }
}
$gpuList = @()
Get-CimInstance Win32_VideoController | ForEach-Object {
    $gname = if ($_.Name) { $_.Name.Trim() } else { '' }
    if ($gname) {
        $vramMb = 0
        if ($regVram.ContainsKey($gname)) {
            $vramMb = [uint64]$regVram[$gname]
        } elseif ($_.AdapterRAM) {
            $vramMb = [uint64][math]::Round(([uint64]$_.AdapterRAM) / 1MB)
        }
        $gpuList += [pscustomobject]@{
            name = $gname
            vendor = if ($_.AdapterCompatibility) { $_.AdapterCompatibility.Trim() } else { '' }
            vram_mb = $vramMb
        }
    }
}
$npu = Get-CimInstance Win32_PnPEntity | Where-Object {
    ($_.PNPClass -eq 'ComputeAccelerator') -or (
        $_.PNPClass -ne 'HIDClass' -and
        $_.PNPClass -ne 'USB' -and
        $_.Name -match '\bNPU\b|IPU Device|AI Boost|Neural Processing|Neural Processor|Hexagon|XDNA|Ryzen AI'
    )
} | Select-Object -First 1
$ramGb = if ($cs -and $cs.TotalPhysicalMemory) { [math]::Round(($cs.TotalPhysicalMemory / 1GB), 1) } else { 0.0 }
$cpuName = if ($cpu -and $cpu.Name) { $cpu.Name.Trim() } else { '' }
$cpuVendor = if ($cpu -and $cpu.Manufacturer) { $cpu.Manufacturer.Trim() } else { '' }
if (-not $cpuName) {
    $regCpu = Get-ItemProperty 'HKLM:\HARDWARE\DESCRIPTION\System\CentralProcessor\0' -ErrorAction SilentlyContinue
    if ($regCpu) {
        if ($regCpu.ProcessorNameString) { $cpuName = $regCpu.ProcessorNameString.Trim() }
        if (-not $cpuVendor -and $regCpu.VendorIdentifier) { $cpuVendor = $regCpu.VendorIdentifier.Trim() }
    }
}
$osVer = if ($os) { "$($os.Caption) ($($os.Version))" } else {
    $regOs = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion' -ErrorAction SilentlyContinue
    if ($regOs -and $regOs.ProductName) { "$($regOs.ProductName) (Build $($regOs.CurrentBuildNumber))" } else { 'Windows' }
}
$out = [pscustomobject]@{
    cpu_name   = $cpuName
    cpu_vendor = $cpuVendor
    cpu_cores  = if ($cpu -and $cpu.NumberOfCores) { [uint32]$cpu.NumberOfCores } else { 0 }
    ram_gb     = $ramGb
    gpus       = @($gpuList)
    npu_name   = if ($npu -and $npu.Name) { $npu.Name.Trim() } else { $null }
    os_version = $osVer.Trim()
}
$out | ConvertTo-Json -Depth 4 -Compress
"#;

    let raw_json = run_hidden_command(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            ps_script,
        ],
    )?;

    serde_json::from_str::<CimRawReport>(&raw_json).ok()
}

#[cfg(not(windows))]
fn probe_windows_cim() -> Option<CimRawReport> {
    None
}

/// Performs a live hardware & runtime inventory and computes the recommended AI framework
/// (`CUDA_NVIDIA`, `LEMONADE_AMD`, `OPENVINO_INTEL`, or `CLOUD_ONLY`) and model tier (`1.5B`/`4B`/`8B`).
pub fn detect_system_hardware() -> SystemHardwareReport {
    let cim = probe_windows_cim().unwrap_or_default();
    let nv_gpus = probe_nvidia_smi_gpus();

    let cpu_name = if !cim.cpu_name.trim().is_empty() {
        cim.cpu_name.trim().to_string()
    } else {
        std::env::var("PROCESSOR_IDENTIFIER")
            .unwrap_or_else(|_| format!("{} CPU", std::env::consts::ARCH))
    };
    let cpu_vendor = normalize_vendor(&cim.cpu_vendor, &cpu_name);
    let cpu_cores = if cim.cpu_cores > 0 {
        cim.cpu_cores
    } else {
        std::thread::available_parallelism()
            .map(|n| n.get() as u32)
            .unwrap_or(4)
    };
    let ram_gb = if cim.ram_gb > 0.0 {
        (cim.ram_gb * 10.0).round() / 10.0
    } else {
        0.0
    };

    let mut gpus: Vec<GpuDeviceInfo> = cim
        .gpus
        .into_iter()
        .filter(|g| !g.name.trim().is_empty())
        .map(|g| {
            let vendor = normalize_vendor(&g.vendor, &g.name);
            let mut vram_mb = g.vram_mb;
            // Prefer exact VRAM from nvidia-smi when available (WMI AdapterRAM caps at 4095 MB)
            if vendor.eq_ignore_ascii_case("NVIDIA") {
                if let Some((_, smi_mb)) = nv_gpus.iter().find(|(smi_name, _)| {
                    smi_name.eq_ignore_ascii_case(&g.name)
                        || g.name.to_lowercase().contains(&smi_name.to_lowercase())
                        || smi_name.to_lowercase().contains(&g.name.to_lowercase())
                }) {
                    if *smi_mb > vram_mb {
                        vram_mb = *smi_mb;
                    }
                }
            }
            GpuDeviceInfo {
                name: g.name,
                vendor,
                vram_mb,
            }
        })
        .collect();

    // Include any headless NVIDIA GPU detected via nvidia-smi that wasn't listed by Win32_VideoController
    for (smi_name, smi_mb) in nv_gpus {
        let already = gpus.iter().any(|g| {
            g.name.eq_ignore_ascii_case(&smi_name)
                || g.name.to_lowercase().contains(&smi_name.to_lowercase())
        });
        if !already {
            gpus.push(GpuDeviceInfo {
                name: smi_name,
                vendor: "NVIDIA".to_string(),
                vram_mb: smi_mb,
            });
        }
    }

    // Sort GPUs so primary physical discrete GPU is always gpus[0] and virtual adapters are last
    sort_gpus_by_priority(&mut gpus);

    let npu_name = cim
        .npu_name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let npu_vendor = infer_npu_vendor(npu_name.as_deref(), &cpu_vendor);

    let os_version = if !cim.os_version.trim().is_empty() {
        cim.os_version
    } else {
        format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH)
    };

    let detected_runtimes = detect_installed_runtimes();
    let (recommended_framework, recommended_model_tier) =
        recommend_framework_and_tier(&cpu_vendor, ram_gb, &gpus, npu_vendor.as_deref());
    let enabled_compile_features = crate::ai_backends::enabled_features();

    SystemHardwareReport {
        cpu_name,
        cpu_vendor,
        cpu_cores,
        ram_gb,
        gpus,
        npu_name,
        npu_vendor,
        os_version,
        detected_runtimes,
        recommended_framework,
        recommended_model_tier,
        enabled_compile_features,
    }
}

/// Live hardware probe returning the flattened `DetectedHardware` contract.
#[allow(dead_code)]
pub fn detect_hardware() -> DetectedHardware {
    DetectedHardware::from_report(&detect_system_hardware())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_recommend_amd_ryzen_ai_laptop() {
        let gpus = vec![GpuDeviceInfo {
            name: "AMD Radeon 780M Graphics".to_string(),
            vendor: "AMD".to_string(),
            vram_mb: 2048,
        }];
        let (fw, tier) = recommend_framework_and_tier("AMD", 16.0, &gpus, Some("AMD"));
        assert_eq!(fw, "LEMONADE_AMD");
        assert_eq!(tier, "4B");

        let (fw_32, tier_32) = recommend_framework_and_tier("AMD", 32.0, &gpus, Some("AMD"));
        assert_eq!(fw_32, "LEMONADE_AMD");
        assert_eq!(tier_32, "8B");
    }

    #[test]
    fn test_recommend_nvidia_cuda_beats_igpu() {
        let gpus = vec![
            GpuDeviceInfo {
                name: "Intel(R) UHD Graphics".to_string(),
                vendor: "Intel".to_string(),
                vram_mb: 1024,
            },
            GpuDeviceInfo {
                name: "NVIDIA GeForce RTX 4060 Laptop GPU".to_string(),
                vendor: "NVIDIA".to_string(),
                vram_mb: 8192,
            },
        ];
        let (fw, tier) = recommend_framework_and_tier("Intel", 16.0, &gpus, None);
        assert_eq!(fw, "CUDA_NVIDIA");
        assert_eq!(tier, "8B");

        let gpus_4gb = vec![GpuDeviceInfo {
            name: "NVIDIA GeForce GTX 1650".to_string(),
            vendor: "NVIDIA".to_string(),
            vram_mb: 4096,
        }];
        let (fw4, tier4) = recommend_framework_and_tier("Intel", 8.0, &gpus_4gb, None);
        assert_eq!(fw4, "CUDA_NVIDIA");
        assert_eq!(tier4, "4B");
    }

    #[test]
    fn test_recommend_intel_openvino_with_npu_or_arc() {
        let gpus = vec![GpuDeviceInfo {
            name: "Intel(R) Arc(TM) Graphics".to_string(),
            vendor: "Intel".to_string(),
            vram_mb: 2048,
        }];
        let (fw, tier) = recommend_framework_and_tier("Intel", 16.0, &gpus, Some("Intel"));
        assert_eq!(fw, "OPENVINO_INTEL");
        assert_eq!(tier, "4B");

        let (fw_8g, tier_8g) = recommend_framework_and_tier("Intel", 8.0, &gpus, None);
        assert_eq!(fw_8g, "OPENVINO_INTEL");
        assert_eq!(tier_8g, "1.5B");
    }

    #[test]
    fn test_recommend_cloud_only_on_low_spec_cpu_only() {
        let gpus = vec![GpuDeviceInfo {
            name: "Microsoft Basic Display Adapter".to_string(),
            vendor: "Microsoft".to_string(),
            vram_mb: 256,
        }];
        let (fw, tier) = recommend_framework_and_tier("Intel", 4.0, &gpus, None);
        assert_eq!(fw, "CLOUD_ONLY");
        assert_eq!(tier, "1.5B");

        let (fw_arm, tier_arm) = recommend_framework_and_tier("Unknown", 8.0, &gpus, None);
        assert_eq!(fw_arm, "CLOUD_ONLY");
        assert_eq!(tier_arm, "1.5B");
    }

    #[test]
    fn test_detected_hardware_from_report_mapping() {
        let report = SystemHardwareReport {
            cpu_name: "AMD Ryzen 7 8845HS".to_string(),
            cpu_vendor: "AMD".to_string(),
            cpu_cores: 8,
            ram_gb: 16.0,
            gpus: vec![GpuDeviceInfo {
                name: "AMD Radeon 780M Graphics".to_string(),
                vendor: "AMD".to_string(),
                vram_mb: 2048,
            }],
            npu_name: Some("AMD IPU Device".to_string()),
            npu_vendor: Some("AMD".to_string()),
            os_version: "Windows 11 (10.0.26100)".to_string(),
            detected_runtimes: vec!["lemonade".to_string()],
            recommended_framework: "LEMONADE_AMD".to_string(),
            recommended_model_tier: "4B".to_string(),
            enabled_compile_features: vec!["ai-lemonade".to_string()],
        };

        let hw = DetectedHardware::from_report(&report);
        assert_eq!(hw.cpu, "AMD Ryzen 7 8845HS");
        assert_eq!(hw.gpu_vendor, "AMD");
        assert_eq!(hw.vram_gb, 2.0);
        assert_eq!(hw.npu, "AMD IPU Device");
        assert_eq!(hw.npu_vendor, "AMD");
        assert_eq!(hw.recommended_framework, "LEMONADE_AMD");
        assert_eq!(hw.recommended_tier, "4B");
        assert!(hw.rust_backend.contains("FerroDesk"));
        assert_eq!(hw.available_runtimes, vec!["lemonade".to_string()]);
    }

    #[test]
    fn test_gpu_priority_sorting_and_virtual_adapter_filtering() {
        let mut gpus = vec![
            GpuDeviceInfo {
                name: "extension Graphics Adapter".to_string(),
                vendor: "Actions Microelectronics Co., Ltd.".to_string(),
                vram_mb: 0,
            },
            GpuDeviceInfo {
                name: "Meta Virtual Monitor".to_string(),
                vendor: "Meta Inc.".to_string(),
                vram_mb: 0,
            },
            GpuDeviceInfo {
                name: "AMD Radeon(TM) Graphics".to_string(),
                vendor: "AMD".to_string(),
                vram_mb: 512,
            },
            GpuDeviceInfo {
                name: "NVIDIA GeForce RTX 3080".to_string(),
                vendor: "NVIDIA".to_string(),
                vram_mb: 10240,
            },
        ];

        assert!(is_virtual_display_adapter(&gpus[0]));
        assert!(is_virtual_display_adapter(&gpus[1]));
        assert!(!is_virtual_display_adapter(&gpus[2]));
        assert!(!is_virtual_display_adapter(&gpus[3]));

        sort_gpus_by_priority(&mut gpus);
        assert_eq!(gpus[0].name, "NVIDIA GeForce RTX 3080");
        assert_eq!(gpus[1].name, "AMD Radeon(TM) Graphics");
        assert!(is_virtual_display_adapter(&gpus[2]));
        assert!(is_virtual_display_adapter(&gpus[3]));
    }
}
