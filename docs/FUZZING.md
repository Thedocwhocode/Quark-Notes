# Fuzzing guiado por cobertura

Ferramenta de desenvolvimento, fora do app. Complementa a quinta entrega da
[fase 10 do plano](PLANO-DE-MATURIDADE.md#fase-10--auditoria-da-criptografia-ponta-a-ponta)
(testes de propriedade) e adianta o item 3 da fase 14 (leitor do protocolo à prova de
entradas hostis). Escrita a partir do código da v0.9.44 (dezembro de 2026).

## A ideia em uma imagem

Pense em quem testa uma fechadura. Os testes de propriedade (`tests/propriedades.rs`)
são alguém que tenta mil chaves feitas ao acaso: cobre muito chão, mas não aprende
nada com cada tentativa. O fuzzing guiado por cobertura é o serralheiro que encosta o
ouvido na fechadura: quando uma chave faz um pino novo se mexer, ele guarda essa chave
e passa a variar a partir dela. O libFuzzer faz isso com o código: cada entrada que
abre um ramo que nenhuma outra tinha aberto vira semente para as próximas, e o fuzzer
vai entrando cada vez mais fundo no leitor.

O que ele procura é qualquer coisa que derrube o app ou o servidor com dados vindos de
fora: pânico, estouro de inteiro, laço sem fim, memória sem limite. E cada alvo também
confere regras da criptografia, que viram falha quando quebram.

## Os cinco alvos

Todos em `fuzz/fuzz_targets/`, cada um num leitor que recebe bytes de quem não é você.

| Alvo | O que lê | Regras conferidas |
|---|---|---|
| `quadros_sync` | quadros do protocolo do Sync, nos dois sentidos (`ClientMsg` e `ServerMsg`) | o que decodifica, codificado de novo, decodifica igual; o leitor da versão da chave só responde com 4 bytes ou mais |
| `blobs_selados` | blobs selados: atualizações, peças, manifesto, cabeçalho de peça, metadados, chaves antigas, chave de nota embrulhada | nenhum blob forjado abre com chave nenhuma; o corte do preenchimento devolve um prefixo da entrada |
| `edicoes_assinadas` | edições assinadas e passes de editor | bytes crus nunca viram uma edição aceita (o fuzzer não forja Ed25519; a autorização de quem assina é conferida depois); um passe só existe com o tamanho exato e nenhum passe lido passa na assinatura do dono |
| `json_de_fora` | JSON de convites, trocas de chave, cabeçalho do cofre e frase de recuperação | nenhum convite forjado abre; nenhuma troca de chave forjada passa na assinatura do dono |
| `imagens` | imagens anexadas (PNG vindo da janela ou listado por outro aparelho; fase 20, entrega 3b) | nada derruba o leitor; o que se lê sai de novo como PNG simples (assinatura e só os blocos de cabeçalho, de dados e de fim, nessa ordem) com os mesmos pixels, e limpar a cópia outra vez não muda nada. A memória não é medida por entrada: o limite é o da rodada inteira, que para o processo acima de 2 GiB (`-rss_limit_mb=2048`) |

O alvo de JSON não chama `Vault::unlock`: o Argon2 é lento de propósito, e o libFuzzer
leria cada tentativa como travamento. O cabeçalho é lido e conferido; a senha fica
para os testes de propriedade e de penetração.

## Como rodar

```bash
./scripts/seguranca/fuzz.sh        # 60 s por alvo
./scripts/seguranca/fuzz.sh 600    # 10 min por alvo
QN_SEGURANCA=pular ./scripts/seguranca/fuzz.sh   # pula, com aviso
```

O script instala o `cargo-fuzz` na versão de `scripts/seguranca/versoes.env` se faltar,
gera o corpus inicial e roda cada alvo. O libFuzzer precisa do Rust nightly, fixado em
`fuzz/rust-toolchain.toml` (o rustup baixa sozinho na primeira vez). Para um alvo só:

```bash
cd fuzz
cargo fuzz run quadros_sync -- -max_total_time=120
```

Sem `--release`: o `cargo-fuzz` já otimiza e assim mantém ligadas as checagens de
estouro de inteiro e os `debug_assert!`.

## Corpus inicial

Um fuzzer que começa de bytes ao acaso passa a maior parte do tempo batendo na porta
de entrada: o primeiro byte já não é um formato válido. Por isso `fuzz/semear/` (um
programa à parte, que roda no Rust estável) grava em `fuzz/corpus/<alvo>/` um exemplo
válido de cada formato: blobs selados de verdade, quadros de cada mensagem, edições
com e sem passe, convites, trocas de chave e a frase de recuperação. O fuzzer começa
de dentro da casa e vai mexendo nos móveis.

As chaves dos alvos e das sementes saem do recurso `insecure-test-params` do
`qn-crypto` (Argon2 no mínimo), só para montar a chave uma vez por execução. Esse
recurso nunca entra no app.

## Quando um alvo cai

A entrada que derrubou o alvo fica em `fuzz/artifacts/<alvo>/crash-…` (ou `timeout-…`,
`oom-…`). Para repetir e investigar:

```bash
cd fuzz
cargo fuzz run blobs_selados artifacts/blobs_selados/crash-<hash>
cargo fuzz tmin blobs_selados artifacts/blobs_selados/crash-<hash>   # encolhe a entrada
```

A correção segue a regra do projeto: entra com um teste que falha sem ela, de
preferência com a entrada mínima copiada para um teste comum do crate, para que a CI
normal (no Rust estável) guarde a lição.

## Na CI

O job `fuzz` do workflow `seguranca` confere formato e clippy dos alvos e roda o
script: 60 s por alvo em cada pull request e push na `main`, 10 min por alvo na rodada
de segunda de manhã. Se um alvo cair, as entradas ficam como artefato da execução
(`fuzz-artifacts`). `fuzz/corpus/`, `fuzz/artifacts/` e `fuzz/target/` ficam fora do
git.

## Dependências e licenças

`fuzz/` é um workspace próprio, fora do workspace do app (`exclude` no `Cargo.toml` da
raiz), com o seu `Cargo.lock`. Nada dele vai no app nem nos avisos de terceiros. As
dependências novas são o `libfuzzer-sys` (MIT ou Apache-2.0, com o libFuzzer do LLVM
sob NCSA) e o que ele puxa para compilar o libFuzzer (`cc`, `jobserver`, `arbitrary`),
todas MIT ou Apache-2.0; o gerador de sementes usa ainda o `serde_bytes`, que o app já
usa.
