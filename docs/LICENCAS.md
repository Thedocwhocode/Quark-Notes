# Licenças de terceiros

Gerado por `scripts/licencas.py`; não edite à mão. O portão (`scripts/check.sh`)
falha se uma dependência nova tiver licença fora da política, se um modelo novo
entrar sem revisão ou se este arquivo ficar desatualizado.

## Política

- O app é proprietário; o motor (`engine/`) é GPL-3.0-only.
- **Permitidas no app:** licenças permissivas (MIT, Apache-2.0, BSD, ISC, Zlib,
  Unicode, CC0, BSL-1.0, Unlicense, OFL para fontes e afins). Quando um pacote
  oferece várias licenças, vale a primeira permissiva da lista.
- **Permitidas com cuidado:** MPL-2.0 e EPL-2.0, copyleft por arquivo ou módulo.
  Usar sem alterar não muda a licença do app; um arquivo dessas bibliotecas que
  for alterado precisa ser publicado, e o app diz onde está o código-fonte delas
  (`docs/AVISOS-DE-TERCEIROS.md`).
- **Lidas à mão:** um pacote sem licença no `package.json` entra só com a licença
  lida no arquivo que ele traz, por versão (`REVIEWED` no script).
- **Só no motor:** GPL e LGPL. No app, uma dependência assim faz o portão falhar.
- **Recusadas:** pacote sem licença declarada e qualquer licença fora destas listas.

## Modelos que o app baixa

Nenhum modelo vem no instalador: cada um é baixado só quando você escolhe, de um
commit fixado no Hugging Face ou de uma versão publicada no GitHub, e conferido
pelo SHA-256 antes de ser usado.

| Repositório | Licença | Para quê |
|---|---|---|
| `Qwen/Qwen3-1.7B-GGUF` | Apache-2.0 | Pergunte às notas, tradução e assistente (Mínimo) |
| `Qwen/Qwen3-4B-GGUF` | Apache-2.0 | Pergunte às notas, tradução e assistente (Qwen3 4B, opcional) |
| `Qwen/Qwen3-8B-GGUF` | Apache-2.0 | Pergunte às notas, tradução e assistente (Completo) |
| `ggerganov/whisper.cpp` | MIT | Ditado e transcrição (Whisper) |
| `ggml-org/embeddinggemma-2-GGUF` | Apache-2.0 | Busca semântica (Padrão, EmbeddingGemma 2) |
| `ggml-org/gemma-4-E2B-it-GGUF` | Apache-2.0 | Pergunte às notas, tradução e assistente (Leve, Gemma 4 E2B) |
| `ggml-org/gemma-4-E4B-it-GGUF` | Apache-2.0 | Pergunte às notas, tradução e assistente (Padrão, Gemma 4 E4B) |
| `ggml-org/whisper-vad` | MIT | Detecção de voz antes da transcrição (Silero) |
| `intfloat/multilingual-e5-small` | MIT | Busca semântica (Compatível, e5-small) |
| `k2-fsa/sherpa-onnx` | Apache-2.0 | Separar vozes nas reuniões (CAM++ do 3D-Speaker, versão publicada no GitHub) |

## Programas compilados no instalador

| Programa | Licença | Papel |
|---|---|---|
| llama.cpp (llama-server) | MIT | Roda os modelos Qwen e Gemma; compilado por scripts/stage-llama.sh num commit fixado |
| whisper.cpp | MIT | Transcrição; compilado pelo crate whisper-rs-sys |
| SQLCipher | BSD-3-Clause | Cofre cifrado; compilado pelo crate libsqlite3-sys |
| OpenSSL | Apache-2.0 | Primitivas do SQLCipher; compilado pelo crate openssl-src |

## Ideias de outros projetos

Nenhum código destes projetos entra no app; usamos as ideias, com o crédito.

