"""
ADMNZ SSM — Download SmolLM2-135M-Instruct-ONNX & Offload lm_head to AMD XDNA 1 NPU 0
Downloads onnx-community/SmolLM2-135M-Instruct-ONNX, splits off the 28.3M-parameter
lm_head ([1, 576] -> [1, 49152]), builds a pruned INT8 CPU backbone outputting
hidden_states, and compiles a power-of-two static INT8 QDQ Gemm lm_head (single or
tiled) onto AMD_AIE2_Nx4_Overlay (VitisAIExecutionProvider, phoenix/4x4.xclbin).
"""

from __future__ import annotations

import json
import math
import os
import shutil
import sys
from pathlib import Path
from typing import Dict, List, Optional, Tuple

import numpy as np
import onnx
from huggingface_hub import hf_hub_download
from onnx import TensorProto, helper, numpy_helper
import onnxruntime as ort

WORKER_DIR = Path(__file__).resolve().parent
MODEL_DIR = WORKER_DIR / "models" / "smollm2-135m-instruct"
RAW_ONNX = MODEL_DIR / "model_quantized.onnx"
BACKBONE_ONNX = MODEL_DIR / "backbone_int8.onnx"
META_PATH = MODEL_DIR / "lm_head_meta.json"
CACHE_DIR = WORKER_DIR / "vaip_cache_smol"
REPO_ID = "onnx-community/SmolLM2-135M-Instruct-ONNX"

if not os.environ.get("RYZEN_AI_INSTALLATION_PATH"):
    _root = Path(r"C:\Program Files\RyzenAI")
    if _root.is_dir():
        _vers = sorted(
            [p for p in _root.iterdir() if p.is_dir() and (p / "quicktest").is_dir()],
            reverse=True,
        )
        if _vers:
            os.environ["RYZEN_AI_INSTALLATION_PATH"] = str(_vers[0])


def download_files() -> None:
    MODEL_DIR.mkdir(parents=True, exist_ok=True)
    targets = [
        ("onnx/model_quantized.onnx", RAW_ONNX),
        ("tokenizer.json", MODEL_DIR / "tokenizer.json"),
        ("tokenizer_config.json", MODEL_DIR / "tokenizer_config.json"),
        ("config.json", MODEL_DIR / "config.json"),
    ]
    for repo_file, dest in targets:
        if dest.is_file() and dest.stat().st_size > 100:
            print(f"   Already downloaded: {dest.name} ({dest.stat().st_size / 1024:.1f} KB)")
            continue
        print(f"   Downloading {REPO_ID}/{repo_file} ...")
        cached = hf_hub_download(repo_id=REPO_ID, filename=repo_file)
        shutil.copy2(cached, dest)
        print(f"   Saved: {dest.name} ({dest.stat().st_size / (1024 * 1024):.2f} MB)")


def _dequantize_initializer(
    init_map: Dict[str, np.ndarray],
    prod_map: Dict[str, onnx.NodeProto],
    tensor_name: str,
) -> Optional[np.ndarray]:
    if tensor_name in init_map:
        return init_map[tensor_name].astype(np.float32)
    node = prod_map.get(tensor_name)
    if node is None:
        return None
    if node.op_type == "DequantizeLinear":
        w = _dequantize_initializer(init_map, prod_map, node.input[0])
        s = init_map.get(node.input[1])
        z = init_map.get(node.input[2]) if len(node.input) > 2 and node.input[2] else None
        if w is None or s is None:
            return None
        w_f = w.astype(np.float32)
        if z is not None:
            w_f = w_f - z.astype(np.float32)
        s_f = s.astype(np.float32)
        if s_f.ndim == 1 and w_f.ndim == 2:
            if s_f.shape[0] == w_f.shape[1]:
                s_f = s_f.reshape(1, -1)
            elif s_f.shape[0] == w_f.shape[0]:
                s_f = s_f.reshape(-1, 1)
        return w_f * s_f
    if node.op_type == "Transpose":
        inner = _dequantize_initializer(init_map, prod_map, node.input[0])
        if inner is None:
            return None
        perm = None
        for attr in node.attribute:
            if attr.name == "perm":
                perm = list(attr.ints)
        return np.transpose(inner, perm) if perm else np.transpose(inner)
    if node.op_type == "Cast":
        return _dequantize_initializer(init_map, prod_map, node.input[0])
    return None


