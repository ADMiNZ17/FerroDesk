# ADMNZ SSM — Lightweight XDNA 1 NPU ONNX Worker Setup (Zero PyTorch)
# Uses Xenova/multilingual-e5-small (INT8 ONNX, ~118 MB, Malay + English)
# Automatically uses AMD Ryzen AI VitisAIExecutionProvider when installed.

$ErrorActionPreference = "Stop"
$WorkerDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$ModelDir = Join-Path $WorkerDir "models\multilingual-e5-small"
New-Item -ItemType Directory -Force -Path $ModelDir | Out-Null
Set-Location $WorkerDir

Write-Host "Creating lightweight Python .venv (zero PyTorch) in $WorkerDir ..." -ForegroundColor Cyan
python -m venv .venv

Write-Host "Installing onnxruntime, tokenizers, numpy (~35 MB) ..." -ForegroundColor Cyan
.\.venv\Scripts\python.exe -m pip install --upgrade pip
.\.venv\Scripts\python.exe -m pip install -r requirements.txt

$OnnxPath = Join-Path $ModelDir "model_quantized.onnx"
$TokPath = Join-Path $ModelDir "tokenizer.json"

if (-not (Test-Path $OnnxPath)) {
  Write-Host "Downloading multilingual-e5-small INT8 ONNX model (~118 MB) ..." -ForegroundColor Cyan
  curl.exe -fL -o $OnnxPath "https://huggingface.co/Xenova/multilingual-e5-small/resolve/main/onnx/model_quantized.onnx"
}

if (-not (Test-Path $TokPath)) {
  Write-Host "Downloading tokenizer.json ..." -ForegroundColor Cyan
  curl.exe -fL -o $TokPath "https://huggingface.co/Xenova/multilingual-e5-small/resolve/main/tokenizer.json"
}

Write-Host "Verifying XDNA 1 NPU / ONNX worker ..." -ForegroundColor Green
.\.venv\Scripts\python.exe npu_server.py --check