| Projeto | Licença | O que inspirou |
|---|---|---|
| [Meetily](https://github.com/Zackriya-Solutions/meetily), da Zackriya Solutions | MIT | Gravação, transcrição e resumo de reuniões no próprio computador |
| [OpenWhispr](https://github.com/OpenWhispr/openwhispr) | MIT | Atalho global de ditado, que escreve em qualquer app |

## Dependências

### App em Rust (workspace da raiz)

1067 pacotes.

| Licença usada | Pacotes |
|---|---:|
| MIT | 755 |
| Apache-2.0 | 152 |
| Zlib | 33 |
| Unicode-3.0 | 27 |
| Unlicense | 21 |
| BSD-3-Clause | 19 |
| MPL-2.0 | 17 |
| Apache-2.0 WITH LLVM-exception | 9 |
| BSD-2-Clause | 6 |
| CC0-1.0 | 5 |
| ISC | 4 |
| BSL-1.0 | 3 |
| CDLA-Permissive-2.0 | 3 |
| MIT AND Unicode-3.0 | 3 |
| 0BSD | 2 |
| MPL-2.0+ | 2 |
| Apache-2.0 AND BSD-3-Clause | 1 |
| Apache-2.0 AND ISC | 1 |
| Apache-2.0 AND MIT | 1 |
| BSD-3-Clause AND MIT | 1 |
| MIT AND BSD-3-Clause | 1 |
| MIT AND BSD-3-Clause AND blessing AND WTFPL | 1 |

Copyleft fraco (MPL-2.0 ou EPL-2.0): `cssparser` 0.38.0, `cssparser-macros` 0.7.1, `dtoa-short` 0.3.5, `imbl` 7.0.2, `imbl-sized-chunks` 0.2.0, `option-ext` 0.2.0, `selectors` 0.41.0, `symphonia` 0.5.5, `symphonia-bundle-flac` 0.5.5, `symphonia-bundle-mp3` 0.5.5, `symphonia-codec-aac` 0.5.5, `symphonia-codec-pcm` 0.5.5, `symphonia-codec-vorbis` 0.5.5, `symphonia-core` 0.5.5, `symphonia-format-isomp4` 0.5.5, `symphonia-format-ogg` 0.5.5, `symphonia-format-riff` 0.5.5, `symphonia-metadata` 0.5.5, `symphonia-utils-xiph` 0.5.5.

<details><summary>Lista completa</summary>

- **0BSD:** adler2 2.0.1, roman-numerals-rs 3.1.0
- **Apache-2.0:** alsa 0.11.0, approx 0.5.1, async-channel 2.5.0, async-executor 1.14.1, async-io 2.6.0, async-lock 3.5.0, async-process 2.6.0, async-signal 0.2.15, async-task 4.8.0, atomic-waker 1.1.2, autocfg 1.5.1, base64ct 1.8.3, bit-set 0.11.1, bit-set 0.8.0, bit-vec 0.10.2, bit-vec 0.8.0, blocking 1.7.0, borsh-derive 1.9.0, cargo_toml 1.0.1, cesu8 1.1.0, cexpr 0.6.0, chacha20poly1305 0.11.0, ciborium 0.2.2, ciborium-io 0.2.2, ciborium-ll 0.2.2, clang-sys 1.9.1, cmov 0.5.4, codex 0.3.0, color 0.3.3, concurrent-queue 2.5.0, const-oid 0.10.3, cpal 0.18.2, ctor 1.0.14, ctutils 0.4.8, dbus 0.9.12, der 0.8.3, ed25519 3.0.0, equivalent 1.0.3, esaxx-rs 0.1.10, event-listener 5.4.2, event-listener-strategy 0.5.4, fastrand 2.5.0, fearless_simd 0.4.1, fearless_simd 1.3.0, fnv 1.0.7, futures-lite 2.7.0, gethostname 1.1.0, glifo 0.1.1, global-hotkey 0.8.0, hayro 0.7.1, hayro-ccitt 0.3.0, hayro-ccitt 0.4.0, hayro-cmap 0.1.1, hayro-interpret 0.7.0, hayro-jbig2 0.3.1, hayro-jpeg2000 0.3.5, hayro-postscript 0.2.0, hayro-svg 0.7.0, hayro-syntax 0.7.2, hayro-write 0.7.0, hyper-rustls 0.27.11, idna_adapter 1.2.2, indexmap 1.9.3, indexmap 2.14.2, keccak 0.2.2, kem 0.3.0, kurbo 0.13.1, libappindicator 0.10.0, libappindicator-sys 0.10.0, libdbus-sys 0.2.7, linebender_resource_handle 0.1.1, link-section 0.19.4, macro_rules_attribute 0.2.3, macro_rules_attribute-proc_macro 0.2.3, md5 0.7.0, minijinja 3.1.0, ml-dsa 0.1.2, ml-kem 0.3.4, module-lattice 0.2.4, muda 0.22.0, multiversion_no_op 1.0.0, nohash-hasher 0.2.0, ntapi 0.4.3, object 0.39.1, parking 2.2.1, peniko 0.6.1, phc 0.6.1, pin-project-lite 0.2.19, pkcs8 0.11.0, polling 3.12.0, poly1305 0.9.1, portable-atomic 1.15.0, portable-atomic-util 0.2.8, prost 0.14.6, prost-derive 0.14.6, rayon-cond 0.4.0, resvg 0.47.0, rustc-hash 2.1.3, rustls 0.23.46, rustls-native-certs 0.8.5, ryu 1.0.23, safetensors 0.8.0, seccompiler 0.5.0, signature 3.0.0, simd_cesu8 1.2.0, simplecss 0.2.2, spki 0.8.1, spm_precompiled 0.1.4, svgtypes 0.16.2, sync_wrapper 1.0.2, tao 0.38.0, tauri 2.13.0, tauri-build 2.8.0, tauri-codegen 2.8.0, tauri-macros 2.8.0, tauri-plugin 2.8.0, tauri-plugin-clipboard-manager 2.5.0, tauri-plugin-global-shortcut 2.4.1, tauri-plugin-notification 2.8.1, tauri-plugin-updater 2.14.1, tauri-runtime 2.13.0, tauri-runtime-wry 2.13.0, tauri-utils 2.11.0, tokenizers 0.23.2, typst 0.15.1, typst-assets 0.15.1, typst-eval 0.15.1, typst-html 0.15.1, typst-layout 0.15.1, typst-library 0.15.1, typst-macros 0.15.1, typst-pdf 0.15.1, typst-realize 0.15.1, typst-svg 0.15.1, typst-syntax 0.15.1, typst-timing 0.15.1, typst-utils 0.15.1, usvg 0.47.0, utf16_iter 1.1.0, utf8_iter 1.1.0, utf_types 1.0.0, uuid 1.29.3, vello_common 0.0.8, vello_common 0.0.9, vello_cpu 0.0.8, wasite 1.0.2, whoami 2.1.3, window-vibrancy 0.8.1, write16 1.0.0, wry 0.58.2, zeroize 1.9.2, zeroize_derive 1.5.0
- **Apache-2.0 AND BSD-3-Clause:** encoding_rs 0.8.44
- **Apache-2.0 AND ISC:** ring 0.17.14
- **Apache-2.0 AND MIT:** dpi 0.1.2
- **Apache-2.0 WITH LLVM-exception:** ar_archive_writer 0.5.5, linux-raw-sys 0.12.1, rustix 1.1.6, target-lexicon 0.13.5, wasi 0.11.1+wasi-snapshot-preview1, wasi 0.14.7+wasi-0.2.4, wasip2 1.0.4+wasi-0.2.12, wasmparser 0.239.0, wit-bindgen 0.57.1
- **BSD-2-Clause:** arrayref 0.3.9, kamadak-exif 0.6.2, mach2 0.6.0, mutate_once 0.1.2, zerocopy 0.8.66, zerocopy-derive 0.8.66
- **BSD-3-Clause:** alloc-no-stdlib 2.0.4, alloc-no-stdlib 3.0.0, alloc-stdlib 0.2.4, alloc-stdlib 0.3.0, bindgen 0.72.1, brotli-decompressor 5.0.3, brotli-decompressor 6.4.1, curve25519-dalek 5.1.0, ed25519-dalek 3.0.0, fsrs 7.0.0, moxcms 0.8.1, num_enum 0.7.6, num_enum_derive 0.7.6, pic-scale 0.7.14, pxfm 0.1.30, subtle 2.6.1, tiny-skia 0.12.0, tiny-skia-path 0.12.0, x25519-dalek 3.0.0
- **BSD-3-Clause AND MIT:** brotli 9.1.3
- **BSL-1.0:** clipboard-win 5.5.0, error-code 3.4.0, xxhash-rust 0.8.21
- **CC0-1.0:** bip39 3.0.0, bitcoin_hashes 0.14.101, constant_time_eq 0.6.2, dunce 1.0.5, hex-conservative 0.2.3
- **CDLA-Permissive-2.0:** webpki-root-certs 1.0.12, webpki-roots 0.26.11, webpki-roots 1.0.12
- **ISC:** libloading 0.8.9, libloading 0.9.1, rustls-webpki 0.103.17, untrusted 0.9.0
- **MIT:** aead 0.6.1, aes 0.9.4, ahash 0.8.15, allocator-api2 0.2.22, alsa-sys 0.4.0, android_system_properties 0.1.6, annotate-snippets 0.12.18, anstyle 1.0.14, anyhow 1.0.105, anymap3 1.1.0, append-only-bytes 0.1.12, arbitrary 1.5.0, arboard 3.7.0, archery 1.2.3, argon2 0.6.0, arraydeque 0.5.1, arrayvec 0.7.9, arref 0.1.0, async-broadcast 0.7.2, async-recursion 1.2.0, async-stream 0.3.6, async-stream-impl 0.3.6, async-trait 0.1.92, atk 0.19.0, atk-sys 0.19.0, atomic-polyfill 1.0.3, axum 0.8.9, axum-core 0.5.6, az 1.3.0, base64 0.13.1, base64 0.21.7, base64 0.22.1, base64 0.23.1, biblatex 0.12.0, bincode 1.3.3, bitflags 1.3.2, bitflags 2.13.2, blake2 0.11.0, block-buffer 0.10.4, block-buffer 0.12.1, block-padding 0.4.2, block2 0.6.2, borsh 1.9.0, bs58 0.5.1, bumpalo 3.20.4, by_address 1.2.1, bytes 1.12.2, cairo-rs 0.22.11, cairo-sys-rs 0.22.9, camino 1.2.6, candle-core 0.11.1, candle-nn 0.11.1, candle-transformers 0.11.1, cargo-platform 0.3.3, cargo_metadata 0.23.1, castaway 0.2.4, cbc 0.2.1, cc 1.12.0, cfb 0.14.0, cfg-expr 0.20.11, cfg-if 1.0.5, cfg_aliases 0.2.2, chacha20 0.10.2, chinese-number 0.7.8, chinese-variant 1.1.6, chrono 0.4.45, cipher 0.5.2, citationberg 0.7.0, cmake 0.1.58, cobs 0.3.0, color_quant 1.1.0, combine 4.6.9, comemo 0.5.1, comemo-macros 0.5.1, compact_str 0.9.1, cookie 0.18.3, core-foundation 0.10.1, core-foundation 0.9.4, core-foundation-sys 0.8.7, core-graphics 0.25.0, core-graphics-types 0.2.0, core_detect 1.0.0, core_maths 0.1.1, coreaudio-rs 0.14.2, cpubits 0.1.1, cpufeatures 0.2.17, cpufeatures 0.3.1, crc32fast 1.5.6, critical-section 1.2.0, crossbeam-channel 0.5.17, crossbeam-deque 0.8.8, crossbeam-epoch 0.9.21, crossbeam-utils 0.8.23, crunchy 0.2.4, crypto-common 0.1.7, crypto-common 0.2.2, curve25519-dalek-derive 0.1.1, daachorse 3.0.3, darling 0.14.4, darling 0.20.11, darling 0.24.1, darling_core 0.14.4, darling_core 0.20.11, darling_core 0.24.1, darling_macro 0.14.4, darling_macro 0.20.11, darling_macro 0.24.1, dary_heap 0.3.9, dasp_sample 0.11.0, data-encoding 2.11.1, data-url 0.3.2, deadpool 0.13.1, deadpool-postgres 0.14.2, deadpool-runtime 0.3.1, deranged 0.5.9, derive-new 0.7.0, derive_arbitrary 1.5.0, derive_builder 0.12.0, derive_builder 0.20.2, derive_builder_core 0.12.0, derive_builder_core 0.20.2, derive_builder_macro 0.12.0, derive_builder_macro 0.20.2, derive_more 2.1.1, derive_more-impl 2.1.1, diff 0.1.13, digest 0.10.7, digest 0.11.3, dirs 7.0.0, dirs-sys 0.5.0, displaydoc 0.2.7, dlopen2 0.8.2, dlopen2_derive 0.4.3, dom_query 0.30.0, downcast-rs 1.2.1, downcast-rs 2.0.2, dtoa 1.0.11, dyn-clone 1.0.20, dyn-hash 1.0.0, dyn-stack 0.13.2, dyn-stack-macros 0.1.3, ecb 0.2.1, ecow 0.2.6, either 1.19.0, embed-resource 3.0.12, embed_plist 1.2.2, embedded-io 0.4.0, embedded-io 0.6.1, encoding_rs_io 0.1.8, endi 1.1.1, ensure-cov 0.1.0, enum-as-inner 0.5.1, enum-as-inner 0.6.1, enum-ordinalize 4.4.2, enum-ordinalize-derive 4.4.2, enum-primitive-derive 0.3.0, enum_dispatch 0.3.13, enumflags2 0.7.12, enumflags2_derive 0.7.12, erased-serde 0.4.11, errno 0.3.15, euclid 0.22.14, extended 0.1.0, fallible-iterator 0.2.0, fallible-iterator 0.3.0, fallible-streaming-iterator 0.1.9, fancy-regex 0.16.2, fancy-regex 0.17.0, fancy-regex 0.18.0, fancy-regex 0.19.2, fax 0.2.7, fdeflate 0.3.7, fiat-crypto 0.3.0, field-offset 0.3.8, filetime 0.2.30, find-msvc-tools 0.1.16, fixedbitset 0.5.9, flate2 1.1.11, float-cmp 0.9.0, float8 0.7.0, font-types 0.11.3, fontconfig-parser 0.5.8, fontdb 0.23.0, foreign-types 0.5.0, foreign-types-macros 0.2.4, foreign-types-shared 0.3.1, form_urlencoded 1.2.3, fs_extra 1.3.0, futures 0.3.34, futures-channel 0.3.34, futures-core 0.3.34, futures-executor 0.3.34, futures-io 0.3.34, futures-macro 0.3.34, futures-sink 0.3.34, futures-task 0.3.34, futures-timer 3.0.4, futures-util 0.3.34, gdk 0.19.0, gdk-pixbuf 0.22.11, gdk-pixbuf-sys 0.22.9, gdk-sys 0.19.0, gdkwayland-sys 0.19.0, gdkx11 0.19.0, gdkx11-sys 0.19.0, gemm 0.19.0, gemm-c32 0.19.0, gemm-c64 0.19.0, gemm-common 0.19.0, gemm-f16 0.19.0, gemm-f32 0.19.0, gemm-f64 0.19.0, generator 0.8.12, generic-array 0.14.7, generic-btree 0.10.8, getrandom 0.2.17, getrandom 0.3.4, getrandom 0.4.3, gif 0.14.2, gio 0.22.11, gio-sys 0.22.11, glib 0.22.11, glib-macros 0.22.11, glib-sys 0.22.11, glidesort 0.1.2, glob 0.3.4, gloo-timers 0.4.1, gobject-sys 0.22.9, granit-parser 2.2.0, gtk 0.19.0, gtk-sys 0.19.0, gtk3-macros 0.19.0, guillotiere 0.7.0, half 2.7.1, hash32 0.2.1, hash32 0.3.1, hashbrown 0.12.3, hashbrown 0.15.5, hashbrown 0.16.1, hashbrown 0.17.2, hashlink 0.12.2, hayagriva 0.10.1, heapless 0.7.17, heapless 0.8.0, heapless 0.9.4, heck 0.4.1, heck 0.5.0, hermit-abi 0.5.3, hex 0.4.3, hkdf 0.13.0, hmac 0.13.0, html5ever 0.40.1, http 1.5.0, http-body 1.1.0, http-body-util 0.1.5, httparse 1.10.1, httpdate 1.0.3, hybrid-array 0.4.15, hyper 1.13.0, hyper-util 0.1.21, hypher 0.1.8, i_float 5.0.0, i_key_sort 0.12.0, i_overlay 9.2.1, i_shape 5.0.0, i_tree 0.20.0, iana-time-zone 0.1.65, iana-time-zone-haiku 0.1.2, ico 0.6.0, ident_case 1.0.1, idna 1.1.0, image 0.25.10, image-webp 0.2.4, imagesize 0.14.0, infer 0.19.0, infer 0.22.0, inout 0.2.6, inventory 0.3.26, ipnet 2.12.3, itertools 0.11.0, itertools 0.12.1, itertools 0.14.0, itertools 0.15.0, itoa 1.0.19, javascriptcore-rs 2.0.0, javascriptcore-rs-sys 2.0.0, jni 0.21.1, jni 0.22.4, jni-macros 0.22.4, jni-sys 0.3.1, jni-sys 0.4.1, jni-sys-macros 0.4.1, js-sys 0.3.107, json-patch 5.0.0, jsonptr 0.8.2, keyboard-types 0.7.0, keyboard-types 0.8.3, krilla 0.8.2, krilla-svg 0.8.1, landlock 0.4.8, lazy_static 1.5.1, leb128 0.2.7, libc 0.2.191, libm 0.2.16, libredox 0.1.25, libsqlite3-sys 0.40.0, linked-hash-map 0.5.6, lipsum 0.9.1, lock_api 0.4.14, log 0.4.35, loom 0.7.3, lopdf 0.47.0, loro 1.19.1, loro-common 1.19.0, loro-delta 1.19.0, loro-internal 1.19.2, loro-kv-store 1.19.1, loro-rle 1.6.0, loro-thunderdome 0.6.2, loro_fractional_index 1.18.0, lz4_flex 0.11.7, mac-notification-sys 0.6.16, maplit 1.0.2, markup5ever 0.40.0, matchers 0.2.0, matrixmultiply 0.3.11, md-5 0.11.0, memmap2 0.9.12, memoffset 0.9.1, metrics 0.24.6, mime 0.3.18, mime_guess 2.0.5, minimal-lexical 0.2.1, minisign-verify 0.3.2, miniz_oxide 0.8.9, miniz_oxide 0.9.1, mio 1.2.5, monostate 0.1.18, monostate-impl 0.1.18, ndarray 0.17.2, ndk 0.9.0, ndk-context 0.1.1, ndk-sys 0.6.0+11769913, new_debug_unreachable 1.0.6, nix 0.32.0, nom 7.1.3, nom 8.0.0, nom-language 0.1.0, nonmax 0.5.5, notify-rust 4.19.0, nu-ansi-term 0.50.3, num 0.4.3, num-bigint 0.4.8, num-complex 0.4.6, num-conv 0.2.2, num-derive 0.4.2, num-integer 0.1.47, num-iter 0.1.46, num-rational 0.4.2, num-traits 0.2.19, num_cpus 1.17.0, objc2 0.6.5, objc2-encode 4.1.0, objc2-foundation 0.3.2, once_cell 1.21.4, openssl-probe 0.2.2, openssl-src 300.6.1+3.6.3, openssl-sys 0.9.118, ordered-float 5.5.1, ordered-stream 0.2.0, os_pipe 1.2.4, osakit 0.3.1, palette 0.7.7, palette_derive 0.7.7, palette_math 0.7.7, pango 0.22.9, pango-sys 0.22.11, parking_lot 0.12.5, parking_lot_core 0.9.12, password-hash 0.6.1, pastey 0.2.3, pdf-writer 0.15.0, percent-encoding 2.3.2, petgraph 0.8.3, phf 0.13.1, phf 0.14.0, phf_codegen 0.14.0, phf_generator 0.13.1, phf_generator 0.14.0, phf_macros 0.13.1, phf_macros 0.14.0, phf_shared 0.13.1, phf_shared 0.14.0, pico-args 0.5.0, piper 0.2.5, pkg-config 0.3.34, plist 1.10.5, png 0.18.1, points_on_curve 0.7.0, polycool 0.4.0, postcard 1.2.0, postgres-protocol 0.6.12, postgres-types 0.2.14, powerfmt 0.2.1, ppv-lite86 0.2.21, precomputed-hash 0.1.1, pretty_assertions 1.4.1, prettyplease 0.2.37, primal-check 0.3.4, proc-macro-crate 3.5.0, proc-macro-hack 0.5.20+deprecated, proc-macro2 1.0.107, proptest 1.12.0, psm 0.1.32, pulp 0.22.3, pulp-wasm-simd-flag 0.1.1, pulseaudio 0.3.2, qrcodegen 1.8.0, quick-error 2.0.1, quick-xml 0.38.4, quick-xml 0.41.0, quick-xml 0.42.0, quick_cache 0.6.24, quote 1.0.47, r-efi 5.3.0, r-efi 6.0.0, rand 0.10.4, rand 0.8.8, rand 0.9.5, rand_chacha 0.3.1, rand_chacha 0.9.0, rand_core 0.10.1, rand_core 0.6.4, rand_core 0.9.5, rand_distr 0.5.1, rand_distr 0.6.0, rand_xorshift 0.5.0, rand_xoshiro 0.7.0, rangemap 1.9.0, rapidhash 4.5.1, raw-cpuid 11.6.0, raw-window-handle 0.6.2, rawpointer 0.2.1, rayon 1.12.0, rayon-core 1.13.0, read-fonts 0.39.2, reborrow 0.5.5, redox_syscall 0.5.18, redox_users 0.5.3, ref-cast 1.0.27, ref-cast-impl 1.0.27, regex 1.13.2, regex-automata 0.4.19, regex-syntax 0.8.12, reqwest 0.13.5, rgb 0.8.53, rig-core 0.47.1, rig-http 0.47.1, rig-reqwest 0.47.1, roughr 0.14.0, roxmltree 0.20.0, roxmltree 0.21.2, rsqlite-vfs 0.2.0, rusqlite 0.43.0, rust_decimal 1.43.0, rustc_version 0.4.1, rustfft 6.4.1, rustls-pki-types 1.16.0, rustls-platform-verifier 0.7.1, rustls-platform-verifier-android 0.2.0, rustversion 1.0.23, rustybuzz 0.20.1, schannel 0.1.31, schemars 0.8.22, schemars 0.9.0, schemars 1.2.3, schemars_derive 0.8.22, schemars_derive 1.2.3, scoped-tls 1.0.1, scopeguard 1.2.0, security-framework 3.7.0, security-framework-sys 2.17.0, semver 1.0.28, send_wrapper 0.6.0, seq-macro 0.3.6, serde 1.0.228, serde-saphyr 2.2.0, serde-untagged 0.1.9, serde_bytes 0.11.19, serde_columnar 0.3.14, serde_columnar_derive 0.3.7, serde_core 1.0.228, serde_derive 1.0.228, serde_derive_internals 0.29.1, serde_derive_internals 0.30.0, serde_json 1.0.157, serde_path_to_error 0.1.20, serde_plain 1.0.2, serde_repr 0.1.21, serde_spanned 0.6.9, serde_spanned 1.1.3, serde_urlencoded 0.7.1, serde_with 3.25.0, serde_with_macros 3.25.0, serialize-to-javascript 0.1.2, serialize-to-javascript-impl 0.1.2, servo_arc 0.5.0, sha1 0.10.7, sha1 0.11.0, sha2 0.11.1, sha3 0.12.0, shake 0.1.0, sharded-slab 0.1.7, shlex 1.3.0, shlex 2.0.1, signal-hook-registry 1.4.8, simd-adler32 0.3.10, simdutf8 0.1.5, siphasher 1.0.4, skrifa 0.42.1, slab 0.4.12, smallvec 1.16.6, snafu 0.9.2, snafu-derive 0.9.2, socket2 0.6.5, softbuffer 0.4.8, soup3 0.9.0, soup3-sys 0.9.0, spin 0.9.9, sponge-cursor 0.1.0, sqlite-wasm-rs 0.6.3, stable_deref_trait 1.2.1, stacker 0.1.25, static_assertions 1.1.0, static_vcruntime 3.0.0, strength_reduce 0.2.4, strict-num 0.1.1, string-interner 0.20.0, string_cache 0.11.0, string_cache_codegen 0.11.2, stringprep 0.1.5, strsim 0.10.0, strsim 0.11.1, strum 0.27.2, strum_macros 0.27.2, subsetter 0.2.6, svg_path_ops 0.12.0, swift-rs 1.0.9, syn 1.0.109, syn 2.0.119, syn 3.0.10, synstructure 0.14.0, syntect 5.3.0, sysctl 0.6.0, sysinfo 0.39.6, system-configuration 0.7.0, system-configuration-sys 0.6.0, system-deps 7.0.8, system-deps 9.0.1, tao-macros 0.1.4, tar 0.4.47, tauri-winres 0.3.7, tauri-winrt-notification 0.8.1, tempfile 3.27.0, tendril 0.5.1, thin-vec 0.2.21, thiserror 1.0.69, thiserror 2.0.21, thiserror-impl 1.0.69, thiserror-impl 2.0.21, thread_local 1.1.10, tiff 0.11.3, time 0.3.55, time-core 0.1.9, time-macros 0.2.32, tokio 1.54.1, tokio-macros 2.7.2, tokio-postgres 0.7.18, tokio-rustls 0.26.6, tokio-tungstenite 0.29.0, tokio-tungstenite 0.30.0, tokio-util 0.7.20, toml 0.8.23, toml 1.2.3+spec-1.1.0, toml_datetime 0.6.11, toml_datetime 1.1.3+spec-1.1.0, toml_edit 0.22.27, toml_edit 0.25.21+spec-1.1.0, toml_parser 1.1.7+spec-1.1.0, toml_write 0.1.2, toml_writer 1.2.0+spec-1.1.0, tower 0.5.3, tower-http 0.6.11, tower-layer 0.3.3, tower-service 0.3.3, tracing 0.1.44, tracing-attributes 0.1.31, tracing-core 0.1.36, tracing-log 0.2.0, tracing-subscriber 0.3.23, tract-core 0.23.11, tract-data 0.23.11, tract-extra 0.23.11, tract-hir 0.23.11, tract-linalg 0.23.11, tract-nnef 0.23.11, tract-onnx 0.23.11, tract-onnx-opl 0.23.11, transpose 0.2.3, tray-icon 0.27.0, tree_magic_mini 3.2.2, try-lock 0.2.5, ttf-parser 0.25.1, tungstenite 0.29.0, tungstenite 0.30.0, two-face 0.4.5, twox-hash 2.1.5, typed-arena 2.0.2, typed-path 0.13.0, typeid 1.0.3, typenum 1.20.1, uds_windows 1.2.1, unarray 0.1.4, unic-langid 0.9.6, unic-langid-impl 0.9.6, unic-langid-macros 0.9.6, unic-langid-macros-impl 0.9.6, unicase 2.10.0, unicode-bidi 0.3.18, unicode-bidi-mirroring 0.4.0, unicode-ccc 0.4.0, unicode-math-class 0.1.0, unicode-normalization-alignments 0.1.12, unicode-script 0.5.9, unicode-segmentation 1.13.3, unicode-vo 0.1.0, unicode-width 0.2.3, unicode_categories 0.1.1, universal-hash 0.6.1, unscanny 0.1.0, ureq 3.5.2, ureq-proto 0.7.1, url 2.5.9, urlpattern 0.6.0, utf8-zero 0.8.1, valuable 0.1.1, vcpkg 0.2.15, version-compare 0.2.1, version_check 0.9.5, vswhom 0.1.0, vswhom-sys 0.1.3, want 0.3.2, wasm-bindgen 0.2.130, wasm-bindgen-futures 0.4.80, wasm-bindgen-macro 0.2.130, wasm-bindgen-macro-support 0.2.130, wasm-bindgen-shared 0.2.130, wasm-streams 0.5.0, wasmi 1.1.0, wasmi_collections 1.1.0, wasmi_core 1.1.0, wasmi_ir 1.1.0, wayland-backend 0.3.17, wayland-client 0.31.15, wayland-protocols 0.32.13, wayland-protocols-wlr 0.3.12, wayland-scanner 0.31.11, wayland-sys 0.31.11, web-sys 0.3.107, web-time 1.1.0, web_atoms 0.3.0, webkit2gtk 3.0.0, webkit2gtk-sys 3.0.0, webview2-com 0.39.1, webview2-com-macros 0.8.1, webview2-com-sys 0.39.1, weezl 0.1.12, weezl 0.2.1, winapi 0.3.9, winapi-i686-pc-windows-gnu 0.4.0, winapi-x86_64-pc-windows-gnu 0.4.0, windows 0.62.2, windows-collections 0.3.2, windows-core 0.100.0, windows-core 0.62.2, windows-future 0.3.2, windows-implement 0.100.0, windows-implement 0.60.2, windows-interface 0.100.0, windows-interface 0.59.3, windows-link 0.100.0, windows-link 0.101.0, windows-link 0.2.1, windows-numerics 0.3.1, windows-registry 0.6.1, windows-result 0.100.0, windows-result 0.4.1, windows-strings 0.100.0, windows-strings 0.5.1, windows-sys 0.101.0, windows-sys 0.45.0, windows-sys 0.52.0, windows-sys 0.59.0, windows-sys 0.61.2, windows-targets 0.42.2, windows-targets 0.52.6, windows-threading 0.2.1, windows-version 0.1.7, windows_aarch64_gnullvm 0.42.2, windows_aarch64_gnullvm 0.52.6, windows_aarch64_msvc 0.42.2, windows_aarch64_msvc 0.52.6, windows_i686_gnu 0.42.2, windows_i686_gnu 0.52.6, windows_i686_gnullvm 0.52.6, windows_i686_msvc 0.42.2, windows_i686_msvc 0.52.6, windows_x86_64_gnu 0.42.2, windows_x86_64_gnu 0.52.6, windows_x86_64_gnullvm 0.42.2, windows_x86_64_gnullvm 0.52.6, windows_x86_64_msvc 0.42.2, windows_x86_64_msvc 0.52.6, winnow 0.7.15, winnow 1.0.5, winreg 0.56.0, wl-clipboard-rs 0.9.5, write-fonts 0.48.1, x11 2.21.0, x11-dl 2.21.0, x11rb 0.13.2, x11rb-protocol 0.13.2, xattr 1.7.0, xkeysym 0.2.1, xmlwriter 0.1.0, xmp-writer 0.3.3, yaml-rust 0.4.5, yansi 1.0.1, zbus 5.19.1, zbus 6.9.0, zbus_macros 5.19.1, zbus_macros 6.9.0, zbus_names 4.3.5, zbus_utils 6.2.0, zcheapstr 1.4.0, zip 9.9.0, zmij 1.0.23, zocket 0.2.2, zruntime 0.2.5, zune-core 0.5.4, zune-jpeg 0.5.15, zvariant 5.15.1, zvariant_derive 5.15.1, zvariant_utils 4.2.0, zxcvbn 3.1.1
- **MIT AND BSD-3-Clause:** matchit 0.8.4
- **MIT AND BSD-3-Clause AND blessing AND WTFPL:** sqlcipher-src 420.0.0+sqlcipher-4.20.0-sqlite-3.54.1-libtomcrypt-1.18.2
- **MIT AND Unicode-3.0:** unicode-ident 1.0.27, unicode-normalization 0.1.26, unicode-properties 0.1.5
- **MPL-2.0:** cssparser 0.38.0, cssparser-macros 0.7.1, dtoa-short 0.3.5, option-ext 0.2.0, selectors 0.41.0, symphonia 0.5.5, symphonia-bundle-flac 0.5.5, symphonia-bundle-mp3 0.5.5, symphonia-codec-aac 0.5.5, symphonia-codec-pcm 0.5.5, symphonia-codec-vorbis 0.5.5, symphonia-core 0.5.5, symphonia-format-isomp4 0.5.5, symphonia-format-ogg 0.5.5, symphonia-format-riff 0.5.5, symphonia-metadata 0.5.5, symphonia-utils-xiph 0.5.5
- **MPL-2.0+:** imbl 7.0.2, imbl-sized-chunks 0.2.0
- **Unicode-3.0:** icu_collator 2.4.0, icu_collator_data 2.4.0, icu_collections 2.4.0, icu_locale 2.4.0, icu_locale_core 2.4.0, icu_locale_data 2.4.0, icu_locale_fallback 2.4.0, icu_locale_fallback_data 2.4.0, icu_normalizer 2.4.0, icu_normalizer_data 2.4.0, icu_properties 2.4.0, icu_properties_data 2.4.0, icu_provider 2.4.0, icu_provider_blob 2.4.0, icu_segmenter 2.4.0, icu_segmenter_data 2.4.0, litemap 0.8.3, potential_utf 0.1.6, tinystr 0.8.5, writeable 0.6.4, yoke 0.8.4, yoke-derive 0.8.4, zerofrom 0.1.8, zerofrom-derive 0.1.8, zerotrie 0.2.5, zerovec 0.11.9, zerovec-derive 0.11.7
- **Unlicense:** aho-corasick 1.1.5, byteorder 1.5.0, byteorder-lite 0.1.0, csv 1.4.0, csv-core 0.1.13, jiff 0.2.46, jiff 1.0.3, jiff-core 0.1.8, jiff-core 1.0.2, jiff-static 0.2.46, jiff-static 1.0.3, jiff-tzdb 0.1.10, jiff-tzdb 1.0.0, jiff-tzdb-platform 0.1.3, jiff-tzdb-platform 1.0.0, memchr 2.8.3, same-file 1.0.6, walkdir 2.5.1, whisper-rs 0.16.0, whisper-rs-sys 0.15.0, winapi-util 0.1.11
- **Zlib:** bytemuck 1.25.2, bytemuck_derive 1.12.1, dispatch2 0.3.1, foldhash 0.1.5, foldhash 0.2.0, objc2-app-kit 0.3.2, objc2-audio-toolbox 0.3.2, objc2-avf-audio 0.3.2, objc2-cloud-kit 0.3.2, objc2-core-audio 0.3.2, objc2-core-audio-types 0.3.2, objc2-core-data 0.3.2, objc2-core-foundation 0.3.2, objc2-core-graphics 0.3.2, objc2-core-image 0.3.2, objc2-core-location 0.3.2, objc2-core-text 0.3.2, objc2-exception-helper 0.1.1, objc2-io-kit 0.3.2, objc2-io-surface 0.3.2, objc2-osa-kit 0.3.2, objc2-quartz-core 0.3.2, objc2-system-configuration 0.3.2, objc2-ui-kit 0.3.2, objc2-user-notifications 0.3.2, objc2-web-kit 0.3.2, safe_arch 0.7.4, safe_arch 1.2.0, slotmap 1.1.1, tinyvec 1.13.3, wide 0.7.33, wide 1.7.1, zlib-rs 0.6.9

</details>

### Motor (engine/, GPL-3.0-only)

23 pacotes.

| Licença usada | Pacotes |
|---|---:|
| MIT | 18 |
| MIT AND Unicode-3.0 | 2 |
| 0BSD | 1 |
| Unlicense | 1 |
| Zlib | 1 |

<details><summary>Lista completa</summary>

- **0BSD:** roman-numerals-rs 3.1.0
- **MIT:** biblatex 0.12.0, diff 0.1.13, heck 0.5.0, itoa 1.0.19, paste 1.0.15, pretty_assertions 1.4.1, proc-macro2 1.0.107, quote 1.0.47, serde 1.0.228, serde_core 1.0.228, serde_derive 1.0.228, serde_json 1.0.157, strum 0.27.2, strum_macros 0.27.2, syn 2.0.119, unscanny 0.1.0, yansi 1.0.1, zmij 1.0.23
- **MIT AND Unicode-3.0:** unicode-ident 1.0.27, unicode-normalization 0.1.26
- **Unlicense:** memchr 2.8.3
- **Zlib:** tinyvec 1.13.3

</details>

### Frontend (dependências que vão para o app)

196 pacotes.

| Licença usada | Pacotes |
|---|---:|
| MIT | 131 |
| ISC | 34 |
| Apache-2.0 | 12 |
| BSD-3-Clause | 12 |
| OFL-1.1 | 3 |
| 0BSD | 1 |
| CC0-1.0 | 1 |
| EPL-2.0 | 1 |
| Unlicense | 1 |

Copyleft fraco (MPL-2.0 ou EPL-2.0): `elkjs` 0.12.2.

<details><summary>Lista completa</summary>

- **0BSD:** tslib 2.9.1
- **Apache-2.0:** @chevrotain/cst-dts-gen 13.2.0, @chevrotain/gast 13.2.0, @chevrotain/regexp-to-ast 13.2.0, @chevrotain/types 13.2.0, @chevrotain/utils 13.2.0, @material-symbols/svg-400 0.49.0, @material/material-color-utilities 0.4.0, @material/web 2.5.0, @tauri-apps/api 2.13.0, chevrotain 13.2.0, dompurify 3.5.0, pdfjs-dist 6.5.438
- **BSD-3-Clause:** @lit-labs/ssr-dom-shim 1.6.0, @lit/context 1.1.6, @lit/reactive-element 2.1.2, d3-array 2.12.1, d3-ease 3.0.2, d3-path 1.0.9, d3-sankey 0.12.3, d3-shape 1.3.7, lit 3.3.3, lit-element 4.2.2, lit-html 3.3.3, rw 1.3.3
- **CC0-1.0:** healthicons 3.1.0
- **EPL-2.0:** elkjs 0.12.2
- **ISC:** d3 7.9.2, d3-array 3.2.5, d3-axis 3.0.1, d3-brush 3.0.1, d3-chord 3.0.2, d3-color 3.1.1, d3-contour 4.0.3, d3-delaunay 6.0.6, d3-dispatch 3.0.2, d3-drag 3.0.1, d3-dsv 3.0.2, d3-fetch 3.0.2, d3-force 3.0.1, d3-format 3.1.3, d3-geo 3.1.2, d3-hierarchy 3.1.3, d3-interpolate 3.0.2, d3-path 3.1.1, d3-polygon 3.0.2, d3-quadtree 3.0.2, d3-random 3.0.2, d3-scale 4.0.3, d3-scale-chromatic 3.1.1, d3-selection 3.0.1, d3-shape 3.2.1, d3-time 3.1.1, d3-time-format 4.1.1, d3-timer 3.0.2, d3-transition 3.0.2, d3-zoom 3.0.1, delaunator 5.1.0, internmap 1.0.1, internmap 2.0.3, lucide-static 1.73.0
- **MIT:** @antfu/install-pkg 2.1.0, @braintree/sanitize-url 7.1.2, @codemirror/autocomplete 6.20.4, @codemirror/commands 6.11.2, @codemirror/lang-angular 0.1.4, @codemirror/lang-cpp 6.0.3, @codemirror/lang-css 6.3.1, @codemirror/lang-go 6.0.1, @codemirror/lang-html 6.4.12, @codemirror/lang-java 6.0.2, @codemirror/lang-javascript 6.2.5, @codemirror/lang-jinja 6.0.1, @codemirror/lang-json 6.0.2, @codemirror/lang-less 6.0.2, @codemirror/lang-liquid 6.3.4, @codemirror/lang-markdown 6.5.3, @codemirror/lang-php 6.0.2, @codemirror/lang-python 6.2.1, @codemirror/lang-rust 6.0.2, @codemirror/lang-sass 6.0.2, @codemirror/lang-sql 6.10.0, @codemirror/lang-vue 0.1.3, @codemirror/lang-wast 6.0.2, @codemirror/lang-xml 6.1.0, @codemirror/lang-yaml 6.1.3, @codemirror/language 6.13.1, @codemirror/language-data 6.5.2, @codemirror/legacy-modes 6.5.5, @codemirror/lint 6.9.8, @codemirror/search 6.7.3, @codemirror/state 6.7.6, @codemirror/streamparser 6.0.0, @codemirror/view 6.44.2, @iconify/types 2.0.0, @iconify/utils 3.1.7, @lezer/common 1.5.7, @lezer/cpp 1.1.6, @lezer/css 1.3.9, @lezer/go 1.0.1, @lezer/highlight 1.2.5, @lezer/html 1.3.13, @lezer/java 1.2.1, @lezer/javascript 1.5.7, @lezer/json 1.0.3, @lezer/lr 1.4.13, @lezer/markdown 1.8.2, @lezer/php 1.0.6, @lezer/python 1.1.20, @lezer/rust 1.0.3, @lezer/sass 1.1.0, @lezer/xml 1.0.6, @lezer/yaml 1.0.4, @marijn/find-cluster-break 1.0.4, @mermaid-js/parser 2.0.1, @phosphor-icons/core 2.1.1, @tabler/icons 3.52.0, @types/d3 7.4.3, @types/d3-array 3.2.2, @types/d3-axis 3.0.6, @types/d3-brush 3.0.6, @types/d3-chord 3.0.6, @types/d3-color 3.1.3, @types/d3-contour 3.0.6, @types/d3-delaunay 6.0.4, @types/d3-dispatch 3.0.7, @types/d3-drag 3.0.7, @types/d3-dsv 3.0.7, @types/d3-ease 3.0.2, @types/d3-fetch 3.0.7, @types/d3-force 3.0.10, @types/d3-format 3.0.4, @types/d3-geo 3.1.1, @types/d3-hierarchy 3.1.7, @types/d3-interpolate 3.0.4, @types/d3-path 3.1.1, @types/d3-polygon 3.0.2, @types/d3-quadtree 3.0.6, @types/d3-random 3.0.4, @types/d3-scale 4.0.9, @types/d3-scale-chromatic 3.1.0, @types/d3-selection 3.0.13, @types/d3-shape 3.2.0, @types/d3-time 3.0.4, @types/d3-time-format 4.0.3, @types/d3-timer 3.0.2, @types/d3-transition 3.0.9, @types/d3-zoom 3.0.9, @types/geojson 7946.0.16, @types/trusted-types 2.0.7, @upsetjs/venn.js 2.0.0, clipboard 2.0.11, commander 15.1.0, commander 7.2.0, cose-base 1.0.3, cose-base 2.2.0, crelt 1.0.7, cytoscape 3.35.0, cytoscape-cose-bilkent 4.1.0, cytoscape-fcose 2.2.0, dagre-d3-es 7.0.14, dayjs 1.11.23, delegate 3.2.0, es-toolkit 1.53.2, good-listener 1.2.2, hachure-fill 0.5.2, iconv-lite 0.6.3, import-meta-resolve 4.2.0, katex 0.18.10, katex 0.19.1, khroma 2.1.0, layout-base 1.0.2, layout-base 2.0.1, lodash-es 4.18.1, marked 16.4.2, mermaid 12.3.0, package-manager-detector 1.10.0, path-data-parser 0.1.0, points-on-curve 0.2.0, points-on-path 0.2.1, react 19.3.1, react-dom 19.3.1, roughjs 4.6.6, safer-buffer 2.1.2, scheduler 0.28.0, select 1.1.2, style-mod 4.1.5, stylis 4.4.0, tiny-emitter 2.1.0, tinyexec 1.4.0, ts-dedent 2.3.0, w3c-keyname 2.2.8
- **OFL-1.1:** @fontsource-variable/caveat 5.3.0, @fontsource-variable/inter 5.3.0, @fontsource-variable/jetbrains-mono 5.3.0
- **Unlicense:** robust-predicates 3.0.3

</details>