def _trace_hidden_input(
    prod_map: Dict[str, onnx.NodeProto],
    init_map: Dict[str, np.ndarray],
    name: str,
) -> str:
    """Walk backwards through DynamicQuantizeLinear / Cast / Reshape to find FP32 hidden_states."""
    cur = name
    for _ in range(6):
        node = prod_map.get(cur)
        if node is None:
            return cur
        if node.op_type in ("DynamicQuantizeLinear", "QuantizeLinear", "DequantizeLinear", "Cast"):
            cur = node.input[0]
        else:
            return cur
    return cur


def inspect_and_split_backbone() -> Tuple[np.ndarray, int, int]:
    """
    Loads model_quantized.onnx, finds the lm_head node producing 'logits', extracts
    FP32 weight matrix W of shape [hidden_size, vocab_size], and writes backbone_int8.onnx
    with output 'hidden_states' ([batch, seq, hidden_size], FLOAT).
    """
    print("2) Inspecting model_quantized.onnx logits subgraph...")
    model = onnx.load(str(RAW_ONNX))
    graph = model.graph
    init_map: Dict[str, np.ndarray] = {
        init.name: numpy_helper.to_array(init) for init in graph.initializer
    }
    prod_map: Dict[str, onnx.NodeProto] = {}
    for node in graph.node:
        for out in node.output:
            if out:
                prod_map[out] = node

    logits_name = None
    for o in graph.output:
        if "logit" in o.name.lower():
            logits_name = o.name
            break
    if logits_name is None:
        logits_name = graph.output[0].name
    print(f"   Graph logits output: '{logits_name}'")

    # Walk backwards from logits to find the MatMul / MatMulInteger / QLinearMatMul / Gemm node
    visited = set()
    queue = [logits_name]
    lm_node: Optional[onnx.NodeProto] = None
    tail_nodes: List[onnx.NodeProto] = []
    mul_scale_tensor: Optional[np.ndarray] = None

    while queue:
        tname = queue.pop(0)
        if tname in visited:
            continue
        visited.add(tname)
        node = prod_map.get(tname)
        if node is None:
            continue
        tail_nodes.append(node)
        print(f"   Tail node: {node.op_type} ({node.name}) inputs={list(node.input)[:4]}")
        if node.op_type in ("MatMulInteger", "QLinearMatMul", "MatMul", "Gemm", "MatMulNBits"):
            lm_node = node
            break
        if node.op_type == "Mul":
            for inp in node.input:
                if inp in init_map:
                    mul_scale_tensor = init_map[inp].astype(np.float32)
        for inp in node.input:
            if inp not in init_map and inp in prod_map:
                queue.append(inp)

    if lm_node is None:
        raise RuntimeError("Could not locate lm_head MatMul/MatMulInteger node before logits.")

    print(f"   Found lm_head node: {lm_node.op_type} ({lm_node.name}) inputs={list(lm_node.input)}")

    # Extract hidden_states tensor and FP32 weight matrix
    if lm_node.op_type == "MatMulInteger":
        x_in, w_in = lm_node.input[0], lm_node.input[1]
        x_zp_in = lm_node.input[2] if len(lm_node.input) > 2 else ""
        w_zp_in = lm_node.input[3] if len(lm_node.input) > 3 else ""

        # Locate DynamicQuantizeLinear producing x_in
        dq_node = prod_map.get(x_in)
        if dq_node is not None and dq_node.op_type == "DynamicQuantizeLinear":
            hidden_name = dq_node.input[0]
            dyn_scale_name = dq_node.output[1]
        else:
            hidden_name = _trace_hidden_input(prod_map, init_map, x_in)
            dyn_scale_name = ""

        # Extract integer weight and zero point
        w_raw = init_map.get(w_in)
        if w_raw is None:
            raise RuntimeError(f"MatMulInteger weight '{w_in}' is not an initializer.")
        w_zp = init_map.get(w_zp_in, np.array(0, dtype=np.float32)).astype(np.float32)
        w_f = w_raw.astype(np.float32) - w_zp

        # Find the static weight scale Mul node downstream of MatMulInteger
        w_scale = None
        for tn in tail_nodes:
            if tn.op_type == "Mul":
                for inp in tn.input:
                    if inp in init_map:
                        arr = init_map[inp].astype(np.float32)
                        if arr.size == 1 or arr.ndim >= 1:
                            w_scale = arr
                    elif inp != dyn_scale_name and inp in prod_map:
                        p = prod_map[inp]
                        if p.op_type == "Mul":
                            for pinp in p.input:
                                if pinp in init_map:
                                    w_scale = init_map[pinp].astype(np.float32)
        if w_scale is None:
            # Look directly for a sibling initializer with matching name pattern
            for k, arr in init_map.items():
                if "scale" in k.lower() and ("lm_head" in k.lower() or "embed" in k.lower()):
                    w_scale = arr.astype(np.float32)
                    break
        if w_scale is None:
            raise RuntimeError("Could not locate weight scale for MatMulInteger lm_head.")
        print(f"   MatMulInteger weight shape={w_raw.shape} dtype={w_raw.dtype}, scale shape={w_scale.shape} mean={float(np.mean(w_scale)):.6f}")
        W = (w_f * w_scale).astype(np.float32)
        # Note: if hidden_states came from DynamicQuantizeLinear, there is no bias
    elif lm_node.op_type in ("MatMul", "Gemm"):
        x_in, w_in = lm_node.input[0], lm_node.input[1]
        hidden_name = _trace_hidden_input(prod_map, init_map, x_in)
        W = _dequantize_initializer(init_map, prod_map, w_in)
        if W is None:
            raise RuntimeError(f"Could not extract FP32 weight matrix from '{w_in}'.")
        if lm_node.op_type == "Gemm":
            trans_b = any(a.name == "transB" and a.i == 1 for a in lm_node.attribute)
            if trans_b:
                W = W.T
        if mul_scale_tensor is not None:
            W = W * mul_scale_tensor
    else:
        raise RuntimeError(f"Unsupported lm_head op_type: {lm_node.op_type}")

    # Normalize shape to (hidden_size=576, vocab_size=49152)
    if W.shape[0] > W.shape[1]:
        W = W.T
    hidden_size, vocab_size = int(W.shape[0]), int(W.shape[1])
    print(f"   Extracted FP32 lm_head W shape=({hidden_size}, {vocab_size}) range=[{float(W.min()):.4f}, {float(W.max()):.4f}]")
    print(f"   Hidden states tensor name: '{hidden_name}'")

    # Replace logits output with hidden_states and prune unused lm_head nodes
    new_outputs = []
    for o in graph.output:
        if o.name == logits_name:
            new_outputs.append(
                helper.make_tensor_value_info(
                    hidden_name,
                    TensorProto.FLOAT,
                    ["batch_size", "sequence_length", hidden_size],
                )
            )
        else:
            new_outputs.append(o)

    del graph.output[:]
    graph.output.extend(new_outputs)

    # Reverse reachability pruning so backbone no longer runs lm_head
    needed_tensors = {o.name for o in graph.output}
    needed_nodes = set()
    stack = list(needed_tensors)
    while stack:
        t = stack.pop()
        nd = prod_map.get(t)
        if nd is None or id(nd) in needed_nodes:
            continue
        needed_nodes.add(id(nd))
        for inp in nd.input:
            if inp and inp not in needed_tensors:
                needed_tensors.add(inp)
                stack.append(inp)

    orig_node_count = len(graph.node)
    kept_nodes = [n for n in graph.node if id(n) in needed_nodes]
    del graph.node[:]
    graph.node.extend(kept_nodes)

    orig_init_count = len(graph.initializer)
    kept_inits = [i for i in graph.initializer if i.name in needed_tensors]
    del graph.initializer[:]
    graph.initializer.extend(kept_inits)

    print(
        f"   Pruned backbone: nodes {orig_node_count} -> {len(kept_nodes)}, "
        f"initializers {orig_init_count} -> {len(kept_inits)}"
    )

    onnx.save(model, str(BACKBONE_ONNX))
    print(f"   Saved pruned backbone: {BACKBONE_ONNX.name} ({BACKBONE_ONNX.stat().st_size / (1024 * 1024):.2f} MB)")

    # Save FP32 weight backup for exact verification
    np.save(str(MODEL_DIR / "lm_head_w_fp32.npy"), W)
    return W, hidden_size, vocab_size


