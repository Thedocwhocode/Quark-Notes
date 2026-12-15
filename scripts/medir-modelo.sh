#!/usr/bin/env bash
# Measures one language model the way the app runs it, for the comparison in
# phase 20, deliverable 1 (docs/PLANO-DE-MATURIDADE.md): how long llama-server
# takes to load it, how fast it reads a prompt and writes an answer on this
# machine's CPU, and the most memory the server held.
#
#   scripts/medir-modelo.sh <llama-server> <model.gguf> [threads]
#
# The server gets the flags the app gives it (crates/qn-ask/src/sidecar.rs):
# 8192 tokens of context, one slot, reasoning off, offline, no web UI. The
# prompt is the 25 notes of the evaluation (crates/qn-ask/tests/avaliacao),
# so every model reads the same text, and each run writes exactly 128 tokens
# (ignore_eos) so the speeds compare like with like. Three runs; the median
# is printed. It only measures: there is no bar here. The bar of 80% right
# answers stays in the "perguntas" job of ci.yml.
#
# Prints two lines the workflow "medicao" copies into its summary:
#   carga: <seconds>
#   velocidade: leitura <tok/s> (<tokens> tokens), escrita <tok/s>, memoria <GiB>, threads <n>
set -euo pipefail
cd "$(dirname "$0")/.."

exe="$1"
model="$2"
threads="${3:-$(nproc)}"
port=18089
base="http://127.0.0.1:$port"
log="$(mktemp)"

"$exe" --model "$model" --host 127.0.0.1 --port "$port" \
  --ctx-size 8192 --threads "$threads" --parallel 1 \
  --no-webui --offline --reasoning off >"$log" 2>&1 &
pid=$!
# The server is ours to stop, whatever happens below.
trap 'kill "$pid" 2>/dev/null || true' EXIT

# Loaded when /health answers 200 (it answers 503 while the model loads).
start=$(date +%s)
until curl -fs "$base/health" >/dev/null 2>&1; do
  if ! kill -0 "$pid" 2>/dev/null; then
    echo "o servidor parou antes de carregar o modelo:" >&2
    tail -40 "$log" >&2
    exit 1
  fi
  if (($(date +%s) - start > 900)); then
    echo "o modelo não carregou em 15 minutos" >&2
    tail -40 "$log" >&2
    exit 1
  fi
  sleep 1
done
echo "carga: $(($(date +%s) - start))"

# The same notes the evaluation asks about, then one plain request.
prompt="$(jq -r '.[] | .title + "\n" + .body + "\n"' crates/qn-ask/tests/avaliacao/notas.json)
Resuma em português, em um parágrafo, o que essas notas dizem."
body="$(jq -n --arg p "$prompt" \
  '{prompt: $p, n_predict: 128, ignore_eos: true, cache_prompt: false, temperature: 0}')"

reads=()
writes=()
tokens=0
for _ in 1 2 3; do
  t="$(curl -fsS --max-time 900 "$base/completion" -H 'Content-Type: application/json' -d "$body" | jq -c '.timings')"
  reads+=("$(jq -r '.prompt_per_second' <<<"$t")")
  writes+=("$(jq -r '.predicted_per_second' <<<"$t")")
  tokens="$(jq -r '.prompt_n' <<<"$t")"
done

# The middle of three numbers, with one decimal.
median() { printf '%s\n' "$@" | sort -g | sed -n 2p | xargs printf '%.1f'; }

# The peak resident memory of the server process, from the kernel.
hwm_kib="$(awk '/^VmHWM:/ {print $2}' "/proc/$pid/status")"
mem="$(awk -v k="$hwm_kib" 'BEGIN { printf "%.2f", k / 1048576 }')"

echo "velocidade: leitura $(median "${reads[@]}") tok/s ($tokens tokens), escrita $(median "${writes[@]}") tok/s, memoria $mem GiB, threads $threads"
