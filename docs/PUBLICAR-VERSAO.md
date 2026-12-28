# Publicar uma versão

Como sai um instalador do Quark Notes e como quem já instalou recebe a versão nova.

## A ideia em uma imagem

Pense num laboratório que manda remédios. A **fábrica** (o GitHub Actions) monta as
caixas; o **lacre** (a assinatura) prova que a caixa é do laboratório; o **balcão** (a
página de versões do GitHub) entrega. O app instalado é a enfermeira: olha o balcão de
tempos em tempos, avisa que chegou remédio novo e só abre a caixa se o lacre for o do
laboratório e o lote do lacre for o lote anunciado.

Quem controla o carimbo do lacre controla o que entra no computador de todos os que
instalaram. Por isso a chave é a única parte que não pode ser perdida nem mostrada.

## Uma vez só: criar a chave de assinatura

No seu computador, com o Node.js instalado, fora da pasta do repositório:

```bash
npx @tauri-apps/cli@2.13.0 signer generate -w quark-notes.key
```

O comando pede uma senha e cria dois arquivos:

| Arquivo | O que é | Onde vai |
|---|---|---|
| `quark-notes.key` | a chave **privada**, o carimbo | segredo do ambiente `publicacao` no GitHub e uma cópia guardada fora dele |
| `quark-notes.key.pub` | a chave **pública**, que só confere | `plugins.updater.pubkey` em `apps/desktop/src-tauri/tauri.conf.json` |

1. No GitHub, abra **Settings > Environments > New environment** e crie o ambiente
   `publicacao`. Em **Deployment branches and tags**, escolha *Selected branches and tags*
   e acrescente só a `main`. É a sala onde o carimbo fica trancado: um trabalho rodado em
   outro ramo não entra nela.
2. Dentro desse ambiente, em **Environment secrets**, crie dois segredos:
   `TAURI_SIGNING_PRIVATE_KEY`, com o conteúdo do arquivo `quark-notes.key`, e
   `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, com a senha. Não os crie em *Repository secrets*:
   lá, quem pudesse enviar um ramo ao repositório conseguiria lê-los.
3. Guarde uma cópia da chave e da senha num gerenciador de senhas.
4. Coloque o conteúdo de `quark-notes.key.pub` no `pubkey`, num PR comum.

**Se a chave se perder**, os apps já instalados nunca mais aceitam uma atualização: cada
pessoa teria de baixar o instalador de novo, à mão. **Se ela vazar**, quem a tiver e
conseguir publicar na página de versões entrega um programa falso aos apps instalados.
Se vazar: apague os dois segredos do GitHub, troque a senha da conta, tire da página de
versões tudo o que você não reconhecer, crie uma chave nova, publique um instalador com
ela e avise as pessoas para baixá-lo à mão, porque os apps antigos seguem confiando na
chave velha.

A chave pública do projeto está no `pubkey` desde a v0.11.2. Um instalador montado antes
dela funciona, mas não procura atualização: quem o usa baixa o próximo à mão. O teste
`test_the_app_carries_a_whole_public_key` reprova uma chave cortada na cópia ou a privada
no lugar dela.

## A cada versão

1. Num PR, suba o número em `Cargo.toml` (`[workspace.package]`), rode
   `cargo check` na raiz e `cargo update --workspace` em `fuzz/`, para os dois
   `Cargo.lock` acompanharem, e escreva a versão no `CHANGELOG`. O
   teste `the_apps_version_is_the_newest_in_the_changelog` reprova se os dois
   discordarem. Se o que a pessoa precisa saber ao instalar mudou, atualize
   [`NOTAS-DA-VERSAO.md`](NOTAS-DA-VERSAO.md).
2. Depois da mesclagem, em **Actions > instaladores > Run workflow**, rode na `main`.
3. O workflow monta os pacotes em máquinas de cada sistema e abre o programa em cada uma.
   Depois, um trabalho à parte, que não compila nada, assina; `scripts/publicar.py` confere
   se todos vieram, se foram assinados com a chave do app e se a assinatura é desta versão.
   Só então um terceiro, sem a chave, deixa um **rascunho** em **Releases**.
4. Baixe do rascunho o instalador do seu sistema, instale e use.
5. Clique em **Publish release**. É esse clique que entrega a versão a todos. Deixe
   marcado "Set as the latest release" e desmarcado "Set as a pre-release": o app só
   enxerga a versão marcada como a mais nova.
6. **Só depois de publicar**, troque o número nos endereços de download dos quatro README,
   num PR. Antes disso, o botão levaria a uma página de erro. Um número antigo não quebra
   nada: a pessoa instala a versão anterior e o app oferece a nova. O teste
   `test_every_readme_offers_the_same_installers` reprova se um README ficar para trás.

## O que sai

| Sistema | Arquivo | Atualiza sozinho |
|---|---|---|
| Windows 10 e 11, 64 bits | `Quark-Notes_X_x64-setup.exe` | sim |
| macOS, Apple Silicon | `Quark-Notes_X_aarch64.dmg` | sim |
| macOS, Intel | `Quark-Notes_X_x64.dmg` | sim |
| Linux, qualquer distribuição recente | `Quark-Notes_X_amd64.AppImage` | sim |
| Debian e Ubuntu | `Quark-Notes_X_amd64.deb` | sim, com a senha de administrador |

`latest.json` é o que o app lê, os `.sig` são os lacres, `.app.tar.gz` é a atualização do
Mac e `SHA256SUMS` traz a soma de cada arquivo.

O `.deb` instala o `llama-server` em `/usr/bin`, o mesmo lugar do pacote `llama.cpp` de
algumas distribuições. Quem já tem esse pacote usa o AppImage.

## O que falta para uma instalação sem avisos

A assinatura acima protege as **atualizações**. O sistema operacional tem outro porteiro,
que pergunta quem é o fabricante na **primeira** instalação, e responder a ele custa
dinheiro:

- **Windows:** sem um certificado de assinatura de código, o SmartScreen mostra "O
  Windows protegeu o computador". A pessoa clica em *Mais informações* e em *Executar
  assim mesmo*.
- **macOS:** sem o Apple Developer Program (US$ 99 por ano) e a notarização, o sistema
  recusa a primeira abertura. A pessoa libera em *Ajustes do Sistema > Privacidade e
  Segurança > Abrir Mesmo Assim*. Como a assinatura local muda a cada versão, o macOS pode
  pedir de novo a permissão do microfone depois de uma atualização.

## Testar sem publicar

Um PR que mexe no empacotamento roda o mesmo trabalho sem chave e sem publicar. Os
instaladores ficam 7 dias na página da execução, em **Artifacts**.

## Antes de publicar a primeira

Publicar é abrir o app para outras pessoas, e o projeto tem uma lista própria para isso, o
[portão de abertura](PORTAO-DE-ABERTURA.md).