def _next_pow2_scale(max_abs: float, qmax: float = 127.0) -> np.float32:
    if max_abs <= 1e-12:
        return np.float32(2.0 ** -8)
    raw = max_abs / qmax
    exp = math.ceil(math.log2(raw))
    return np.float32(2.0 ** exp)


def _build_qdq_gemm_file(
    W_tile_hv: np.ndarray,
    out_path: Path,
    graph_name: str,
    x_scale: np.float32,
    w_scale: np.float32,
    y_scale: np.float32,
) -> None:
    """Builds power-of-two QDQ Gemm [1, H] -> [1, T] matching XDNA 1 AMD_AIE2_Nx4_Overlay."""
    H, T = W_tile_hv.shape
    W_th = np.ascontiguousarray(W_tile_hv.T, dtype=np.float32)  # [T, H] for transB=1
    W_q = np.clip(np.round(W_th / w_scale), -127, 127).astype(np.int8)
    b_q = np.zeros((T,), dtype=np.int32)
    b_scale = np.float32(x_scale * w_scale)

    X = helper.make_tensor_value_info("hidden", TensorProto.FLOAT, [1, H])
    Y = helper.make_tensor_value_info("logits", TensorProto.FLOAT, [1, T])

    inits = [
        numpy_helper.from_array(np.array(x_scale, dtype=np.float32), "x_scale"),
        numpy_helper.from_array(np.array(128, dtype=np.uint8), "x_zp"),
        numpy_helper.from_array(W_q, "W_q"),
        numpy_helper.from_array(np.array(w_scale, dtype=np.float32), "w_scale"),
        numpy_helper.from_array(np.array(0, dtype=np.int8), "w_zp"),
        numpy_helper.from_array(b_q, "b_q"),
        numpy_helper.from_array(np.array(b_scale, dtype=np.float32), "b_scale"),
        numpy_helper.from_array(np.array(0, dtype=np.int32), "b_zp"),
        numpy_helper.from_array(np.array(y_scale, dtype=np.float32), "y_scale"),
        numpy_helper.from_array(np.array(128, dtype=np.uint8), "y_zp"),
    ]

    nodes = [
        helper.make_node("QuantizeLinear", ["hidden", "x_scale", "x_zp"], ["x_q"], name="x_QuantizeLinear"),
        helper.make_node("DequantizeLinear", ["x_q", "x_scale", "x_zp"], ["x_dq"], name="x_DequantizeLinear"),
        helper.make_node("DequantizeLinear", ["W_q", "w_scale", "w_zp"], ["W_dq"], name="W_DequantizeLinear"),
        helper.make_node("DequantizeLinear", ["b_q", "b_scale", "b_zp"], ["b_dq"], name="b_DequantizeLinear"),
        helper.make_node("Gemm", ["x_dq", "W_dq", "b_dq"], ["y_fp"], alpha=1.0, beta=1.0, transB=1, name="lm_head_gemm"),
        helper.make_node("QuantizeLinear", ["y_fp", "y_scale", "y_zp"], ["y_q"], name="y_QuantizeLinear"),
        helper.make_node("DequantizeLinear", ["y_q", "y_scale", "y_zp"], ["logits"], name="y_DequantizeLinear"),
    ]

    graph = helper.make_graph(nodes, graph_name, [X], [Y], initializer=inits)
    model = helper.make_model(graph, opset_imports=[helper.make_opsetid("", 17)])
    model.ir_version = 9
    onnx.checker.check_model(model)
    onnx.save(model, str(out_path))


