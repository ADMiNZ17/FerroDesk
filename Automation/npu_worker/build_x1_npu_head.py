"""
Builds an EXACT AMD XDNA 1 NPU (AMD_AIE2_Nx4_Overlay) power-of-two QDQ classifier head
matching AMD Ryzen AI 1.9.0's official quicktest format:
  - Activations: QUInt8, zero_point = 128, scale = 2^-k
  - Weights    : QInt8,  zero_point = 0,   scale = 2^-k
  - Bias       : int32,  zero_point = 0,   scale = input_scale * weight_scale
  - Operator   : Gemm ([1, 384] -> [1, 32]) — exact match to quicktest/test_model.onnx
"""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path
from typing import List

import numpy as np
import onnx
from onnx import TensorProto, helper, numpy_helper
import onnxruntime as ort
from tokenizers import Tokenizer

WORKER_DIR = Path(__file__).resolve().parent
MODEL_DIR = WORKER_DIR / "models" / "multilingual-e5-small"
EMBED_ONNX = MODEL_DIR / "model_quantized.onnx"
TOKENIZER_PATH = MODEL_DIR / "tokenizer.json"
QDQ_HEAD = MODEL_DIR / "npu_classifier_x1_qdq.onnx"
META_PATH = MODEL_DIR / "npu_classifier_labels.json"
CACHE_DIR = WORKER_DIR / "vaip_cache"

if not os.environ.get("RYZEN_AI_INSTALLATION_PATH"):
    root = Path(r"C:\Program Files\RyzenAI")
    if root.is_dir():
        vers = sorted(
            [p for p in root.iterdir() if p.is_dir() and (p / "quicktest").is_dir()],
            reverse=True,
        )
        if vers:
            os.environ["RYZEN_AI_INSTALLATION_PATH"] = str(vers[0])

sys.path.insert(0, str(WORKER_DIR))
from npu_server import CATEGORY_PROTOTYPES, INTENT_PROTOTYPES  # noqa: E402


def embed_text(sess, tok, input_names, text: str, prefix: str) -> np.ndarray:
    enc = tok.encode(f"{prefix}{text.strip()}")
    ids = np.array([enc.ids[:128]], dtype=np.int64)
    mask = np.array([enc.attention_mask[:128]], dtype=np.int64)
    feed = {"input_ids": ids, "attention_mask": mask}
    if "token_type_ids" in input_names:
        feed["token_type_ids"] = np.zeros_like(ids, dtype=np.int64)
    out = sess.run(None, feed)[0]
    m = mask[:, :, None].astype(np.float32)
    pooled = (out * m).sum(axis=1) / np.clip(m.sum(axis=1), 1e-6, None)
    v = pooled[0].astype(np.float32)
    n = float(np.linalg.norm(v))
    return v / n if n > 1e-9 else v


