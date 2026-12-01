#!/usr/bin/env python3
"""Builds a tiny llama model with random weights, for testing the plumbing.

It answers gibberish, but it loads in llama-server in a second, so the
whole path (start, health check, token, streaming through Rig) can be
tested without downloading gigabytes. The vocabulary comes from one of
llama.cpp's own test files.

usage: tiny_gguf.py <llama.cpp source dir> <output.gguf>
"""
import sys
from pathlib import Path

import numpy as np

src, out = Path(sys.argv[1]), sys.argv[2]
sys.path.insert(0, str(src / "gguf-py"))
import gguf  # noqa: E402

vocab = gguf.GGUFReader(str(src / "models" / "ggml-vocab-llama-spm.gguf"))


def field(name):
    f = vocab.fields[name]
    if f.types and f.types[0] == gguf.GGUFValueType.ARRAY:
        return [f.contents(i) for i in range(len(f.data))]
    return f.contents()


tokens = field("tokenizer.ggml.tokens")
n_vocab, n_embd, n_ff, n_layer, n_head = len(tokens), 64, 128, 2, 4
rng = np.random.default_rng(7)

w = gguf.GGUFWriter(out, "llama")
w.add_name("tiny-test")
w.add_context_length(2048)
w.add_embedding_length(n_embd)
w.add_block_count(n_layer)
w.add_feed_forward_length(n_ff)
w.add_head_count(n_head)
w.add_head_count_kv(n_head)
w.add_rope_dimension_count(n_embd // n_head)
w.add_layer_norm_rms_eps(1e-5)
w.add_file_type(gguf.LlamaFileType.ALL_F32)
w.add_vocab_size(n_vocab)
w.add_tokenizer_model("llama")
w.add_token_list(tokens)
w.add_token_scores(field("tokenizer.ggml.scores"))
w.add_token_types(field("tokenizer.ggml.token_type"))
w.add_bos_token_id(field("tokenizer.ggml.bos_token_id"))
w.add_eos_token_id(field("tokenizer.ggml.eos_token_id"))
w.add_unk_token_id(field("tokenizer.ggml.unknown_token_id"))
w.add_chat_template(
    "{% for m in messages %}<|{{ m['role'] }}|>{{ m['content'] }}\n{% endfor %}"
    "{% if add_generation_prompt %}<|assistant|>{% endif %}"
)


def t(name, *shape):
    w.add_tensor(name, (rng.standard_normal(shape) * 0.02).astype(np.float32))


t("token_embd.weight", n_vocab, n_embd)
w.add_tensor("output_norm.weight", np.ones(n_embd, dtype=np.float32))
t("output.weight", n_vocab, n_embd)
for i in range(n_layer):
    b = f"blk.{i}"
    w.add_tensor(f"{b}.attn_norm.weight", np.ones(n_embd, dtype=np.float32))
    for p in ("attn_q", "attn_k", "attn_v", "attn_output"):
        t(f"{b}.{p}.weight", n_embd, n_embd)
    w.add_tensor(f"{b}.ffn_norm.weight", np.ones(n_embd, dtype=np.float32))
    t(f"{b}.ffn_gate.weight", n_ff, n_embd)
    t(f"{b}.ffn_up.weight", n_ff, n_embd)
    t(f"{b}.ffn_down.weight", n_embd, n_ff)

w.write_header_to_file()
w.write_kv_data_to_file()
w.write_tensors_to_file()
w.close()
