"""
FerroDesk — Hybrid XDNA 1 NPU ONNX Microservice (Zero PyTorch)
Model  : Xenova/multilingual-e5-small (INT8 ONNX, Malay + English)
NPU    : Static INT8 QDQ Gemm prototype head on AMD Ryzen AI XDNA 1 NPU 0 (VitisAI EP)
Host   : http://127.0.0.1:13306
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Dict, List, Tuple

import numpy as np
import onnxruntime as ort
from tokenizers import Tokenizer

HOST = "127.0.0.1"
PORT = 13306
WORKER_DIR = Path(__file__).resolve().parent
MODEL_DIR = WORKER_DIR / "models" / "multilingual-e5-small"
ONNX_PATH = MODEL_DIR / "model_quantized.onnx"
TOKENIZER_PATH = MODEL_DIR / "tokenizer.json"
NPU_HEAD_PATH = MODEL_DIR / "npu_classifier_x1_qdq.onnx"
CACHE_DIR = WORKER_DIR / "vaip_cache"
MODEL_ID = "Xenova/multilingual-e5-small (INT8 + X1 NPU)"

# Auto-populate RYZEN_AI_INSTALLATION_PATH if installed in default location
if not os.environ.get("RYZEN_AI_INSTALLATION_PATH"):
    _root = Path(r"C:\Program Files\RyzenAI")
    if _root.is_dir():
        _vers = sorted(
            [p for p in _root.iterdir() if p.is_dir() and (p / "quicktest").is_dir()],
            reverse=True,
        )
        if _vers:
            os.environ["RYZEN_AI_INSTALLATION_PATH"] = str(_vers[0])

# Bilingual (English + Bahasa Melayu) prototypes for ChatBot semantic intent routing (11 intents)
INTENT_PROTOTYPES: Dict[str, List[str]] = {
    "greeting_smalltalk": [
        "Hi hello good morning hey how are you doing today",
        "Hai selamat pagi apa khabar sihat ke hari ini terima kasih",
        "Thanks bye nice talking to you",
    ],
    "weather_time": [
        "What is the weather today what time is it what day is today",
        "Cuaca hari ini macam mana pukul berapa sekarang hari apa hari ini",
    ],
    "revenue_forecast": [
        "Forecast next 30 90 180 day revenue projection conservative baseline optimistic scenarios",
        "Ramalan hasil pendapatan 30 90 180 hari akan datang senario konservatif asas optimistik",
    ],
    "cashflow_summary": [
        "Summarize my cashflow gross income expenses net profit margin allowable OpEx this year",
        "Ringkasan aliran tunai pendapatan kasar perbelanjaan keuntungan bersih margin Form B",
    ],
    "unpaid_invoices": [
        "Show unpaid overdue pending invoices receivables who owes me money",
        "Senarai invois belum dibayar tertunggak akaun belum terima siapa hutang",
    ],
    "top_clients": [
        "Analyze top clients customer concentration risk revenue per customer key accounts diversify",
        "Analisis pelanggan utama risiko kebergantungan pelanggan akaun utama bil tertinggi",
    ],
    "quotations_pipeline": [
        "Quotation approval conversion rate pending QT pipeline local orders service orders",
        "Sebut harga QT kadar penukaran lulus pesanan tempatan LO pesanan servis SO",
    ],
    "fixed_assets_ca": [
        "Fixed assets register depreciation LHDN Schedule 3 Capital Allowance IA AA ICT computers equipment",
        "Optimize allowable expenses Section 33 vs Schedule 3 Capital Allowance fixed asset write-off",
        "Aset tetap susut nilai Elaun Modal Jadual 3 komputer peralatan pejabat tuntutan cukai",
    ],
    "tcc_readiness": [
        "Check Malaysia LHDN TCC Tax Compliance Certificate readiness status Form B CP500 MyInvois",
        "Prioritized 10-step action checklist reach 100% TCC readiness 7-year receipt audit archive",
        "Semak status TCC dan Form B sijil pematuhan cukai LHDN senarai semak resit 7 tahun",
    ],
    "executive_plan": [
        "Build a comprehensive 6-month executive business plan strategy roadmap growth recommendations",
        "Bina pelan perniagaan eksekutif 6 bulan strategi pertumbuhan cadangan menyeluruh syarikat",
    ],
    "general_overview": [
        "Give me a quick business overview status summary dashboard snapshot",
        "Berikan ringkasan ringkas keseluruhan prestasi perniagaan status syarikat",
    ],
}

# Malaysia LHDN Form B tax category prototypes (13 categories)
CATEGORY_PROTOTYPES: List[Tuple[str, str, List[str]]] = [
    ("INC_HARDWARE", "INFLOW", [
        "laptop battery replacement screen RAM SSD speaker hardware parts sale",
        "jualan komponen bateri laptop skrin perkakasan komputer elektronik",
    ]),
    ("INC_SERVICE", "INFLOW", [
        "computer repair service fee diagnostics installation maintenance software consulting",
        "upah servis baiki komputer pemasangan diagnostik penyelenggaraan IT",
    ]),
    ("INC_OTHER", "INFLOW", [
        "grant rebate interest refund miscellaneous other business income",
        "geran rebat pulangan pendapatan lain perniagaan",
    ]),
    ("EXP_COGS", "OUTFLOW", [
        "buy ASUS battery supplier stock spare parts inventory purchase Shopee Lazada",
        "beli bateri stok alat ganti pembekal komponen untuk pesanan pelanggan",
    ]),
    ("EXP_SUBCON", "OUTFLOW", [
        "subcontractor outsourced technician freelance labor helper wages",
        "subkontraktor upah juruteknik luar pekerja sambilan",
    ]),
    ("EXP_RENT_UTIL", "OUTFLOW", [
        "office rent workspace studio TNB electricity water internet Unifi phone bill utilities",
        "sewa pejabat bil elektrik TNB air internet Unifi telefon utiliti",
    ]),
    ("EXP_SOFTWARE", "OUTFLOW", [
        "software subscription cloud hosting domain Google Workspace OpenAI Gemini API",
        "langganan perisian hosting awan domain API AI Microsoft Adobe",
    ]),
    ("EXP_TRANSPORT", "OUTFLOW", [
        "Shell Petronas petrol fuel diesel toll Touch n Go Grab parking courier J&T Poslaju delivery",
        "minyak petrol tol parkir kurier penghantaran pos perjalanan kerja",
    ]),
    ("EXP_MARKETING", "OUTFLOW", [
        "Facebook ads Google ads TikTok promotion flyer banner marketing website",
        "iklan pemasaran promosi risalah sepanduk media sosial",
    ]),
    ("EXP_PROF_FEE", "OUTFLOW", [
        "SSM renewal accounting bookkeeping tax agent legal audit secretarial fee",
        "pembaharuan SSM akauntan ejen cukai guaman audit yuran profesional",
    ]),
    ("EXP_ASSET_CAPEX", "OUTFLOW", [
        "buy new laptop workstation printer soldering station oscilloscope 3D printer tool equipment",
        "beli komputer riba mesin cetak peralatan pejabat aset tetap modal",
    ]),
    ("EXP_DRAWINGS", "OUTFLOW", [
        "owner personal withdrawal drawings grocery family makan transfer to self",
        "pengeluaran peribadi pemilik barang dapur makan keluarga kegunaan sendiri",
    ]),
    ("EXP_PENALTY", "OUTFLOW", [
        "LHDN late penalty SSM compound traffic saman fine",
        "denda lewat LHDN kompaun SSM saman trafik penalti",
    ]),
]

DEEP_TRIGGER_KEYWORDS = {
    "plan", "comprehensive", "executive", "compare", "scenario", "scenarios",
    "concentration", "risk", "optimize", "optimise", "strategy", "checklist",
    "roadmap", "analyze", "analyse", "detailed", "breakdown", "6-month", "6 month",
    "pelan", "menyeluruh", "banding", "bandingkan", "senario", "risiko",
    "strategi", "langkah", "keutamaan", "optimum", "eksekutif",
}

EXECUTIVE_ORDER = [
    "revenue_forecast",
    "top_clients",
    "cashflow_summary",
    "unpaid_invoices",
    "quotations_pipeline",
    "fixed_assets_ca",
    "tcc_readiness",
]


def split_into_clauses(text: str) -> List[str]:
    """Decomposes a complex multi-part prompt into meaningful analytical clauses."""
    raw_parts = re.split(r"[.!?;:\n]+|,\s+(?=(?:compare|analyze|analyse|explain|list|check|show|summarize|summarise|and|dan|banding|analisis|terangkan|senaraikan|semak)\b)|\s+(?:and|dan)\s+(?=(?:list|explain|compare|analyze|analyse|check|show|summarize|terangkan|senaraikan|semak|banding)\b)", text.strip(), flags=re.IGNORECASE)
    cleaned: List[str] = []
    for part in raw_parts:
        p = part.strip(" ,;:-")
        if not p:
            continue
        if len(p.split()) < 3 and cleaned:
            cleaned[-1] = f"{cleaned[-1]}, {p}"
        else:
            cleaned.append(p)
    if not cleaned:
        return [text.strip()]
    return cleaned[:8]


class NpuOnnxEngine:
    def __init__(self) -> None:
        if not ONNX_PATH.is_file() or not TOKENIZER_PATH.is_file():
            raise FileNotFoundError(
                f"Model files missing in {MODEL_DIR}. Run npu_worker\\setup_npu.ps1 first."
            )

        self.available_providers = ort.get_available_providers()
        self.ryzen_ai_detected = bool(
            os.environ.get("RYZEN_AI_INSTALLATION_PATH")
            or Path(r"C:\Program Files\RyzenAI").is_dir()
        )

        # 1) Embedding backbone on CPU (0% GPU, dynamic sequence length)
        cpu_opts = ort.SessionOptions()
        cpu_opts.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_ALL
        cpu_opts.intra_op_num_threads = 2
        cpu_opts.inter_op_num_threads = 1
        self.session = ort.InferenceSession(
            str(ONNX_PATH),
            sess_options=cpu_opts,
            providers=["CPUExecutionProvider"],
        )
        self.input_names = {inp.name for inp in self.session.get_inputs()}

        self.tokenizer = Tokenizer.from_file(str(TOKENIZER_PATH))
        if hasattr(self.tokenizer, "enable_truncation"):
            self.tokenizer.enable_truncation(max_length=128)
        if hasattr(self.tokenizer, "enable_padding"):
            self.tokenizer.enable_padding(pad_id=1, pad_token="<pad>")

        self.model_size_mb = round(ONNX_PATH.stat().st_size / (1024 * 1024), 1)
        self.intent_names = list(INTENT_PROTOTYPES.keys())
        self.cat_meta = [(c, ft) for (c, ft, _p) in CATEGORY_PROTOTYPES]

        # 2) Hardware XDNA 1 NPU QDQ Gemm classifier head (target: X1, power-of-two scales)
        self.npu_session = None
        self.active_provider = "CPUExecutionProvider"
        self.npu_hardware_active = False

        if (
            "VitisAIExecutionProvider" in self.available_providers
            and NPU_HEAD_PATH.is_file()
        ):
            try:
                CACHE_DIR.mkdir(parents=True, exist_ok=True)
                vopts = ort.SessionOptions()
                vopts.log_severity_level = 3
                install_dir = os.environ.get(
                    "RYZEN_AI_INSTALLATION_PATH", r"C:\Program Files\RyzenAI\1.9.0"
                )
                xclbin_file = os.path.join(
                    install_dir, "voe-4.0-win_amd64", "xclbins", "phoenix", "4x4.xclbin"
                )
                sess = ort.InferenceSession(
                    str(NPU_HEAD_PATH),
                    sess_options=vopts,
                    providers=["VitisAIExecutionProvider", "CPUExecutionProvider"],
                    provider_options=[
                        {
                            "target": "X1",
                            "xlnx_enable_py3_round": 0,
                            "xclbin": xclbin_file,
                            "cacheDir": str(CACHE_DIR),
                            "cacheKey": "ferrodesk_x1_gemm_v2",
                        },
                        {},
                    ],
                )
                if "VitisAIExecutionProvider" in sess.get_providers():
                    self.npu_session = sess
                    self.active_provider = "VitisAIExecutionProvider"
                    self.npu_hardware_active = True
                    dummy = np.zeros((1, 384), dtype=np.float32)
                    self.npu_session.run(None, {"embedding": dummy})
            except Exception:
                self.npu_session = None

        self._build_prototypes()

    def embed(self, text: str, prefix: str = "query: ") -> np.ndarray:
        enc = self.tokenizer.encode(f"{prefix}{text.strip()}")
        ids = np.array([enc.ids[:128]], dtype=np.int64)
        amask = np.array([enc.attention_mask[:128]], dtype=np.int64)
        feed = {"input_ids": ids, "attention_mask": amask}
        if "token_type_ids" in self.input_names:
            feed["token_type_ids"] = np.zeros_like(ids, dtype=np.int64)

        outputs = self.session.run(None, feed)
        token_embs = outputs[0]
        mask = amask[:, :, None].astype(np.float32)
        pooled = (token_embs * mask).sum(axis=1) / np.clip(mask.sum(axis=1), 1e-6, None)
        vec = pooled[0].astype(np.float32)
        norm = float(np.linalg.norm(vec))
        return vec / norm if norm > 1e-9 else vec

    def _build_prototypes(self) -> None:
        self.intent_vecs: List[Tuple[str, np.ndarray]] = []
        for intent, phrases in INTENT_PROTOTYPES.items():
            vecs = np.stack([self.embed(p, prefix="passage: ") for p in phrases], axis=0)
            avg = vecs.mean(axis=0)
            n = float(np.linalg.norm(avg))
            self.intent_vecs.append((intent, avg / n if n > 1e-9 else avg))

        self.category_vecs: List[Tuple[str, str, np.ndarray]] = []
        for code, flow_type, phrases in CATEGORY_PROTOTYPES:
            vecs = np.stack([self.embed(p, prefix="passage: ") for p in phrases], axis=0)
            avg = vecs.mean(axis=0)
            n = float(np.linalg.norm(avg))
            self.category_vecs.append((code, flow_type, avg / n if n > 1e-9 else avg))

    def _score_all(self, q_vec: np.ndarray) -> np.ndarray:
        if self.npu_session is not None:
            inp = q_vec.reshape(1, 384).astype(np.float32)
            out = self.npu_session.run(None, {"embedding": inp})[0]
            return out[0, :]
        int_scores = [float(np.dot(q_vec, v)) for _, v in self.intent_vecs]
        cat_scores = [float(np.dot(q_vec, v)) for _, _, v in self.category_vecs]
        return np.array(int_scores + cat_scores, dtype=np.float32)

    @staticmethod
    def _to_conf(raw_score: float) -> float:
        return round(max(0.0, min(1.0, (raw_score - 0.65) / 0.25)), 3)

    def health_dict(self) -> dict:
        if self.npu_hardware_active:
            msg = "AMD XDNA 1 NPU 0 active via VitisAIExecutionProvider (Multi-Pass QDQ Gemm, 0% GPU)."
        elif self.ryzen_ai_detected:
            msg = "Ryzen AI installed; run build_x1_npu_head.py to compile XDNA 1 NPU head (0% GPU)."
        else:
            msg = "ONNX INT8 active (0% GPU, low RAM). Install AMD Ryzen AI Software to bind NPU 0 via VitisAI EP."

        return {
            "online": True,
            "model_ready": True,
            "smollm2_ready": (WORKER_DIR / "models" / "smollm2-135m-instruct" / "backbone_int8.onnx").is_file()
            and (WORKER_DIR / "models" / "smollm2-135m-instruct" / "lm_head_meta.json").is_file(),
            "provider": self.active_provider,
            "npu_hardware_active": self.npu_hardware_active,
            "available_providers": self.available_providers,
            "model_id": MODEL_ID if self.npu_hardware_active else "Xenova/multilingual-e5-small (INT8 ONNX)",
            "model_size_mb": self.model_size_mb,
            "ryzen_ai_detected": self.ryzen_ai_detected,
            "python_path": sys.executable,
            "message": msg,
        }

    def classify_intent(self, text: str) -> dict:
        t0 = time.perf_counter()
        q = self.embed(text, prefix="query: ")
        n_int = len(self.intent_names)
        scores = self._score_all(q)[:n_int]
        best_idx = int(np.argmax(scores))
        best_intent = self.intent_names[best_idx]
        best_score = float(scores[best_idx])
        elapsed_ms = round((time.perf_counter() - t0) * 1000.0, 2)
        return {
            "intent": best_intent,
            "confidence": self._to_conf(best_score),
            "raw_score": round(best_score, 4),
            "provider": self.active_provider,
            "npu_hardware_active": self.npu_hardware_active,
            "latency_ms": elapsed_ms,
        }

    def deliberate(self, text: str) -> dict:
        """
        Adaptive Multi-Pass Deliberative Reasoning on XDNA 1 NPU 0:
        - Splits complex prompts into clauses
        - Runs Pass 0 (full prompt) + Pass 1..K (per clause) on XDNA 1 NPU
        - Activates all high-confidence analytical dimensions for deep synthesis
        """
        t0 = time.perf_counter()
        n_int = len(self.intent_names)
        clauses = split_into_clauses(text)
        lower_text = text.lower()
        words = set(re.findall(r"[a-z0-9-]+", lower_text))
        has_deep_cue = bool(words & DEEP_TRIGGER_KEYWORDS) or len(clauses) >= 2 or len(text.split()) >= 16

        # Pass 0: Full-prompt global score
        full_vec = self.embed(text, prefix="query: ")
        full_scores = self._score_all(full_vec)[:n_int]
        full_best_idx = int(np.argmax(full_scores))
        primary_intent = self.intent_names[full_best_idx]
        primary_raw = float(full_scores[full_best_idx])
        npu_passes = 1

        # Quick path: greeting / weather / short single-clause lookup without deep cues
        if not has_deep_cue or primary_intent in ("greeting_smalltalk", "weather_time"):
            if len(clauses) == 1 and not (words & DEEP_TRIGGER_KEYWORDS):
                elapsed_ms = round((time.perf_counter() - t0) * 1000.0, 2)
                return {
                    "mode": "quick",
                    "primary_intent": primary_intent,
                    "activated_intents": [
                        {
                            "intent": primary_intent,
                            "confidence": self._to_conf(primary_raw),
                            "raw_score": round(primary_raw, 4),
                            "matched_clause": text.strip()[:120],
                        }
                    ],
                    "clause_trace": [
                        {
                            "clause": text.strip()[:120],
                            "intent": primary_intent,
                            "confidence": self._to_conf(primary_raw),
                        }
                    ],
                    "npu_passes": npu_passes,
                    "provider": self.active_provider,
                    "npu_hardware_active": self.npu_hardware_active,
                    "latency_ms": elapsed_ms,
                }

        # Deep Multi-Pass Deliberation: run XDNA 1 NPU across every clause
        best_per_intent: Dict[str, Tuple[float, str]] = {}
        clause_trace: List[dict] = []

        for cl in clauses:
            c_vec = self.embed(cl, prefix="query: ")
            c_scores = self._score_all(c_vec)[:n_int]
            npu_passes += 1

            c_best_idx = int(np.argmax(c_scores))
            c_intent = self.intent_names[c_best_idx]
            c_raw = float(c_scores[c_best_idx])
            clause_trace.append(
                {
                    "clause": cl[:120],
                    "intent": c_intent,
                    "confidence": self._to_conf(c_raw),
                }
            )

            # Record top-2 high-scoring analytical dimensions from each clause
            ranked_idxs = np.argsort(c_scores)[::-1]
            for rank_pos, idx in enumerate(ranked_idxs[:2]):
                iname = self.intent_names[int(idx)]
                sc = float(c_scores[int(idx)])
                if iname in ("greeting_smalltalk", "weather_time", "general_overview"):
                    continue
                thresh = 0.77 if rank_pos == 0 else 0.83
                if sc >= thresh:
                    prev = best_per_intent.get(iname)
                    if prev is None or sc > prev[0]:
                        best_per_intent[iname] = (sc, cl[:120])

        # Check if executive_plan was triggered -> ensure all 4 core business plan pillars are covered
        exec_triggered = (
            primary_intent == "executive_plan"
            or "executive_plan" in best_per_intent
            or ("plan" in words or "pelan" in words or "comprehensive" in words)
        )
        if exec_triggered:
            for pillar in ("revenue_forecast", "top_clients", "fixed_assets_ca", "tcc_readiness"):
                if pillar not in best_per_intent:
                    idx = self.intent_names.index(pillar)
                    best_per_intent[pillar] = (float(full_scores[idx]), "Executive plan core pillar")

        # Also boost specific analytical dimensions if global score is high
        for pillar in EXECUTIVE_ORDER:
            idx = self.intent_names.index(pillar)
            gsc = float(full_scores[idx])
            if gsc >= 0.835 and pillar not in best_per_intent:
                best_per_intent[pillar] = (gsc, "Full-prompt cross-check")

        # Order activated analytical sections logically
        ordered: List[dict] = []
        for name in EXECUTIVE_ORDER:
            if name in best_per_intent:
                sc, cl = best_per_intent[name]
                ordered.append(
                    {
                        "intent": name,
                        "confidence": self._to_conf(sc),
                        "raw_score": round(sc, 4),
                        "matched_clause": cl,
                    }
                )

        if not ordered:
            ordered.append(
                {
                    "intent": primary_intent,
                    "confidence": self._to_conf(primary_raw),
                    "raw_score": round(primary_raw, 4),
                    "matched_clause": text.strip()[:120],
                }
            )

        mode = "deep" if (len(ordered) >= 2 or exec_triggered) else "quick"
        elapsed_ms = round((time.perf_counter() - t0) * 1000.0, 2)
        return {
            "mode": mode,
            "primary_intent": "executive_plan" if exec_triggered else ordered[0]["intent"],
            "activated_intents": ordered,
            "clause_trace": clause_trace,
            "npu_passes": npu_passes,
            "provider": self.active_provider,
            "npu_hardware_active": self.npu_hardware_active,
            "latency_ms": elapsed_ms,
        }

    def categorize_cashflow(self, description: str, flow_type_filter: str | None = None) -> dict:
        t0 = time.perf_counter()
        q = self.embed(description, prefix="query: ")
        n_int = len(self.intent_names)
        n_cat = len(self.cat_meta)
        scores = self._score_all(q)[n_int : n_int + n_cat]

        best_code = "EXP_COGS"
        best_flow = "OUTFLOW"
        best_score = -1.0
        for idx, (code, flow_type) in enumerate(self.cat_meta):
            if flow_type_filter and flow_type != flow_type_filter:
                continue
            sc = float(scores[idx])
            if sc > best_score:
                best_score = sc
                best_code = code
                best_flow = flow_type

        elapsed_ms = round((time.perf_counter() - t0) * 1000.0, 2)
        return {
            "code": best_code,
            "flow_type": best_flow,
            "confidence": self._to_conf(best_score),
            "raw_score": round(best_score, 4),
            "provider": self.active_provider,
            "latency_ms": elapsed_ms,
        }

    def benchmark(self, iterations: int = 12) -> dict:
        iters = max(1, min(500, int(iterations)))
        samples = [
            "Forecast next 90 day revenue and unpaid invoices",
            "Ringkasan aliran tunai dan status Form B TCC",
            "Shell petrol fuel courier delivery",
            "ASUS laptop battery replacement supplier stock",
        ]
        t0 = time.perf_counter()
        if self.npu_session is not None:
            embs = [self.embed(s, prefix="query: ") for s in samples]
            for i in range(iters):
                self._score_all(embs[i % len(embs)])
        else:
            for i in range(iters):
                self.embed(samples[i % len(samples)], prefix="query: ")
        total_ms = round((time.perf_counter() - t0) * 1000.0, 2)
        avg_ms = round(total_ms / iters, 2)
        mode_lbl = "AMD XDNA 1 NPU 0 (VitisAI EP)" if self.npu_hardware_active else "ONNX INT8 CPU (0% GPU)"
        return {
            "provider": self.active_provider,
            "npu_hardware_active": self.npu_hardware_active,
            "iterations": iters,
            "total_ms": total_ms,
            "avg_ms_per_query": avg_ms,
            "message": f"Ran {iters} inferences on {mode_lbl}: avg {avg_ms} ms/query.",
        }


class SmolLm2NpuGenerator:
    """Lazy-loaded SmolLM2-135M-Instruct generator with 28.3M-param lm_head on AMD XDNA 1 NPU 0."""

    def __init__(self) -> None:
        self.model_dir = WORKER_DIR / "models" / "smollm2-135m-instruct"
        self.backbone_path = self.model_dir / "backbone_int8.onnx"
        self.tok_path = self.model_dir / "tokenizer.json"
        self.meta_path = self.model_dir / "lm_head_meta.json"
        if not self.backbone_path.is_file() or not self.meta_path.is_file():
            raise FileNotFoundError("SmolLM2-135M NPU assets not found. Run setup_smollm2_npu.py first.")

        meta = json.loads(self.meta_path.read_text(encoding="utf-8"))
        self.meta = meta
        self.tokenizer = Tokenizer.from_file(str(self.tok_path))

        # CPU INT8 backbone (0% GPU)
        bb_opts = ort.SessionOptions()
        bb_opts.intra_op_num_threads = 4
        bb_opts.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_BASIC
        self.backbone_sess = ort.InferenceSession(
            str(self.backbone_path), sess_options=bb_opts, providers=["CPUExecutionProvider"]
        )
        self.bb_inputs = list(self.backbone_sess.get_inputs())
        self.bb_input_names = {i.name for i in self.bb_inputs}
        self.bb_output_names = [o.name for o in self.backbone_sess.get_outputs()]

        # XDNA 1 NPU 0 lm_head ([1, 576] -> [1, 49152])
        self.lm_sessions: List[ort.InferenceSession] = []
        self.npu_hardware_active = False
        self.provider = "CPUExecutionProvider"
        avail = ort.get_available_providers()
        install_dir = os.environ.get("RYZEN_AI_INSTALLATION_PATH", r"C:\Program Files\RyzenAI\1.9.0")
        xclbin_file = os.path.join(install_dir, "voe-4.0-win_amd64", "xclbins", "phoenix", "4x4.xclbin")
        cache_dir = WORKER_DIR / meta.get("cache_dir", "vaip_cache_smol")
        cache_dir.mkdir(parents=True, exist_ok=True)
        cache_prefix = meta.get("cache_prefix", "smollm2_lmhead_v1")
        tile_files = meta.get("tile_files", ["lm_head_x1_qdq.onnx"])

        all_npu = True
        for idx, fname in enumerate(tile_files):
            fpath = self.model_dir / fname
            ckey = cache_prefix if len(tile_files) == 1 else f"{cache_prefix}_{idx}_v1"
            sess = None
            if "VitisAIExecutionProvider" in avail:
                try:
                    vopts = ort.SessionOptions()
                    vopts.log_severity_level = 3
                    s = ort.InferenceSession(
                        str(fpath),
                        sess_options=vopts,
                        providers=["VitisAIExecutionProvider", "CPUExecutionProvider"],
                        provider_options=[
                            {
                                "target": "X1",
                                "xlnx_enable_py3_round": 0,
                                "xclbin": xclbin_file,
                                "cacheDir": str(cache_dir),
                                "cacheKey": ckey,
                            },
                            {},
                        ],
                    )
                    if "VitisAIExecutionProvider" in s.get_providers():
                        sess = s
                except Exception:
                    sess = None
            if sess is None:
                all_npu = False
                sess = ort.InferenceSession(str(fpath), providers=["CPUExecutionProvider"])
            self.lm_sessions.append(sess)

        self.npu_hardware_active = all_npu and len(self.lm_sessions) > 0
        self.provider = "VitisAIExecutionProvider" if self.npu_hardware_active else "CPUExecutionProvider"

        # Stop token IDs (<|im_end|> and EOS)
        self.stop_ids = {0, 2}
        for st in ("<|im_end|>", "<|endoftext|>"):
            tid = self.tokenizer.token_to_id(st)
            if tid is not None:
                self.stop_ids.add(int(tid))

        # Warm up NPU lm_head once
        dummy_h = np.zeros((1, int(meta.get("hidden_size", 576))), dtype=np.float32)
        for s in self.lm_sessions:
            s.run(None, {"hidden": dummy_h})

    def _run_lm_head(self, hidden_1h: np.ndarray) -> np.ndarray:
        if len(self.lm_sessions) == 1:
            return self.lm_sessions[0].run(None, {"hidden": hidden_1h})[0][0]
        parts = [s.run(None, {"hidden": hidden_1h})[0][0] for s in self.lm_sessions]
        return np.concatenate(parts, axis=0)

    def _sample_next_token(
        self,
        logits: np.ndarray,
        generated_ids: List[int],
        temperature: float = 0.2,
        top_k: int = 40,
        rep_penalty: float = 1.15,
    ) -> int:
        adj = logits.astype(np.float32).copy()
        if generated_ids:
            for tid in set(generated_ids[-64:]):
                if 0 <= tid < adj.shape[0]:
                    if adj[tid] > 0:
                        adj[tid] /= rep_penalty
                    else:
                        adj[tid] *= rep_penalty

        if temperature <= 0.05:
            return int(np.argmax(adj))

        k = min(max(1, top_k), adj.shape[0])
        top_idx = np.argpartition(adj, -k)[-k:]
        top_vals = adj[top_idx] / float(temperature)
        top_vals -= np.max(top_vals)
        probs = np.exp(top_vals)
        probs /= np.sum(probs)
        return int(np.random.choice(top_idx, p=probs))

    def generate(
        self,
        system_prompt: str,
        user_prompt: str,
        max_new_tokens: int = 256,
        temperature: float = 0.2,
    ) -> dict:
        t0 = time.perf_counter()
        max_new = max(32, min(384, int(max_new_tokens)))

        # Encode system and user separately so we NEVER slice off <|im_start|>system or SQLite facts
        sys_ids = self.tokenizer.encode(system_prompt.strip()).ids[:520]
        usr_ids = self.tokenizer.encode(user_prompt.strip()).ids[:256]
        sys_trimmed = self.tokenizer.decode(sys_ids, skip_special_tokens=False)
        usr_trimmed = self.tokenizer.decode(usr_ids, skip_special_tokens=False)
        chat_text = (
            f"<|im_start|>system\n{sys_trimmed}<|im_end|>\n"
            f"<|im_start|>user\n{usr_trimmed}<|im_end|>\n"
            f"<|im_start|>assistant\n"
        )
        prompt_ids = self.tokenizer.encode(chat_text).ids
        input_ids = np.array([prompt_ids], dtype=np.int64)
        seq_len = input_ids.shape[1]
        attn_mask = np.ones((1, seq_len), dtype=np.int64)

        # Build initial empty KV cache dynamically from backbone input schema
        past: Dict[str, np.ndarray] = {}
        for inp in self.bb_inputs:
            if inp.name.startswith("past_key_values"):
                shape = [d if isinstance(d, int) and d > 0 else 1 for d in inp.shape]
                if len(shape) == 4:
                    shape[2] = 0
                past[inp.name] = np.zeros(shape, dtype=np.float32)

        generated: List[int] = []
        npu_dispatches = 0
        total_seen = seq_len

        for step in range(max_new):
            feed: Dict[str, np.ndarray] = {"input_ids": input_ids, "attention_mask": attn_mask}
            if "position_ids" in self.bb_input_names:
                if step == 0:
                    feed["position_ids"] = np.arange(seq_len, dtype=np.int64).reshape(1, -1)
                else:
                    feed["position_ids"] = np.array([[total_seen - 1]], dtype=np.int64)
            feed.update(past)

            outputs = self.backbone_sess.run(None, feed)
            hidden_all = outputs[0]
            # Update KV cache (outputs[1:] map to present.{i}.key/value)
            for out_name, arr in zip(self.bb_output_names[1:], outputs[1:]):
                past_name = out_name.replace("present.", "past_key_values.")
                if past_name in past:
                    past[past_name] = arr

            last_h = np.ascontiguousarray(hidden_all[:, -1, :], dtype=np.float32)  # [1, 576]
            logits = self._run_lm_head(last_h)
            npu_dispatches += len(self.lm_sessions)

            next_id = self._sample_next_token(logits, generated, temperature=temperature)
            if next_id in self.stop_ids:
                break
            generated.append(next_id)

            input_ids = np.array([[next_id]], dtype=np.int64)
            total_seen += 1
            attn_mask = np.ones((1, total_seen), dtype=np.int64)

        elapsed_s = max(time.perf_counter() - t0, 1e-6)
        reply = self.tokenizer.decode(generated, skip_special_tokens=True).strip()
        return {
            "reply": reply,
            "model_id": "SmolLM2-135M-Instruct (XDNA 1 NPU lm_head)",
            "tokens_generated": len(generated),
            "tokens_per_sec": round(len(generated) / elapsed_s, 2),
            "npu_dispatches": npu_dispatches,
            "npu_hardware_active": self.npu_hardware_active,
            "provider": self.provider,
            "latency_ms": round(elapsed_s * 1000.0, 2),
        }


ENGINE: NpuOnnxEngine | None = None
SMOL_GEN: SmolLm2NpuGenerator | None = None


def get_smollm2_generator() -> SmolLm2NpuGenerator:
    global SMOL_GEN
    if SMOL_GEN is None:
        SMOL_GEN = SmolLm2NpuGenerator()
    return SMOL_GEN


class Handler(BaseHTTPRequestHandler):
    def _send_json(self, status: int, payload: dict) -> None:
        raw = json.dumps(payload).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def _read_json(self) -> dict:
        length = int(self.headers.get("Content-Length", "0") or "0")
        if length <= 0:
            return {}
        return json.loads(self.rfile.read(length).decode("utf-8"))

    def log_message(self, format: str, *args) -> None:  # noqa: A002
        return

    def do_GET(self) -> None:  # noqa: N802
        assert ENGINE is not None
        if self.path.startswith("/health"):
            self._send_json(200, ENGINE.health_dict())
        else:
            self._send_json(404, {"error": "Not found"})

    def do_POST(self) -> None:  # noqa: N802
        assert ENGINE is not None
        try:
            body = self._read_json()
            if self.path == "/deliberate":
                text = str(body.get("text", "")).strip()
                if not text:
                    self._send_json(400, {"error": "text is required"})
                    return
                self._send_json(200, ENGINE.deliberate(text))
            elif self.path == "/classify_intent":
                text = str(body.get("text", "")).strip()
                if not text:
                    self._send_json(400, {"error": "text is required"})
                    return
                self._send_json(200, ENGINE.classify_intent(text))
            elif self.path == "/categorize_cashflow":
                desc = str(body.get("description", "")).strip()
                if not desc:
                    self._send_json(400, {"error": "description is required"})
                    return
                flow = body.get("flow_type")
                flow_filter = str(flow).upper() if flow in ("INFLOW", "OUTFLOW") else None
                self._send_json(200, ENGINE.categorize_cashflow(desc, flow_filter))
            elif self.path == "/generate_smollm2":
                user_prompt = str(body.get("user_prompt", body.get("prompt", ""))).strip()
                if not user_prompt:
                    self._send_json(400, {"error": "user_prompt is required"})
                    return
                system_prompt = str(body.get("system_prompt", "You are a helpful AI business assistant."))
                max_new = int(body.get("max_new_tokens", 256))
                temp = float(body.get("temperature", 0.4))
                gen = get_smollm2_generator()
                self._send_json(200, gen.generate(system_prompt, user_prompt, max_new, temp))
            elif self.path == "/benchmark":
                iters = int(body.get("iterations", 12))
                self._send_json(200, ENGINE.benchmark(iters))
            else:
                self._send_json(404, {"error": "Not found"})
        except Exception as exc:  # noqa: BLE001
            self._send_json(500, {"error": str(exc)})


def main() -> None:
    global ENGINE
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true", help="Load model once, print JSON health, exit.")
    args = parser.parse_args()

    try:
        ENGINE = NpuOnnxEngine()
    except Exception as exc:  # noqa: BLE001
        print(json.dumps({"online": False, "model_ready": False, "error": str(exc)}))
        sys.exit(1)

    if args.check:
        print(json.dumps(ENGINE.health_dict()))
        return

    server = ThreadingHTTPServer((HOST, PORT), Handler)
    server.serve_forever()


if __name__ == "__main__":
    main()
