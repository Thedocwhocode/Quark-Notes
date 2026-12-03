---
name: rust-quark-notes
description: Como escrever, testar, medir e revisar Rust no Quark Notes sem enganar a si mesmo. Use ao implementar ou revisar código nos crates (qn-crypto, qn-store, qn-core, qn-sync-*, qn-ask e os outros), ao endurecer o processo do app (core dumps, memória, processos filhos), ao publicar um número de desempenho ou ao escrever um teste que precisa provar uma correção.
license: MIT
metadata:
  version: "0.1.0"
---

# Rust no Quark Notes

Regras de trabalho para o Rust deste repositório. Boa parte vem das lições registradas no
projeto rust-anything (veja `ORIGEM.md`), adaptadas ao que o Quark Notes já faz. Quando uma
dúvida não estiver coberta aqui, leia `docs/pitfalls.md` e `DECISIONS.md` daquele repositório
como referência; nunca rode scripts dele.

## O que o workspace já exige

- `unsafe_code = "forbid"` vale para todos os crates. Quando precisar do sistema operacional,
  use uma API segura de um crate que já está no `Cargo.lock`: `nix` (`prctl`, `setrlimit`,
  `mlockall`) ou `rustix` (`setrlimit`, `prctl`, pipes sem bloqueio). Uma função marcada
  `unsafe fn` no crate (como `mlock` e `madvise` no `nix`) não serve, porque exige um bloco
  `unsafe` nosso.
- Dependência nova só com motivo escrito no PR. Depois de adicionar, rode o build e mantenha o
  `Cargo.lock` que ele gerar; a CI usa `--locked`.
- Toolchain local: `RUSTUP_TOOLCHAIN=1.100.1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0`.
  Sem alvo wasm32, o clippy local exclui `qn-canvas`.

## Uma correção só vale com um teste que falha sem ela

1. Escreva o teste que reproduz o problema e veja-o falhar.
2. Corrija e veja-o passar.
3. **Plante o defeito de volta** (desfaça a correção, ou troque a condição que importa) e confira
   que o teste fica vermelho **pelo motivo certo**. Um teste que reprova porque não compila, ou
   por outra asserção, não provou nada.
4. Restaure o código e registre no CHANGELOG o nome do teste.

## Uma verificação que não consegue rodar reprova

- Se o teste depende de um arquivo, de um banco ou de um serviço, a ausência dele é erro, nunca
  "nada a conferir". Um `return` silencioso quando o arquivo some desliga a verificação inteira.
- O que serve de referência para comparar é gravado antes da mudança, não lido de um lugar que a
  mesma mudança pode editar.
- Testes de banco que dependem de `QN_TEST_DATABASE_URL` rodam na CI (Postgres 18 e pgrust).
  Não diga que passaram se só rodaram em memória.

## Afrouxar uma regra é explícito

Tolerância, item ignorado, teste marcado `#[ignore]`, achado aceito: cada um exige uma decisão
escrita (no PR, no modelo de ameaças ou no CHANGELOG) e aparece onde quem revisa vai ler. Nunca
alargue uma tolerância ou apague um teste para a CI ficar verde. Um risco de segurança só é
aceito pelo dono do projeto; o padrão é resolver antes de mesclar.

## Números de desempenho

- Todo número publicado foi medido: diga o que rodou, em que máquina (CPU, núcleos, disco) e o
  resultado, inclusive os casos lentos. Nada de arredondar para a manchete.
- Meça com a máquina quieta, sem outro build rodando, e pelo menos duas vezes.
- Confira que o binário medido é o que acabou de compilar: use `set -o pipefail`, porque
  `cargo build ... | tail` esconde a falha do build e você mede o binário velho.
- Confira que a rodada cobriu tudo que devia (o número de notas, de arquivos, de operações).
- Olhe os casos mais lentos, não só a média.
- Para medir o banco cifrado, use um cofre realista (centenas a milhares de notas, anexos, busca
  semântica) e não o tempo da suíte de testes.

## Armadilhas de desempenho já vistas

- Compilar regex, carregar modelo ou montar tabela dentro de uma função chamada em laço. Faça uma
  vez (`std::sync::OnceLock` ou cache por thread).
- Ler estruturas grandes por mapas com hash quando um vetor resolve. Meça antes de culpar o
  algoritmo.
- Um socket TCP sem `TCP_NODELAY` faz uma resposta em duas escritas esperar o ACK atrasado.
  Meça o manipulador dentro do processo junto de qualquer número de rede.

## Processos filhos e memória

- `prctl(PR_SET_DUMPABLE, 0)` é zerado no `execve`: um filho (llama-server, qd-engine) volta a
  poder gerar core dump. `setrlimit(RLIMIT_CORE, 0)` no processo pai é herdado pelos filhos, mas
  quando o `core_pattern` é um pipe (apport, systemd-coredump) quem decide é o coletor.
- Leitura bloqueante de um pipe não percebe um pedido de parada. Para encerrar leitores de
  stdout e stderr de filhos sem `unsafe`, use pipe sem bloqueio com `rustix` e um pipe de aviso.
- Segredo em memória vai em `Zeroizing` ou num tipo que se apaga no `Drop`, e nunca passa por
  `format!` ou `String` que pode realocar.

## Testes que compilam crates parecidos

- Duas cópias de um crate com o mesmo nome no mesmo `CARGO_TARGET_DIR` trocam de biblioteca entre
  si. Dê nome próprio a cada cópia ou uma pasta de build própria.
- `cargo mutants -j N` com `CARGO_TARGET_DIR` definido faz os jobs testarem binários uns dos
  outros: rode sem essa variável.

## Antes de mandar para revisão

1. `cargo fmt --all`, clippy com `-D warnings` e os testes dos crates tocados.
2. Uma revisão local do diff procurando bugs (o código, não o estilo).
3. CHANGELOG nos quatro idiomas; README só como vitrine.
4. Só peça a mesclagem com CI e Kody verdes e todos os achados resolvidos.