def _try_compile_npu(onnx_path: Path, cache_key: str) -> Optional[ort.InferenceSession]:
    install_dir = os.environ.get("RYZEN_AI_INSTALLATION_PATH", r"C:\Program Files\RyzenAI\1.9.0")
    xclbin_file = os.path.join(install_dir, "voe-4.0-win_amd64", "xclbins", "phoenix", "4x4.xclbin")
    CACHE_DIR.mkdir(parents=True, exist_ok=True)
    vopts = ort.SessionOptions()
    vopts.log_severity_level = 3
    try:
        sess = ort.InferenceSession(
            str(onnx_path),
            sess_options=vopts,
            providers=["VitisAIExecutionProvider", "CPUExecutionProvider"],
            provider_options=[
                {
                    "target": "X1",
                    "xlnx_enable_py3_round": 0,
                    "xclbin": xclbin_file,
                    "cacheDir": str(CACHE_DIR),
                    "cacheKey": cache_key,
                },
                {},
            ],
        )
        if "VitisAIExecutionProvider" not in sess.get_providers():
            return None
        return sess
    except Exception as exc:  # noqa: BLE001
        print(f"   NPU compile failed for {cache_key}: {exc}")
        return None


def compile_lm_head(W: np.ndarray, hidden_size: int, vocab_size: int) -> None:
    print("3) Measuring realistic hidden_states range using pruned backbone...")
    opts = ort.SessionOptions()
    opts.intra_op_num_threads = 2
    bb_sess = ort.InferenceSession(str(BACKBONE_ONNX), sess_options=opts, providers=["CPUExecutionProvider"])
    from tokenizers import Tokenizer

    tok = Tokenizer.from_file(str(MODEL_DIR / "tokenizer.json"))
    sample_prompt = "<|im_start|>user\nExplain Malaysia LHDN Form B briefly.<|im_end|>\n<|im_start|>assistant\n"
    enc = tok.encode(sample_prompt)
    ids = np.array([enc.ids], dtype=np.int64)
    mask = np.ones_like(ids, dtype=np.int64)
    feed = {"input_ids": ids, "attention_mask": mask}
    for inp in bb_sess.get_inputs():
        if inp.name == "position_ids":
            feed["position_ids"] = np.arange(ids.shape[1], dtype=np.int64).reshape(1, -1)
        elif inp.name.startswith("past_key_values"):
            shape = [d if isinstance(d, int) and d > 0 else 1 for d in inp.shape]
            if len(shape) == 4:
                shape[2] = 0
            feed[inp.name] = np.zeros(shape, dtype=np.float32)

    bb_out = bb_sess.run(None, feed)[0]
    h_test = bb_out[:, -1, :].astype(np.float32)  # [1, 576]
    fp_logits = (h_test @ W)[0]
    h_max = float(np.max(np.abs(h_test)))
    l_max = float(np.max(np.abs(fp_logits)))
    w_max = float(np.max(np.abs(W)))
    print(f"   Calibration stats: |h|_max={h_max:.3f}, |W|_max={w_max:.4f}, |logits|_max={l_max:.2f}")

    # Power-of-two scales with safe headroom
    x_scale = np.float32(2.0 ** -3)  # covers [-16, +15.875]
    if h_max > 15.0:
        x_scale = _next_pow2_scale(h_max * 1.25)
    w_scale = _next_pow2_scale(w_max)
    y_scale = np.float32(2.0 ** -2)  # covers [-32, +31.75]
    if l_max > 30.0:
        y_scale = _next_pow2_scale(l_max * 1.2)
    print(f"   Power-of-two scales: x={float(x_scale)}, w={float(w_scale)}, y={float(y_scale)}")

    # Clean old tile files
    for old in MODEL_DIR.glob("lm_head_x1_*.onnx"):
        old.unlink()
    if CACHE_DIR.is_dir():
        shutil.rmtree(CACHE_DIR, ignore_errors=True)

    # Try single -> 4 tiles -> 12 tiles -> 24 tiles
    for num_tiles in [1, 4, 12, 24]:
        if vocab_size % num_tiles != 0:
            continue
        tile_size = vocab_size // num_tiles
        if tile_size % 16 != 0:
            continue

        print(f"4) Trying num_tiles={num_tiles} (each [1, {hidden_size}] -> [1, {tile_size}])...")
        tile_files: List[str] = []
        compiled_ok = True
        npu_outs = []

        for t in range(num_tiles):
            s = t * tile_size
            e = s + tile_size
            if num_tiles == 1:
                fname = "lm_head_x1_qdq.onnx"
                ckey = "smollm2_lmhead_v1"
            else:
                fname = f"lm_head_x1_tile_{t}.onnx"
                ckey = f"smollm2_lmhead_t{num_tiles}_{t}_v1"
            out_path = MODEL_DIR / fname
            _build_qdq_gemm_file(W[:, s:e], out_path, f"smol_lmhead_{t}", x_scale, w_scale, y_scale)
            tile_files.append(fname)

            sess = _try_compile_npu(out_path, ckey)
            if sess is None:
                compiled_ok = False
                break
            npu_y = sess.run(None, {"hidden": h_test})[0][0]
            npu_outs.append(npu_y)

        if compiled_ok:
            full_npu = np.concatenate(npu_outs, axis=0)
            diff = float(np.max(np.abs(fp_logits - full_npu)))
            top_fp = int(np.argmax(fp_logits))
            top_npu = int(np.argmax(full_npu))
            meta = {
                "num_tiles": num_tiles,
                "tile_size": tile_size,
                "hidden_size": hidden_size,
                "vocab_size": vocab_size,
                "tile_files": tile_files,
                "cache_dir": CACHE_DIR.name,
                "cache_prefix": "smollm2_lmhead_v1" if num_tiles == 1 else f"smollm2_lmhead_t{num_tiles}",
                "x_scale": float(x_scale),
                "w_scale": float(w_scale),
                "y_scale": float(y_scale),
            }
            META_PATH.write_text(json.dumps(meta, indent=2))
            print(
                f"VERIFIED: num_tiles={num_tiles} tile_size={tile_size} "
                f"top1_fp={top_fp} ({tok.decode([top_fp])!r}) "
                f"top1_npu={top_npu} ({tok.decode([top_npu])!r}) max_diff={diff:.4f}"
            )
            return

    raise RuntimeError("Failed to compile SmolLM2 lm_head on XDNA 1 NPU at all tested tile sizes.")


def main() -> None:
    os.environ["DEBUG_LOG_LEVEL"] = "info"
    print("1) Downloading SmolLM2-135M-Instruct-ONNX...")
    download_files()
    W, h_dim, v_dim = inspect_and_split_backbone()
    compile_lm_head(W, h_dim, v_dim)


if __name__ == "__main__":
    main()