def build_and_verify() -> None:
    print("1) Computing L2-normalized multilingual-e5-small prototype matrix...")
    opts = ort.SessionOptions()
    opts.intra_op_num_threads = 2
    emb_sess = ort.InferenceSession(
        str(EMBED_ONNX), sess_options=opts, providers=["CPUExecutionProvider"]
    )
    in_names = {i.name for i in emb_sess.get_inputs()}
    tok = Tokenizer.from_file(str(TOKENIZER_PATH))
    tok.enable_truncation(max_length=128)
    tok.enable_padding(pad_id=1, pad_token="<pad>")

    rows: List[np.ndarray] = []
    labels: List[str] = []

    for intent, phrases in INTENT_PROTOTYPES.items():
        pvecs = [embed_text(emb_sess, tok, in_names, p, "passage: ") for p in phrases]
        avg = np.mean(pvecs, axis=0)
        avg /= max(float(np.linalg.norm(avg)), 1e-9)
        rows.append(avg.astype(np.float32))
        labels.append(f"INTENT:{intent}")

    for code, _ft, phrases in CATEGORY_PROTOTYPES:
        pvecs = [embed_text(emb_sess, tok, in_names, p, "passage: ") for p in phrases]
        avg = np.mean(pvecs, axis=0)
        avg /= max(float(np.linalg.norm(avg)), 1e-9)
        rows.append(avg.astype(np.float32))
        labels.append(f"CAT:{code}")

    n_real = len(rows)
    n_out = 32  # multiple of 16 for XDNA 1 DPU tiling
    W_fp32 = np.zeros((n_out, 384), dtype=np.float32)
    for idx, r in enumerate(rows):
        W_fp32[idx, :] = r

    META_PATH.write_text(
        json.dumps({"labels": labels, "n_real": n_real, "n_out": n_out}, indent=2)
    )

    # Power-of-two QDQ scales (exact match to AMD Ryzen AI XDNA 1 DPU hardware!)
    # Typical L2-normed E5 embedding elements lie in [-0.20, +0.20] -> 2^-9 = 0.001953125 covers [-0.25, +0.248]
    x_scale = np.float32(2.0 ** -9)
    x_zp = np.uint8(128)
    w_scale = np.float32(2.0 ** -9)
    w_zp = np.int8(0)
    b_scale = np.float32(x_scale * w_scale)
    b_zp = np.int32(0)
    # Cosine similarity scores lie in [-1.0, +1.0] -> 2^-7 = 0.0078125 covers [-1.0, +0.992]
    y_scale = np.float32(2.0 ** -7)
    y_zp = np.uint8(128)

    # Quantize weights & zero bias
    W_q = np.clip(np.round(W_fp32 / w_scale), -127, 127).astype(np.int8)
    b_q = np.zeros((n_out,), dtype=np.int32)

    print(f"2) Building power-of-two QDQ Gemm graph [1,384] -> [1,{n_out}] ({n_real} classes)...")
    X = helper.make_tensor_value_info("embedding", TensorProto.FLOAT, [1, 384])
    Y = helper.make_tensor_value_info("scores", TensorProto.FLOAT, [1, n_out])

    inits = [
        numpy_helper.from_array(np.array(x_scale, dtype=np.float32), "x_scale"),
        numpy_helper.from_array(np.array(x_zp, dtype=np.uint8), "x_zp"),
        numpy_helper.from_array(W_q, "W_q"),
        numpy_helper.from_array(np.array(w_scale, dtype=np.float32), "w_scale"),
        numpy_helper.from_array(np.array(w_zp, dtype=np.int8), "w_zp"),
        numpy_helper.from_array(b_q, "b_q"),
        numpy_helper.from_array(np.array(b_scale, dtype=np.float32), "b_scale"),
        numpy_helper.from_array(np.array(b_zp, dtype=np.int32), "b_zp"),
        numpy_helper.from_array(np.array(y_scale, dtype=np.float32), "y_scale"),
        numpy_helper.from_array(np.array(y_zp, dtype=np.uint8), "y_zp"),
    ]

    nodes = [
        helper.make_node("QuantizeLinear", ["embedding", "x_scale", "x_zp"], ["x_q"], name="x_QuantizeLinear"),
        helper.make_node("DequantizeLinear", ["x_q", "x_scale", "x_zp"], ["x_dq"], name="x_DequantizeLinear"),
        helper.make_node("DequantizeLinear", ["W_q", "w_scale", "w_zp"], ["W_dq"], name="W_DequantizeLinear"),
        helper.make_node("DequantizeLinear", ["b_q", "b_scale", "b_zp"], ["b_dq"], name="b_DequantizeLinear"),
        helper.make_node("Gemm", ["x_dq", "W_dq", "b_dq"], ["y_fp"], alpha=1.0, beta=1.0, transB=1, name="proto_gemm"),
        helper.make_node("QuantizeLinear", ["y_fp", "y_scale", "y_zp"], ["y_q"], name="y_QuantizeLinear"),
        helper.make_node("DequantizeLinear", ["y_q", "y_scale", "y_zp"], ["scores"], name="y_DequantizeLinear"),
    ]

    graph = helper.make_graph(nodes, "admnz_x1_npu_head", [X], [Y], initializer=inits)
    model = helper.make_model(graph, opset_imports=[helper.make_opsetid("", 17)])
    model.ir_version = 9
    onnx.checker.check_model(model)
    onnx.save(model, str(QDQ_HEAD))
    print(f"   Saved power-of-two QDQ Gemm: {QDQ_HEAD} ({QDQ_HEAD.stat().st_size / 1024:.1f} KB)")

    print("3) Verifying FP32 vs CPU-QDQ vs XDNA 1 NPU 0...")
    os.environ["DEBUG_LOG_LEVEL"] = "info"
    CACHE_DIR.mkdir(parents=True, exist_ok=True)
    install_dir = os.environ.get("RYZEN_AI_INSTALLATION_PATH", r"C:\Program Files\RyzenAI\1.9.0")
    xclbin_file = os.path.join(install_dir, "voe-4.0-win_amd64", "xclbins", "phoenix", "4x4.xclbin")

    cpu_sess = ort.InferenceSession(str(QDQ_HEAD), providers=["CPUExecutionProvider"])
    vopts = ort.SessionOptions()
    vopts.log_severity_level = 3
    npu_sess = ort.InferenceSession(
        str(QDQ_HEAD),
        sess_options=vopts,
        providers=["VitisAIExecutionProvider", "CPUExecutionProvider"],
        provider_options=[
            {
                "target": "X1",
                "xlnx_enable_py3_round": 0,
                "xclbin": xclbin_file,
                "cacheDir": str(CACHE_DIR),
                "cacheKey": "admnz_x1_gemm_v2",
            },
            {},
        ],
    )

    test_queries = [
        "Forecast next 90 days revenue",
        "Semak status TCC dan Form B saya",
        "Shell petrol Shah Alam",
        "Shopee ASUS laptop battery purchase",
    ]
    for qtext in test_queries:
        qv = embed_text(emb_sess, tok, in_names, qtext, "query: ").reshape(1, 384)
        fp = (qv @ W_fp32.T)[0, :n_real]
        cp = cpu_sess.run(None, {"embedding": qv})[0][0, :n_real]
        npu = npu_sess.run(None, {"embedding": qv})[0][0, :n_real]
        diff = float(np.max(np.abs(fp - npu)))
        print(
            f"   '{qtext}'\n"
            f"      FP32: {labels[int(np.argmax(fp))]} ({float(fp.max()):.4f})\n"
            f"      CPU : {labels[int(np.argmax(cp))]} ({float(cp.max()):.4f})\n"
            f"      NPU : {labels[int(np.argmax(npu))]} ({float(npu.max()):.4f}) [max_diff={diff:.4f}]"
        )


if __name__ == "__main__":
    build_and_verify()
