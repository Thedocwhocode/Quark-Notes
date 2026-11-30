# Como contribuir com o Quark Notes

Obrigado pelo interesse! Este guia explica como propor uma mudança sem quebrar
as duas promessas do projeto: **o servidor nunca lê suas notas** e **nada entra
na `main` sem passar pelo portão**.

> [!IMPORTANT]
> O código do Quark Notes é **proprietário** (veja [`LICENSE`](LICENSE)); só a
> pasta `engine/` é GPL-3.0-only. Antes de investir tempo num pull request
> grande, abra uma issue e combine a ideia com o mantenedor.

## Sumário

- [Antes de começar](#antes-de-começar)
- [Ambiente de desenvolvimento](#ambiente-de-desenvolvimento)
- [O portão de não regressão](#o-portão-de-não-regressão)
- [Fluxo de um pull request](#fluxo-de-um-pull-request)
- [Convenções](#convenções)
- [Regras de segurança que não se negociam](#regras-de-segurança-que-não-se-negociam)

## Antes de começar

- **Bug?** Abra uma issue com o modelo *Relatar um bug*.
- **Ideia nova?** Use o modelo *Sugerir uma funcionalidade*.
- **Falha de segurança?** Não abra issue pública. Siga o [`SECURITY.md`](SECURITY.md).
- **Dúvida de uso?** Veja o [`SUPPORT.md`](SUPPORT.md).

## Ambiente de desenvolvimento

Os pré-requisitos e os comandos estão em [Como rodar](README.md#como-rodar). Em
resumo: Rust estável com o alvo `wasm32-unknown-unknown`, Node 22+ com pnpm e as
bibliotecas do WebKitGTK no Linux.

Para ligar os ganchos de segurança locais (segredos no commit; código e
dependências no push):

```bash
./scripts/seguranca/ativar.sh
```

## O portão de não regressão

Nenhuma feature nova começa com o portão vermelho. Rode antes de abrir o PR:

```bash
./scripts/check.sh
```

Ele roda formatação, clippy com `-D warnings`, os testes dos dois workspaces
Rust, o catálogo do motor contra o frontend, o quadro em WebAssembly e o
typecheck, o lint e os testes do frontend. A CI roda o mesmo portão.

## Fluxo de um pull request

1. Crie um branch a partir da `main` com um nome descritivo, por exemplo
   `fix/girar-frase` ou `feat/busca-semantica`.
2. Faça a mudança com testes. Bug corrigido ganha um teste que falhava antes.
3. **Atualize o README.** Toda mudança de comportamento ganha uma entrada em
   [Bugs e ajustes das versões](README.md#bugs-e-ajustes-das-versões), com a
   versão no título e uma linha por correção, em português simples.
   Acrescente também uma linha curta no [`CHANGELOG.md`](CHANGELOG.md), que é o
   índice das versões.
4. Rode `./scripts/check.sh` até ficar verde.
5. Abra o PR preenchendo o modelo. A CI (portão, Postgres, pgrust, TruffleHog,
   Semgrep e Trivy) precisa ficar verde.
6. Responda aos comentários da revisão no próprio fio e marque como resolvido o
   que foi corrigido.

## Convenções

| O quê | Convenção |
|---|---|
| Idioma | Documentação, README e mensagens ao usuário em **português**; identificadores e comentários de código em inglês. |
| Commits | [Conventional Commits](https://www.conventionalcommits.org/pt-br/): `feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `chore:`. Assunto curto, no imperativo ou descritivo, em português. |
| Rust | `cargo fmt` e `cargo clippy -- -D warnings` sem avisos. Sem `unwrap()` em caminho de produção que lide com entrada externa. |
| Frontend | TypeScript estrito, componentes MUI, testes com Vitest e Testing Library. |
| Versões | A entrada do README usa `vX.Y.Z`; o que muda no formato do cofre ou do protocolo exige versão nova e migração. |

## Regras de segurança que não se negociam

- **Conhecimento zero.** Nada em claro sai do aparelho: nem nota, nem título,
  nem nome de pasta. O servidor só guarda e repassa blobs cifrados.
- **Nada de segredo no repositório.** O TruffleHog barra o commit e varre o
  histórico inteiro na CI.
- **Teste nunca é desligado** para a CI passar. Se um teste quebrou, a causa é
  encontrada e corrigida.
- **Criptografia não é reinventada.** Primitivas vêm de crates auditados
  (`chacha20poly1305`, `argon2`, `x25519-dalek`, `ed25519-dalek`).
- **Testes de penetração só rodam localmente** (`scripts/seguranca/penetracao.sh`),
  nunca contra um servidor em produção.

Ao participar, você concorda em seguir o [Código de Conduta](CODE_OF_CONDUCT.md).
