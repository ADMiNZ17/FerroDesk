# FerroDesk — NVIDIA CUDA Worker Setup (Windows PowerShell 5.1, Python 3.12, CUDA 12.6)
# Installs PyTorch CUDA 12.6 + FastAPI/Uvicorn + ONNX Runtime GPU in Automation\cuda_worker\.venv
# Optionally downloads Xenova/multilingual-e5-small ONNX model with -DownloadOnnxModel.

param(
    [switch]$Recreate,
    [switch]$DownloadOnnxModel
)

$ErrorActionPreference = "Stop"
$WorkerDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$VenvDir = Join-Path $WorkerDir ".venv"
$VenvPython = Join-Path $VenvDir "Scripts\python.exe"
$ModelDir = Join-Path $WorkerDir "models\multilingual-e5-small"
Set-Location $WorkerDir

Write-Host "=== FerroDesk NVIDIA CUDA Worker Setup ===" -ForegroundColor Cyan

# 1. Verify NVIDIA GPU & driver via nvidia-smi
$NvidiaSmi = Get-Command "nvidia-smi" -ErrorAction SilentlyContinue
if (-not $NvidiaSmi) {
    Write-Error "nvidia-smi not found on PATH. Please install the NVIDIA Game Ready / Studio driver first."
    exit 1
}

Write-Host "Checking NVIDIA GPU via nvidia-smi ..." -ForegroundColor Cyan
$GpuInfo = & nvidia-smi --query-gpu=name,driver_version,memory.total,memory.free --format=csv,noheader
if ($LASTEXITCODE -ne 0) {
    Write-Error "nvidia-smi failed (exit code $LASTEXITCODE). Ensure an NVIDIA CUDA GPU is active."
    exit 1
}
Write-Host "Detected GPU: $GpuInfo" -ForegroundColor Green

# 2. Verify 64-bit Python 3.12 via py -3.12 (fallback to python if 3.12 x64)
$PyLauncher = $null
$PyArgs = @()

$PyCmd = Get-Command "py" -ErrorAction SilentlyContinue
if ($PyCmd) {
    $CheckOut = & py -3.12 -c "import sys, struct; assert sys.version_info[:2] == (3, 12); assert struct.calcsize('P') * 8 == 64; print(sys.executable)" 2>$null
    if ($LASTEXITCODE -eq 0 -and $CheckOut) {
        $PyLauncher = "py"
        $PyArgs = @("-3.12")
        Write-Host "Using Python 3.12 (64-bit): $CheckOut" -ForegroundColor Green
    }
}

if (-not $PyLauncher) {
    $FallbackPy = Get-Command "python" -ErrorAction SilentlyContinue
    if ($FallbackPy) {
        $CheckOut = & python -c "import sys, struct; assert sys.version_info[:2] == (3, 12); assert struct.calcsize('P') * 8 == 64; print(sys.executable)" 2>$null
        if ($LASTEXITCODE -eq 0 -and $CheckOut) {
            $PyLauncher = "python"
            $PyArgs = @()
            Write-Host "Using Python 3.12 (64-bit): $CheckOut" -ForegroundColor Green
        }
    }
}

if (-not $PyLauncher) {
    Write-Error "64-bit Python 3.12 is required (py -3.12 not found). Install Python 3.12 (64-bit) from python.org and re-run."
    exit 1
}

# 3. Create (or reuse) .venv
if ($Recreate -and (Test-Path $VenvDir)) {
    Write-Host "Removing existing .venv (-Recreate specified) ..." -ForegroundColor Yellow
    Remove-Item -Recurse -Force $VenvDir
}

if (-not (Test-Path $VenvPython)) {
    Write-Host "Creating Python 3.12 virtual environment in $VenvDir ..." -ForegroundColor Cyan
    & $PyLauncher @PyArgs -m venv $VenvDir
    if ($LASTEXITCODE -ne 0) {
        Write-Error "Failed to create Python virtual environment."
        exit 1
    }
} else {
    Write-Host "Reusing existing .venv at $VenvDir" -ForegroundColor Yellow
}

# 4. Install PyTorch CUDA 12.6 + requirements.txt
Write-Host "Upgrading pip ..." -ForegroundColor Cyan
& $VenvPython -m pip install --upgrade pip
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "Installing PyTorch CUDA 12.6 wheel (cu126) ..." -ForegroundColor Cyan
& $VenvPython -m pip install torch --index-url https://download.pytorch.org/whl/cu126
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "Installing requirements.txt (onnxruntime-gpu, tokenizers, numpy, fastapi, uvicorn) ..." -ForegroundColor Cyan
& $VenvPython -m pip install -r (Join-Path $WorkerDir "requirements.txt")
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# 5. Optional multilingual-e5-small ONNX download
if ($DownloadOnnxModel) {
    New-Item -ItemType Directory -Force -Path $ModelDir | Out-Null
    $OnnxPath = Join-Path $ModelDir "model_quantized.onnx"
    $TokPath = Join-Path $ModelDir "tokenizer.json"

    if (-not (Test-Path $OnnxPath)) {
        Write-Host "Downloading multilingual-e5-small INT8 ONNX model (~118 MB) ..." -ForegroundColor Cyan
        curl.exe -fL -o $OnnxPath "https://huggingface.co/Xenova/multilingual-e5-small/resolve/main/onnx/model_quantized.onnx"
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
    if (-not (Test-Path $TokPath)) {
        Write-Host "Downloading tokenizer.json ..." -ForegroundColor Cyan
        curl.exe -fL -o $TokPath "https://huggingface.co/Xenova/multilingual-e5-small/resolve/main/tokenizer.json"
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }
}

# 6. Run live CUDA verification check
Write-Host "Verifying PyTorch CUDA + cuda_server.py --check ..." -ForegroundColor Green
& $VenvPython (Join-Path $WorkerDir "cuda_server.py") --check
if ($LASTEXITCODE -ne 0) {
    Write-Error "CUDA worker verification failed."
    exit $LASTEXITCODE
}

Write-Host "FerroDesk NVIDIA CUDA Worker is ready! Start with: .\.venv\Scripts\python.exe cuda_server.py" -ForegroundColor Green
