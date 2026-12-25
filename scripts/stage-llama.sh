#!/usr/bin/env bash
# Builds llama-server (llama.cpp, MIT) from source at a pinned commit and
# places it where Tauri expects a sidecar:
# apps/desktop/src-tauri/binaries/llama-server-<target-triple>.
#
# The binary is static (no libllama/libggml beside it), so it can ship as
# one file. GPU back ends are opt-in, because each needs its SDK installed:
#   scripts/stage-llama.sh            CPU (Metal is on by default on macOS)
#   scripts/stage-llama.sh vulkan     Vulkan (Windows/Linux, needs the SDK)
#   scripts/stage-llama.sh cuda       CUDA (needs the toolkit)
# GGML_NATIVE=OFF keeps the binary portable across CPUs, like whisper.cpp
# in .cargo/config.toml.
#
# LLAMA_SRC=<dir> builds from another llama.cpp checkout. It must already
# be at the pinned commit: the script refetches only its own cache under
# target/, and never deletes a folder outside it.
set -euo pipefail
cd "$(dirname "$0")/.."

# v1.1.0 of ggml-org/llama.cpp. Bump both together.
LLAMA_TAG="v1.1.0"
LLAMA_COMMIT="171527522610996f5f0acf12334e185156ca8f44"

backend="${1:-cpu}"
triple="$(rustc -vV | sed -n 's/^host: //p')"
ext=""
[[ "$triple" == *windows* ]] && ext=".exe"
src="${LLAMA_SRC:-target/llama.cpp-$LLAMA_COMMIT}"
# No trailing slash: "rm -rf link/" would empty the folder a link points to.
while [[ "$src" == */ && "$src" != / ]]; do src="${src%/}"; done
out="apps/desktop/src-tauri/binaries/llama-server-$triple$ext"

# The source's own repository, or nothing. A cache can bring back the folder
# with a broken .git, and git would then quietly answer for the repository
# around it (Quark Notes itself), so the commit check would compare the
# wrong HEAD.
own_head() {
  [[ -d "$src/.git" ]] || return 0
  local top
  top="$(git -C "$src" rev-parse --show-toplevel 2>/dev/null)" || return 0
  [[ "$(cd "$top" && pwd -P)" == "$(cd "$src" && pwd -P)" ]] || return 0
  git -C "$src" rev-parse HEAD 2>/dev/null || true
}
if [[ "$(own_head)" != "$LLAMA_COMMIT" ]]; then
  # Only our own cache may be wiped and fetched again; a folder handed in
  # through LLAMA_SRC is someone's clone, with work that is not ours.
  target_dir="$(pwd -P)/target"
  mkdir -p "$(dirname "$src")"
  name="$(basename "$src")"
  real_src="$(cd "$(dirname "$src")" && pwd -P)/$name"
  # The last part must be a plain folder name, not a link (whose target
  # could be anywhere) and not "." or "..".
  if [[ -L "$src" || "$name" == "." || "$name" == ".." || "$real_src" != "$target_dir"/* ]]; then
    echo "$src is not at llama.cpp $LLAMA_COMMIT and is a link or outside target/; leaving it untouched." >&2
    exit 1
  fi
  rm -rf "$src"
  mkdir -p "$src"
  git -C "$src" init -q
  git -C "$src" remote add origin https://github.com/ggml-org/llama.cpp
  git -C "$src" fetch -q --depth 1 origin "$LLAMA_COMMIT"
  git -C "$src" checkout -q FETCH_HEAD
fi
got="$(own_head)"
[[ "$got" == "$LLAMA_COMMIT" ]] || { echo "llama.cpp is at $got, expected $LLAMA_COMMIT" >&2; exit 1; }

flags=(-DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF -DGGML_NATIVE=OFF
       -DLLAMA_BUILD_SERVER=ON -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_EXAMPLES=OFF
       -DLLAMA_CURL=OFF -DLLAMA_OPENSSL=OFF)
# The x86-64 instructions this build needs, written out so a change of
# upstream defaults cannot move them: AVX2 with FMA, F16C and BMI2 (Intel
# since 2013, AMD since 2015). Dropping them would make every answer
# slower on the computers that have them; instead the app checks the
# processor before starting the server (qn-ask's hardware::cpu_supported)
# and explains, rather than letting an older one crash on an unknown
# instruction.
case "$triple" in
  x86_64-*) flags+=(-DGGML_SSE42=ON -DGGML_AVX=ON -DGGML_AVX2=ON -DGGML_FMA=ON
                    -DGGML_F16C=ON -DGGML_BMI2=ON -DGGML_AVX512=OFF -DGGML_AVX_VNNI=OFF) ;;
esac
case "$backend" in
  cpu) ;;
  vulkan) flags+=(-DGGML_VULKAN=ON) ;;
  cuda) flags+=(-DGGML_CUDA=ON) ;;
  *) echo "unknown back end: $backend (cpu, vulkan, cuda)" >&2; exit 2 ;;
esac

build="$src/build-$backend"
cmake -S "$src" -B "$build" -G Ninja "${flags[@]}" >/dev/null
cmake --build "$build" --config Release --target llama-server -j "$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)"
mkdir -p "$(dirname "$out")"
cp "$build/bin/llama-server$ext" "$out"
# The license that must travel with the program (tauri.completo.conf.json).
cp "$src/LICENSE" "$(dirname "$out")/llama.cpp-LICENSE.txt"
echo "staged $(basename "$out") ($LLAMA_TAG, $backend)"
