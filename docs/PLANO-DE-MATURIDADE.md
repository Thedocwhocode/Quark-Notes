# Plano de maturidade do Quark Notes

> Do app que funciona ao app pronto para abrir: IA local, voz local, quatro idiomas
> e um ambiente de teste de verdade. Escrito em 30/11/2026.

Este plano junta, em ordem de execução, tudo o que falta para o Quark Notes chegar a
uma maturidade que permita abrir o projeto para outras pessoas: testar o Sync num
servidor real, falar a língua de quem chega (README e app em português, inglês,
espanhol e chinês), conversar com as notas e ditar texto **sem que nada saia do
computador**.

Números marcados com **(estimativa)** foram calculados a partir de premissas
declaradas aqui, não medidos. Cada fase termina com um critério de pronto que pode
ser verificado.

## Sumário

- [A ideia em uma frase](#a-ideia-em-uma-frase)
- [As fases](#as-fases)
- [Arquitetura da IA e da voz locais](#arquitetura-da-ia-e-da-voz-locais)
- [Fase 0 · Ambiente de teste na VPS](#fase-0--ambiente-de-teste-na-vps)
- [Fase 1 · README em quatro idiomas](#fase-1--readme-em-quatro-idiomas)
- [Fase 2 · Busca semântica](#fase-2--busca-semântica)
- [Fase 3 · Voz local com Whisper](#fase-3--voz-local-com-whisper)
- [Fase 4 · Pergunte às notas](#fase-4--pergunte-às-notas)
- [Fase 5 · Memória do agente](#fase-5--memória-do-agente)
- [Fase 6 · App em quatro idiomas e tradução de notas](#fase-6--app-em-quatro-idiomas-e-tradução-de-notas)
- [Fase 7 · Ferramentas do agente](#fase-7--ferramentas-do-agente)
- [Fase 8 · Portão de abertura](#fase-8--portão-de-abertura)
- [Fase 9 · Aba Científico](#fase-9--aba-científico)
- [Fase 10 · Auditoria da criptografia ponta a ponta](#fase-10--auditoria-da-criptografia-ponta-a-ponta)
- [Fase 11 · Modelos, tipos de nota e agentes de IA](#fase-11--modelos-tipos-de-nota-e-agentes-de-ia)
- [Fase 12 · Interface em Material 3 com o Material Web](#fase-12--interface-em-material-3-com-o-material-web)
- [Fase 13 · Dia a dia: planejador, pomodoro, tarefas e ferramentas](#fase-13--dia-a-dia-planejador-pomodoro-tarefas-e-ferramentas)
- [Fase 14 · Defesa dos arquivos enviados à nuvem](#fase-14--defesa-dos-arquivos-enviados-à-nuvem)
- [Fase 15 · Referências e ABNT](#fase-15--referências-e-abnt)
- [Fase 16 · Leitura e revisão de literatura](#fase-16--leitura-e-revisão-de-literatura)
- [Fase 17 · Escrita de tese e artigo](#fase-17--escrita-de-tese-e-artigo)
- [Fase 18 · Backlinks e grafo](#fase-18--backlinks-e-grafo)
- [Fase 19 · Publicação na web (avaliação)](#fase-19--publicação-na-web-avaliação)
- [Fase 20 · IA local multimodal, reuniões e conformidade](#fase-20--ia-local-multimodal-reuniões-e-conformidade)
- [Requisitos para rodar](#requisitos-para-rodar)
- [Custo do Sync](#custo-do-sync)
- [Riscos e decisões em aberto](#riscos-e-decisões-em-aberto)
- [Fontes](#fontes)

## A ideia em uma frase

O app ganha uma **biblioteca particular**: cada nota é lida, resumida em números (os
*embeddings*) e arquivada dentro do mesmo cofre cifrado onde ela já mora. Quando você
pergunta algo, o app busca os trechos certos e entrega para um modelo de linguagem que
roda na sua máquina, que responde citando as notas de onde tirou cada afirmação. A voz
segue o mesmo princípio: o áudio é transcrito no próprio aparelho.

> **Analogia.** Pense num bibliotecário que nunca sai do prédio. Ele tem um fichário
> (os vetores) que diz em que estante está cada assunto, um leitor rápido (o modelo
> local) que lê só as páginas trazidas, e um estenógrafo (o Whisper) que anota o que
> você dita. Nenhum livro vai para fora; quem sai, quando você quer, é só a cópia
> lacrada que o Sync guarda na nuvem, e nem o carteiro consegue abrir o envelope.

## As fases

> **Em pausa desde 24/12/2026:** por decisão do dono do projeto, o app roda só no
> computador de cada pessoa, sem VPS. A fase 0 e o portão de abertura (fase 8), que
> dependem do Sync na VPS, estão em pausa, assim como o que esperava por eles (o
> encurtador de link, o Weblate e o LibreTranslate). O texto dessas fases fica como
> estava, para quando voltarem. O servidor de sincronização segue no repositório,
> opcional para quem quiser rodar o seu.

![Fases do plano de maturidade](diagrams/plano-maturidade.png)

| Fase | Entrega | Depende de | Hardware extra |
|---|---|---|---|
| 0 | Sync rodando na VPS da Hostinger, com TLS e backup (em pausa) | nada | nenhum |
| 1 | README em pt-BR, inglês, espanhol e chinês | nada | nenhum |
| 2 | Busca semântica nas notas | nada | nenhum (4 GB de RAM bastam) |
| 3 | Ditado e transcrição de áudio com Whisper local | nada | ~1 GB de RAM |
| 4 | Pergunte às notas, com citações | fase 2 | 8 GB de RAM no mínimo |
| 5 | Memória do agente entre conversas | fase 4 | o mesmo da fase 4 |
| 6 | App em quatro idiomas e tradução local de notas | fase 4 para a tradução | o mesmo da fase 4 |
| 7 | Ferramentas do agente: resumo, quadro, diagramas | fases 4 e 5 | 8B recomendado |
| 8 | Portão de abertura: critérios para abrir o projeto | todas | nenhum |
| 9 | Aba Científico: biblioteca de artigos, pastas com ícones e cores, capas | fases 2 e 4, anexos cifrados | o mesmo da fase 4 |
| 10 | Auditoria da criptografia ponta a ponta, com um playground que mostra o que o servidor vê | todas as anteriores | nenhum |
| 11 | Modelos de página, novos tipos de nota, IA na escrita, servidor MCP e CLI para agentes (no aparelho ou pela nuvem), a IA de sua escolha com a sua chave (BYOK) e um painel em Configurações para ligar cada um e criar tokens | fase 2; fase 4 para a IA na escrita | o mesmo da fase 4 para a IA |
| 12 | Interface migrada do MUI para o Material Web, os componentes oficiais do Material 3 | nada | nenhum |
| 13 | Dia a dia: planejador, tarefas, pomodoro, QR code e encurtador de link | nada para o núcleo; fase 0 para o encurtador; fase 4 para a ajuda opcional do modelo | nenhum |
| 14 | Defesa dos arquivos enviados à nuvem: o servidor não interpreta, cotas, isolamento, inspeção no aparelho | fase 0 para o deploy; fase 10 para o manifesto e os envelopes híbridos | nenhum |
| 15 | Referências e ABNT: motor de citações CSL, verificador, ponte com o Zotero, citar por DOI ou PMID, alerta de retratação | fase 9 | nenhum |
| 16 | Leitura e revisão de literatura: destaques que viram notas, matriz de extração, triagem e PRISMA 2020, revisão espaçada | fases 9 e 15; fase 10 para a triagem a dois; fase 14 para abrir no leitor PDFs de outras pessoas | o mesmo da fase 4 para o preenchimento pela IA |
| 17 | Escrita de tese e artigo: modo tese ABNT, capítulos e versões, revisão do orientador, saída em DOCX e PDF | fases 15 e 16; fase 10 para a revisão compartilhada | nenhum |
| 18 | Backlinks e grafo: links entre notas, referências de volta, grafo local e global, quadro de cartões | nada para os links; fase 11 para filtrar por etiqueta | nenhum |
| 19 | Publicação na web, primeiro como avaliação: exportar o site de graça e, na versão em nuvem paga, publicar por link | fases 0, 10 e 14; cobrança antes da versão paga | nenhum no aparelho; um serviço separado na nuvem |
| 20 | Gemma 4 como modelo padrão (trocável), EmbeddingGemma 2 com busca por imagem e áudio, gravação e resumo de reuniões, atalho global de ditado e controles para HIPAA, ISO 27001, SOC 2 Type II e GDPR | fases 2, 3 e 4; fase 14 para ler anexos; fase 10 para o diário de acesso | 16 GB de RAM para o Gemma 4 E4B; o E2B e o Qwen3 continuam para máquinas menores |

As fases 0 a 3 são independentes e podem andar em paralelo. Cada uma entrega algo
que funciona sozinho: se o trabalho parasse em qualquer fase, o produto já seria
melhor do que hoje. A fase 9 vem depois do plano de IA e não faz parte do portão de
abertura. A fase 10 vem depois da 9, porque cada fase anterior abre um caminho novo
por onde um dado pode sair do aparelho, e a auditoria precisa olhar todos eles juntos.
A fase 13 traz o planejamento do dia para dentro do app; também fica fora do portão de
abertura, e o encurtador de link espera a VPS da fase 0.
A fase 14 prepara uma versão em nuvem: o que endurece o servidor (cotas, autorização,
isolamento do processo) entra junto com o deploy no Dokploy, e o resto antes de
qualquer versão em nuvem aberta ao público.
As fases 18 e 19 entraram em 04/12/2026, no fim da fila, depois das acadêmicas. A 18
não depende de nada que falte e pode subir na fila se fizer falta antes. A 19 começa
por uma avaliação: a publicação por link só sai depois da versão em nuvem (fases 0 e
14) e da cobrança. O painel de agentes de IA não virou fase nova: entrou na fase 11,
que já trazia o servidor MCP e a CLI.
A fase 20 entrou em 14/12/2026, depois da 19 e antes do deploy: o deploy só sai depois
dela, porque os controles de conformidade valem também para o servidor.

## Arquitetura da IA e da voz locais

![Arquitetura da IA e da voz locais](diagrams/ia-local.png)

Quatro decisões sustentam o desenho. Cada uma veio de um teste ou de uma limitação
real encontrada na pesquisa.

1. **Os vetores moram no cofre SQLCipher**, numa tabela `vec0` do
   [sqlite-vec](https://github.com/asg017/sqlite-vec). Um teste local mostrou que a
   extensão carrega dentro do banco cifrado, a busca kNN funciona e o arquivo no disco
   não mostra texto em claro. Por isso **não usamos o `rig-sqlite`**, que traz o
   próprio SQLite e entraria em conflito com o nosso: escrevemos um `VectorStoreIndex`
   próprio (cerca de 150 linhas) sobre a conexão que o `qn-store` já tem.
2. **O modelo de linguagem roda num processo à parte**: um sidecar do `llama.cpp`
   (`llama-server`) que só atende num socket Unix numa pasta privada (0700), falando com o
   [Rig](https://github.com/0xPlaygrounds/rig) 0.47 pelo provedor `llamacpp`. Assim
   usamos GPU (Metal, Vulkan, CUDA). O `rig-candle` ficou de fora porque hoje roda só
   em CPU e com contexto de 4.096 tokens.
3. **O Whisper roda dentro do núcleo** via [`whisper-rs`](https://codeberg.org/tazz4843/whisper-rs)
   0.16 (bindings do whisper.cpp, licença Unlicense), com as features `metal`, `vulkan`
   ou `cuda` conforme a plataforma. Como o `llama.cpp` está em outro processo, as duas
   cópias da biblioteca `ggml` não se encontram no mesmo binário.
4. **O fluxo é determinístico**: buscar primeiro, responder depois, sempre com
   citações. O agente não decide sozinho o que ler, o que deixa a resposta auditável e
   barata para modelos pequenos.

### O caminho de uma pergunta

1. **Pergunta**: digitada ou falada (o Whisper transcreve antes).
2. **Embedding**: a pergunta vira um vetor de 384 a 768 números, em cerca de 20 ms.
3. **Busca híbrida**: FTS5 (palavras) e `vec0` (significado), 20 candidatos de cada,
   unidos por *reciprocal rank fusion*.
4. **Corte**: os 6 melhores trechos, no máximo cerca de 3 mil tokens.
5. **LLM local**: Qwen3 pelo Rig, com resposta em streaming.
6. **Resposta com citações**: `[1]`, `[2]` clicáveis, que abrem a nota no trecho.

> **Por que híbrida.** A busca por palavras acha "Qwen3-4B" quando você digita
> "Qwen3-4B". A busca por significado acha "o modelo pequeno que escolhemos" quando
> você digita "qual LLM vamos usar". Uma é a memória literal, a outra é a memória de
> sentido; juntas erram muito menos que qualquer uma sozinha.

## Fase 0 · Ambiente de teste na VPS

> **Em pausa desde 24/12/2026:** sem VPS por ora; veja o aviso em [As fases](#as-fases).

**Objetivo:** testar o Sync com aparelhos de verdade, numa rede de verdade, antes de
qualquer usuário externo. A VPS da Hostinger que já roda o Dokploy recebe o servidor
como mais um serviço, então o custo extra é praticamente zero.

> **Analogia.** É o ensaio geral do teatro: mesmo palco, mesma luz, plateia vazia.
> Tudo o que quebrar aqui quebra sem ninguém ver.

**O que fazer**

1. `Dockerfile` multi-stage para o `qn-sync-server` (build com `cargo build --release`,
   imagem final mínima, usuário sem privilégios, `QN_BIND=0.0.0.0:8787`).
2. `deploy/docker-compose.yml` com o servidor e um Postgres 17, volume persistente
   para o banco e rede interna (o Postgres não fica exposto).
3. Aplicação no Dokploy apontando para o repositório, com domínio de teste
   (por exemplo `sync-teste.<seu-domínio>`) e TLS pelo Traefik do próprio Dokploy.
4. Variáveis `QN_DATABASE_URL`, `QN_SERVER_NAME` e `QN_CLIENT_IP_HEADER=X-Forwarded-For`
   guardadas no gerenciador de segredos, nunca no repositório.
5. Backup diário do Postgres para um object storage (R2 ou o backup do próprio Dokploy),
   com um teste de restauração antes de declarar pronto.
6. Checagem de saúde (`/health`) monitorada, e o app desktop com uma opção de servidor
   de teste nas configurações.

**Pronto quando:** dois aparelhos diferentes editam a mesma nota pela internet, o
servidor reinicia sem perder nada, um backup é restaurado com sucesso e o teste de
penetração local (`scripts/seguranca`) passa também contra o endereço da VPS.

## Fase 1 · README em quatro idiomas

**Objetivo:** quem chega ao repositório entende o projeto na própria língua. É a
porta de entrada para contribuidores de fora do Brasil.

**O que fazer**

1. Manter o `README.md` em português como fonte da verdade.
2. Criar `README.en.md`, `README.es.md` e `README.zh-CN.md`, com a mesma estrutura de
   seções e as mesmas imagens.
3. Uma linha de idiomas no topo de cada arquivo:
   `Português · English · Español · 简体中文`.
4. Um cabeçalho em cada tradução dizendo de qual versão do README em português ela
   foi feita, para que fique claro quando estiver desatualizada.
5. Na CI, um aviso (não um bloqueio) quando o README em português mudar sem que as
   traduções mudem no mesmo pull request.

**Pronto quando:** os quatro arquivos existem, apontam uns para os outros e o aviso da
CI funciona.

## Fase 2 · Busca semântica

**Objetivo:** achar notas pelo sentido, não só pelas palavras, em qualquer máquina.

**O que fazer**

1. Integrar [`fastembed`](https://github.com/Anush008/fastembed-rs) 7 com
   `multilingual-e5-small` (384 dimensões, licença MIT) como padrão.
2. Registrar o sqlite-vec no `qn-store` com `sqlite3_auto_extension` e criar a tabela
   `vec0` numa migração versionada.
3. Dividir as notas em trechos e indexar em segundo plano, só o que mudou desde a
   última vez (o Loro diz o que mudou).
4. Busca híbrida FTS5 + vetor com *reciprocal rank fusion*, exposta na barra de busca.
5. Implementar o `VectorStoreIndex` do Rig sobre essa tabela, para a fase 4 já
   encontrar tudo pronto.

**Pronto quando:** a busca acha uma nota por sinônimo, o arquivo do cofre continua sem
texto legível, e indexar 10 mil notas não trava a interface.

**Como ficou (v0.3.0).** Os itens 1 e 2 mudaram de ferramenta, não de objetivo. O modelo
é o mesmo multilingual-e5-small, mas roda no [candle](https://github.com/huggingface/candle)
(Rust puro) em vez do fastembed com ONNX, e os vetores ficam numa tabela comum do SQLCipher,
comparados um a um em Rust, em vez do sqlite-vec. O motivo: o workspace proíbe `unsafe`, e
registrar uma extensão em C no SQLite exige isso; a comparação um a um é exata e, num cofre
pessoal, leva poucos milissegundos. O item 3 usa uma impressão digital do texto em vez do
histórico do Loro, o que também cobre notas vindas da sincronização. O item 5 (Rig) fica
para a fase 4, sobre a mesma tabela.

## Fase 3 · Voz local com Whisper

**Objetivo:** ditar notas, transcrever áudios e perguntar por voz, com o áudio
processado só no aparelho.

> **Analogia.** O Whisper é um estenógrafo que trabalha na sua sala e não leva o
> caderno para casa. Você fala, ele escreve, e a gravação nunca sai pela porta.

**O que fazer**

1. Captura de áudio no núcleo Rust com `cpal` e reamostragem para 16 kHz mono, em vez
   do microfone da WebView, que se comporta de jeitos diferentes em cada sistema.
2. Transcrição com `whisper-rs` 0.16, usando a detecção de voz (VAD) do whisper.cpp
   para cortar silêncio e evitar texto inventado em trechos mudos.
3. Modelos baixados sob demanda, com verificação SHA-256:
   - **Padrão:** `small` quantizado (`ggml-small-q5_1`, cerca de 190 MB), bom para o
     português do Brasil.
   - **Máquinas fortes:** `large-v3-turbo` quantizado (`ggml-large-v3-turbo-q5_0`,
     cerca de 574 MB), mais preciso.
   - **Máquinas fracas:** `base` quantizado (`ggml-base-q5_1`, cerca de 60 MB).
4. Três usos na interface:
   - **Ditado:** um botão de microfone no editor; o texto entra no cursor em tempo
     quase real.
   - **Transcrever áudio:** um arquivo de áudio escolhido pelo usuário vira texto com
     marcas de tempo dentro da nota. O arquivo é lido na memória e não fica guardado.
   - **Perguntar por voz:** a transcrição alimenta a pergunta da fase 4 (fica para
     quando a fase 4 existir).
5. O fluxo "ditar, transcrever, lapidar": o texto cru entra na nota e, quando houver
   LLM (fase 4), o agente propõe uma versão revisada como sugestão que você aceita ou
   recusa.
6. Guardar o próprio áudio dentro da nota, cifrado no cofre, depende de um sistema de
   anexos que o app ainda não tem (a fase 9 também precisa dele). Até lá, o áudio é
   transcrito e descartado, e só o texto entra no cofre.

**Andamento (v0.3.1):** ditado pelo microfone com o texto entrando no cursor a cada
pausa, transcrição de arquivo (WAV, MP3, M4A/AAC, OGG e FLAC, até uma hora), três
modelos baixados sob demanda e conferidos por SHA-256, idioma escolhido na janela
**Voz** e detecção de voz para não inventar texto no silêncio. O som fica só na
memória e é apagado (`zeroize`) assim que vira texto.

**Pronto quando:** um minuto de fala em português vira texto em menos de um minuto
numa máquina sem GPU **(estimativa)**, a transcrição funciona sem internet e nenhum
áudio aparece fora do cofre.

## Fase 4 · Pergunte às notas

**Objetivo:** o marco do plano. Perguntar em linguagem natural e receber uma resposta
com as notas citadas.

**O que fazer**

1. Empacotar o `llama-server` como sidecar do Tauri, um binário por plataforma (Vulkan
   no Windows e no Linux, Metal no macOS, CUDA como download opcional).
2. Um assistente de primeira execução que mede RAM e GPU, sugere o modelo e baixa o
   GGUF com verificação SHA-256.
3. Conectar pelo provedor `llamacpp` do Rig por um socket Unix numa pasta 0700 nova a
   cada execução, token entregue por pipe (fora do ambiente), memória do app fechada no Linux
   (a do servidor fica fora dessa proteção), conferindo o processo do outro lado em cada
   conexão que leva o token ou um trecho, antes de enviar qualquer byte (só a sondagem
   `GET /health` da partida, fixa e sem nada secreto, vai sem conferir), e um token gerado
   a cada execução.
4. O pipeline determinístico descrito acima, com resposta em streaming e citações
   clicáveis.
5. Um conjunto de perguntas de avaliação (umas 50, sobre um cofre de exemplo) rodado na
   CI para medir se a resposta cita a nota certa.

**Pronto quando:** a resposta cita a nota certa em pelo menos 8 de cada 10 perguntas do
conjunto de avaliação **(meta inicial)**, e nada sai da máquina (verificado com o
tráfego de rede monitorado durante o teste).

## Fase 5 · Memória do agente

**Objetivo:** conversas que continuam de onde pararam e um agente que lembra suas
preferências.

**O que fazer**

1. Implementar o `AsyncStore` do `rig-memory` sobre o cofre (sessões de chat e fatos
   lembrados), em vez do armazenamento em arquivos JSONL.
2. Tela para ver, editar e apagar o que o agente lembra.
3. A memória sincroniza cifrada como qualquer nota, se o Sync estiver ligado.

**Andamento (v0.5.0):** feito sem o `rig-memory`. O plano pedia o `AsyncStore` dele,
mas o cofre já guarda, cifra e sincroniza notas, e uma dependência nova só para
repetir isso traria outra camada de arquivos para proteger. As conversas e as
lembranças viraram dois tipos novos de nota (`chat` e `memory`), fora da lista, da
busca, do índice de vetores e do compartilhamento. Cada mensagem é um valor próprio
no mapa CRDT da conversa, então dois aparelhos escrevendo na mesma conversa não se
atropelam. Apagar uma lembrança apaga a nota do banco (com `secure_delete`), dos
outros aparelhos pelo manifesto, e editar uma lembrança troca por uma nota nova,
para o texto antigo não ficar no histórico de edições. O modelo lê as lembranças
como preferências (nunca como fonte) e as três últimas perguntas da conversa, sem
as marcas `[n]` antigas; a busca de trechos junta a pergunta anterior com a atual
para entender "e o exame?". "Lembre que …" guarda a lembrança sem chamar o modelo.

Ficou para depois: o servidor do Sync não tem mensagem de apagar, então as cópias
cifradas de uma lembrança esquecida continuam lá (ilegíveis sem a chave), e o
histórico do manifesto ainda guarda a chave da nota embrulhada pela chave da conta.
Um "apagar no servidor" e a rotação dessa chave entram na fase 10. Versões antigas
do app mostram conversas e lembranças como notas de texto; atualize todos os
aparelhos.

**Pronto quando:** fechar e abrir o app mantém a conversa, e apagar uma lembrança
remove ela de verdade (inclusive do índice de vetores).

## Fase 6 · App em quatro idiomas e tradução de notas

**Objetivo:** o app inteiro em português, inglês, espanhol e chinês, e uma função
"traduzir nota" que roda no aparelho.

> **Analogia.** Traduzir a interface é trocar as placas do prédio; traduzir as notas é
> ter um intérprete na sala. São trabalhos diferentes, com ferramentas diferentes.

### Traduzir a interface

1. Extrair todas as frases da interface React para arquivos por idioma com
   [`react-i18next`](https://react.i18next.com/) (`locales/pt-BR.json`, `en.json`,
   `es.json`, `zh-CN.json`).
2. Mensagens que saem do núcleo Rust (erros, avisos) com chaves estáveis, traduzidas na
   interface, para que o Rust não precise conhecer idiomas.
3. Datas, números e plurais com a API `Intl` do navegador.
4. O fluxo de tradução com o **[Weblate](https://weblate.org/)**, plataforma de tradução
   de código aberto, hospedado na mesma VPS da fase 0. O plano gratuito do Weblate na
   nuvem é só para projetos livres e públicos, então a hospedagem própria é o caminho
   enquanto o app não tiver licença aberta.
5. Sugestões automáticas no Weblate com o **[LibreTranslate](https://libretranslate.com/)**
   (motor Argos Translate) também na VPS, sempre revisadas por uma pessoa antes de
   entrar no app. O LibreTranslate é AGPL-3.0 e roda como serviço separado, sem ser
   embutido no app.
6. Uma checagem na CI que falha se uma frase nova aparecer na interface sem chave de
   tradução.

### Traduzir notas no aparelho

1. A função "traduzir nota" usa o mesmo Qwen3 da fase 4, que lida bem com português,
   inglês, espanhol e chinês. Nenhum motor novo, nenhum download extra.
2. A tradução entra como uma nota nova ligada à original (ou como sugestão no lugar),
   preservando a formatação do Quarkdown.
3. Para máquinas sem LLM, a alternativa leve a avaliar são os modelos Bergamot (os
   mesmos da tradução offline do Firefox) ou os pacotes do Argos Translate (MIT/CC0).

**Andamento (v0.6.0):** a interface está nos quatro idiomas, feita sem o
`react-i18next`. Um módulo pequeno do próprio app lê os mesmos arquivos JSON no formato
do i18next (`apps/desktop/src/i18n/locales/<idioma>/<espaço>.json`), então o Weblate
continua lendo tudo sem conversão, e o app não ganha uma dependência só para trocar
frases. Datas, números, listas e plurais usam `Intl`. As mensagens do Rust viraram
códigos com valores (`Msg`), traduzidos na janela; o Rust não conhece nenhum idioma. A
checagem `pnpm lint` falha com frase sem chave, chave faltando num idioma, `{{…}}`
diferentes entre idiomas, chave sem uso ou código do Rust sem frase. O idioma é trocado
pelo botão **Idioma** na barra lateral e na tela do cofre, sem reiniciar.

Ficou para depois: o Weblate e o LibreTranslate entram com a VPS, no fim do plano. O
detalhe técnico de alguns erros (o texto de uma biblioteca, os erros de leitura que o
Sync junta, os `Invalid` e `NotFound` do núcleo) continua em inglês dentro da frase
traduzida.

**Andamento (v0.6.1):** a tradução de notas usa o mesmo Qwen3 e o mesmo servidor local
de "Pergunte às notas". A nota é desmontada antes de ir ao modelo: as marcas de cada
linha (título, lista, tarefa, citação, recuo) ficam de fora, e fórmulas, código,
chamadas de função, endereços de links e barras de tabela viram marcas numeradas que o
modelo só copia. Cada resposta é conferida (mesmas linhas, cada marca uma vez); a que
falha é pedida de novo e depois linha por linha, e o que ainda falha fica no idioma
original, contado no aviso final. O resultado entra como nota nova na mesma pasta, com
uma linha no fim que nomeia a original. A alternativa leve para máquinas sem LLM
(Bergamot ou Argos) continua em avaliação.

**Pronto quando:** trocar o idioma nas configurações muda a interface inteira sem
reiniciar, nenhuma frase fica em português no modo inglês, e uma nota traduzida
mantém títulos, listas e fórmulas.

## Fase 7 · Ferramentas do agente

**Objetivo:** o agente passa de leitor a colaborador.

1. Ferramentas tipadas do núcleo: resumir nota, inserir trecho, criar nota, montar
   lista de tarefas.
2. Ações no quadro (`qn-canvas`): o modelo emite ações (criar forma, conectar, alinhar)
   que o núcleo valida antes de aplicar; diagramas podem vir em Mermaid e virar
   elementos editáveis.
3. Toda mudança do agente entra pelo Loro, como a de qualquer colaborador: aparece no
   histórico, pode ser desfeita com Ctrl+Z e sincroniza cifrada.
4. Nuvem só por escolha explícita, com a chave do próprio usuário.

**Pronto quando:** o agente cria um diagrama a partir de uma nota e a mudança pode ser
desfeita como qualquer edição.

**Andamento (v0.7.0):** o botão **Diagrama** do quadro já cria um fluxograma a partir de
uma nota com o Qwen3 local (ou de Mermaid colado). O modelo escreve Mermaid, o leitor do
`qn-canvas` confere e recusa o que não entende, com uma nova tentativa que leva o motivo,
e o diagrama entra como formas comuns, numa transação só, pelo Loro: um Ctrl+Z desfaz
tudo e a mudança sincroniza cifrada.

**Andamento (v0.7.1):** o botão **Assistente** do editor de texto resume a nota, monta a
lista de tarefas e escreve um trecho a pedido, com o mesmo Qwen3 local. O núcleo confere o
rascunho antes de mostrá-lo (tarefas só como linhas `- [ ]`, sem repetidas; blocos abertos
fechados; uma nova tentativa com o motivo), e nada muda até a pessoa escolher: inserir na
nota, como uma edição comum do editor que segue pelo Loro e sai com um Ctrl+Z, ou criar uma
nota nova na mesma pasta, que nomeia a original.

**Andamento (v0.7.2):** o botão **Organizar** do quadro recebe um pedido em palavras
("ligue a coleta à análise e alinhe tudo à esquerda") e o Qwen3 local o transforma em ações
soltas: conectar, alinhar, espaçar e acrescentar formas. O modelo vê só uma lista numerada
das formas; o núcleo confere cada linha contra essa lista antes de aplicar, recusa o que
não entende com o número da linha (com uma nova tentativa que leva o motivo), e tudo entra
numa transação só, pelo Loro: um Ctrl+Z desfaz e a mudança sincroniza cifrada. Falta a
nuvem com a chave do usuário.

**Andamento (v0.7.4):** a nuvem entrou por escolha explícita, com a chave da própria
pessoa. A chave da API da Anthropic fica cifrada no cofre do aparelho, fora da
sincronização, e só é lida com a nuvem ligada; a janela nunca a vê de volta. Ligada, as
cinco funções do modelo (perguntas, tradução, diagrama, assistente e Organizar) respondem
pelo `claude-opus-5-5`, mandando só o que já mandavam ao modelo local, por HTTPS. O cliente
fala HTTP direto com a API, pelo `ureq` que já baixava os modelos, em vez do provedor do
`rig`, que traria cerca de 25 crates novos (entre eles uma biblioteca de criptografia em C).
Os testes usam um servidor falso local. Com isso os quatro itens da fase estão feitos;
faltam os prints novos do README, que precisam do app rodando com um modelo baixado.

## Fase 8 · Portão de abertura

> **Em pausa desde 24/12/2026:** o primeiro item pede o Sync na VPS, que está em
> pausa; veja o aviso em [As fases](#as-fases).

**Objetivo:** uma lista objetiva do que precisa estar verdadeiro antes de abrir o
projeto para outras pessoas. O estado de cada item, com a prova e o que falta,
fica em [`PORTAO-DE-ABERTURA.md`](PORTAO-DE-ABERTURA.md).

- [ ] Sync rodando na VPS há pelo menos 30 dias sem perda de dados.
- [x] Teste de penetração local e as verificações de segurança da CI verdes.
- [x] README nos quatro idiomas e interface nos quatro idiomas.
- [x] `CONTRIBUTING.md` com o passo a passo para rodar a IA local em modo de
      desenvolvimento.
- [ ] Requisitos de máquina medidos em pelo menos três computadores (notebook só com
      CPU, PC com GPU de 8 GB, Mac com Apple Silicon).
- [x] Modelos e dependências com licenças revisadas e listadas
      ([`LICENCAS.md`](LICENCAS.md), conferido pelo portão).
- [ ] Decisão sobre a licença do app (proprietária, e assim fica durante o teste com
      convidados, decidido em 25/12/2026; o motor `engine/` já é GPL-3.0).

## Fase 9 · Aba Científico

**Objetivo:** uma biblioteca de artigos científicos dentro do cofre, no espírito do
Zotero, em que a IA local preenche a ficha de cada artigo. Vem depois das fases de IA,
porque usa a busca da fase 2 e o modelo da fase 4.

1. **Guardar o arquivo.** O PDF entra como anexo cifrado, com chave própria, como as
   notas. O app reconhece o mesmo artigo pelo DOI ou pelo hash do arquivo e não guarda
   duas vezes.
   *Feito:* na v0.9.3, com "Adicionar PDF…" no menu das pastas e "Anexar PDF" na nota;
   cada arquivo tem chave própria, embrulhada pela Master Key, e fica em pedaços de
   1 MiB cifrados com o lugar de cada um.
   *Feito:* a parte E na v0.9.6. Os PDFs vão aos outros aparelhos da conta em pedaços
   cifrados, sob nomes aleatórios e ids com chave; o hash do arquivo nunca sai do cofre.
2. **Metadados em camadas, do mais barato ao mais caro:**
   - o DOI e os metadados que já vêm dentro do PDF;
   - o modelo local lê as primeiras páginas e devolve título, autores, revista, ano,
     DOI e tipo de estudo num formato fixo (JSON validado pelo núcleo), em vez de texto
     livre;
   - o GROBID (Apache-2.0), feito para ler artigos, entra como opção para quem quiser
     mais precisão nas referências;
   - consultar o DOI no Crossref ou no OpenAlex só com permissão explícita, porque a
     consulta revela o que a pessoa está lendo.
   A ficha fica guardada em CSL-JSON, o formato que os gerenciadores de referência já
   entendem.
   *Feito:* a primeira camada na v0.9.3 (XMP, dicionário Info e o DOI no texto das duas
   primeiras páginas, lidos com o `lopdf`).
   *Feito:* a segunda camada na v0.9.7. "Preencher pelo PDF", na linha "Ficha do artigo"
   da nota, faz o modelo ler as duas primeiras páginas; o núcleo confere o JSON e só
   guarda o que as páginas imprimem, e só nos campos vazios da ficha.
   *Feito:* a consulta ao Crossref e ao OpenAlex na v0.9.8. "Buscar na internet", com um
   DOI na ficha, pergunta antes de cada busca (mostra o DOI, avisa o que o serviço fica
   sabendo e deixa escolher o serviço); só o DOI sai, e a resposta só preenche campos
   vazios, descartada se falar de outro DOI.
   *Feito:* o GROBID na v0.9.9, opcional. Com o endereço do servidor da pessoa (http só
   neste computador; https em outra máquina, com pergunta antes de cada leitura), "Ler
   com o GROBID" envia uma cópia das duas primeiras páginas, sem anotações nem
   metadados, e com a consolidação no Crossref desligada; o que volta passa pelas
   mesmas regras do modelo.
3. **Resumo estruturado com o modelo certo para cada estudo.** O modelo primeiro
   classifica o desenho do estudo e depois escolhe o roteiro:
   - ensaio de intervenção: PICOT (população, intervenção, comparação, desfecho, tempo);
   - estudo observacional de exposição: PECO;
   - acurácia diagnóstica: PIRD (população, teste índice, padrão de referência,
     diagnóstico);
   - estudo qualitativo: SPIDER;
   - revisão de escopo: PCC (população, conceito, contexto);
   - fora da saúde: objetivo, método, resultados e conclusão.
   Cada campo aponta a página e o trecho de onde veio, como as citações da fase 4. O que
   o modelo não achar fica marcado como "não encontrado", nunca inventado, e a pessoa
   pode corrigir qualquer campo.
   *Feito:* na v0.9.11, com "Resumir pelo PDF" na linha "Resumo estruturado", abaixo da
   ficha. O modelo lê o começo do PDF (até quatro páginas, cerca de 8 mil caracteres); sem
   tipo de estudo na ficha, classifica antes. Cada campo só fica se o trecho está impresso
   nas páginas e, ao redor dele, estão os mesmos números (pelo valor), pelo menos metade
   das palavras e a mesma negação; a pessoa corrige qualquer campo, e uma nova leitura no
   mesmo roteiro mantém o que ela corrigiu, mesmo vindo de outro aparelho.
4. **Organização.** As pastas e subpastas já existem no cofre; a aba Científico é uma
   vista de biblioteca sobre elas, com colunas (autor, ano, revista, tipo de estudo),
   filtros e busca semântica dentro dos artigos.
   *Feito (primeira parte):* na v0.9.12, a vista de biblioteca. Não há uma aba à parte: o
   botão "Ver como biblioteca", na lista de notas, troca o editor por uma tabela com os
   artigos da pasta escolhida e das pastas dentro dela (ou das notas sem pasta, ou de
   todas), com título, autores, ano, periódico, tipo de estudo e PDFs, ordenação por
   qualquer coluna e filtros por palavras, tipo de estudo e anos.
   *Feito (segunda parte):* na v0.9.13, a busca dentro do texto dos PDFs, por palavras e
   por sentido. Com o modelo de busca por sentido ligado, o app lê cada PDF uma vez, em
   segundo plano e depois das notas, e guarda no cofre os trechos com a página de cada
   um (até 500 páginas e 300 trechos por PDF). A barra de busca junta os PDFs às notas e
   diz a página ("no PDF, p. 2"); na tabela da biblioteca, o filtro de palavras também
   procura nos PDFs e mostra o trecho e a página abaixo do título. Um PDF que só traz
   imagens de texto não tem o que ler.
5. **Entrada e saída.** Importar uma biblioteca do Zotero pelos formatos de exportação
   dele (BibTeX, RIS ou CSL-JSON) e exportar as referências nos mesmos formatos. A
   leitura e a escrita ficam em Rust, no crate `qn-cite`, sem dependência nova; o
   citation-js (MIT), que estava previsto, ficou dispensado. O código do Zotero é AGPL e
   não entra no app; só os formatos abertos.
   *Feito:* a conversão dos três formatos, o DOI e a deduplicação na v0.9.0; a
   importação e a exportação pelo menu das pastas na v0.9.1.
6. **Capas em Quarkdown.** Uma capa é um modelo do motor que recebe os dados da nota.
   A capa científica mostra título, autores, revista, ano, tipo de estudo, ícone e cor
   da pasta; a capa de nota comum mostra título, subtítulo, data e uma imagem. A capa
   aparece como miniatura na lista e como primeira página no PDF exportado. O app traz
   uma galeria de modelos, e qualquer um pode criar o seu.
   *Feito (primeira parte), na v0.9.15:* quatro modelos embutidos (científica,
   científica com faixa, nota e nota colorida), a miniatura na lista de notas, o botão
   "Capa" na barra da nota com a galeria desenhada com os dados da própria nota, e o
   editor de modelo com prévia ao vivo e os problemas por linha e coluna. Os dados da
   nota chegam ao motor como arquivos lidos com `.read {campo}` e aparecem como texto
   puro, nunca como comando; a miniatura não carrega nada de fora. Os modelos e a
   escolha de cada nota ficam no manifesto cifrado e sincronizam. Ficam para depois: a
   capa como primeira página do PDF exportado (junto com o item 5 da fase 11), a imagem
   da capa de nota comum (quando a nota tiver imagens) e o ícone da pasta na capa
   científica.
7. **Ícones e cores nas pastas.** Ícones em SVG, embutidos no app e usados sem
   internet, de conjuntos abertos com licença conferida no npm em 30/11/2026:
   - Tabler Icons (MIT) e Phosphor (MIT): os conjuntos gerais, com temas de várias
     profissões (direito, engenharia, educação, artes, finanças, tecnologia);
   - Lucide (ISC, uma licença equivalente à MIT);
   - Healthicons (CC0, domínio público): o conjunto da área da saúde, feito para saúde
     pública. Não é MIT, mas é ainda mais livre: não exige nem atribuição.
   A escolha tem busca por nome e por tema. As cores vêm de uma paleta fixa, conferida
   em contraste nos temas claro e escuro, mais uma cor livre. Ícone e cor ficam
   guardados cifrados junto com a pasta e sincronizam como o resto. Os créditos dos
   conjuntos ficam num arquivo de avisos de terceiros.
   *Feito:* na v0.9.2, com "Ícone e cor…" no menu das pastas, os 4 conjuntos (cerca de
   10 mil ícones, conferidos no build), 12 temas, 11 cores da paleta e a cor livre, e os
   créditos em [`AVISOS-DE-TERCEIROS.md`](AVISOS-DE-TERCEIROS.md). Na v0.9.4 os catálogos
   passaram a levar só uma lista escolhida a dedo (664 ícones, cerca de 0,6 MB), em
   [`scripts/folder-icons-list.mjs`](../apps/desktop/scripts/folder-icons-list.mjs).

**Pronto quando:** em 9 de cada 10 artigos de um conjunto de teste, título, autores,
ano e DOI saem certos sem ajuste manual; cada campo do resumo aponta a página de onde
veio; uma biblioteca exportada em BibTeX abre no Zotero; e o ícone e a cor de uma pasta
aparecem iguais em dois aparelhos.

*Capturas:* na v0.9.16, as do README para a fase 9 (a biblioteca, a ficha do artigo, a
galeria de capas e o editor de modelo), feitas com o cofre de demonstração.

## Fase 10 · Auditoria da criptografia ponta a ponta

**Objetivo:** provar, com testes e não só com a arquitetura no papel, que nada do que
você escreve sai do aparelho em claro, e que a criptografia aguenta um atacante que
tem o servidor inteiro nas mãos.

**Por que agora:** a base já foi desenhada para isso. O `qn-crypto` é escrito em Rust,
sem código `unsafe`, e segue uma hierarquia de conhecimento zero: a senha passa pelo
Argon2id (64 MiB, 3 passadas) e destrava uma chave mestra aleatória; dela saem, por
HKDF, a chave do SQLCipher, a identidade X25519 e Ed25519 e as chaves de cada nota,
cifradas com XChaCha20-Poly1305. O servidor do Sync só recebe texto cifrado, chaves
embrulhadas e chaves públicas. Mas as fases 2 a 9 abriram caminhos novos: vetores da
busca, áudio da voz, conversas com o agente, PDFs da aba Científico, downloads de
modelos. Uma arquitetura boa no começo pode vazar pelas bordas que vieram depois, e é
por isso que a auditoria vem no fim.

**Inspiração:** o playground do [LiveNotes](https://www.livenotes.com.br/#playground),
que mostra ao usuário a criptografia acontecendo. A página é montada em JavaScript, então
a comparação ponto a ponto com ela é feita no início da fase, lendo a página num
navegador. Lá a arquitetura é em Python; aqui a mesma ideia fica no núcleo em Rust, que
dá desempenho e segurança de memória sem coletor de lixo.

**Entregas:**

1. **Modelo de ameaças escrito** (feito na v0.9.18, em [MODELO-DE-AMEACAS.md](MODELO-DE-AMEACAS.md),
   com treze achados ligados às entregas abaixo): quem pode atacar (operador do servidor, quem rouba
   o banco, quem rouba o notebook desligado, quem rouba o notebook ligado, quem recebe
   uma nota compartilhada) e o que cada um consegue ou não consegue ver.
2. **Teste de "nada em claro"** (feito na v0.9.19, em
   `crates/qn-sync-client/tests/nada_em_claro.rs`; os áudios não entram porque o app nunca
   os guarda, e o texto que a voz produz está coberto): um teste de ponta a ponta grava todo o tráfego entre
   dois aparelhos e o servidor, mais o banco do servidor e os arquivos do cofre, e
   procura neles frases conhecidas das notas, dos títulos, dos anexos, dos áudios e
   das conversas. Uma única ocorrência reprova o teste. Ele entra no portão da CI.
3. **Revisão das primitivas** (primeira parte feita na v0.9.20, em
   [REVISAO-DAS-PRIMITIVAS.md](REVISAO-DAS-PRIMITIVAS.md), com os achados 12 e 13 do
   modelo de ameaças fechados; faltam os achados 1, edições assinadas, e 8, rotação da
   chave mestra): nonces nunca repetidos, dados associados ligando cada
   texto cifrado ao seu dono e à sua versão, parâmetros do Argon2id conferidos com a
   recomendação atual da OWASP, troca de chaves por época, chaves apagadas da memória
   (`zeroize`) ao trancar o cofre.
4. **Vazamento de metadados** (feito na v0.9.41, em [METADADOS.md](METADADOS.md), com o
   achado 6 do modelo de ameaças tratado; o teste
   `crates/qn-sync-client/tests/metadados.rs` mede o que o servidor guarda): medir o que
   o servidor ainda deduz sem ler nada, como o tamanho das notas, a hora das edições e
   quantas notas existem, e decidir o que esconder com preenchimento ou lotes. Ficou o
   preenchimento de tudo o que é selado e ids sorteados; a hora das edições, a contagem
   e quem compartilha com quem ficam à vista, com o motivo escrito.
5. **Fuzzing e testes de propriedade** (feito na v0.9.42) nas funções que abrem dados
   vindos de fora (envelopes de compartilhamento, mensagens do Sync, cabeçalho do
   cofre), mais `cargo audit` e `cargo deny` na CI para dependências com falha
   conhecida. Ficou o `proptest`, que roda no Rust estável e na CI de sempre:
   `crates/qn-crypto/tests/propriedades.rs` e `crates/qn-sync-proto/tests/propriedades.rs`
   mudam um bit, cortam ou aumentam cada blob, envelope, época, cabeçalho e quadro do
   protocolo, e conferem que nada abre e nada derruba o app, com 256 casos por teste no
   portão e 4.096 no workflow de segurança. Achou um ponto real, o achado 16 do modelo
   de ameaças, fechado na mesma versão. Para as dependências entrou só o `cargo deny`
   (`deny.toml`, job em `.github/workflows/seguranca.yml`), porque o `cargo audit` lê a
   mesma base RustSec e o `cargo deny` confere também licenças e origens; as exceções
   ficam no arquivo com motivo e data. O fuzzing guiado por cobertura (`cargo-fuzz`)
   entrou na v0.9.44, aprovado, como ferramenta de desenvolvimento fora do app: quatro
   alvos nos leitores de dados de fora, rodando na CI ([FUZZING.md](FUZZING.md)).
6. **Playground no app** (feito na v0.9.43): uma tela que mostra, lado a lado, a nota
   como você a vê e o que o servidor recebe, para qualquer pessoa conferir com os
   próprios olhos. O botão de olho no editor (documento e quadro) abre "O que o servidor
   vê desta nota". O lado direito não é um desenho: `Workspace::playground`
   (`crates/qn-core/src/playground.rs`) assina e cifra uma cópia inteira da nota pelo
   mesmo caminho de cada edição (`sign_outgoing` e `NoteKey::seal_update`), monta a
   mensagem do Sync e mostra as partes do blob (versão da chave e id da peça, em claro;
   nonce; o começo do texto cifrado; a etiqueta), o documento no servidor e a conta, os
   tamanhos e três conferências feitas nos bytes de verdade: abre de volta com a chave
   da nota, não abre com outra chave da mesma versão e nenhuma palavra da nota aparece
   em claro. Nada é enviado. Uma nota compartilhada só para leitura, ou à espera do
   passe do dono, mostra por que nada iria. Com a IA na nuvem ligada, a tela avisa que
   as tarefas de IA mandam o texto à Anthropic protegido só pelo TLS (achado 9).
7. **Apagar no servidor** (feito na v0.9.47, em três partes): antes uma nota apagada para sempre (ou uma lembrança
   esquecida, da fase 5) sumia dos aparelhos, mas as cópias cifradas continuavam no
   servidor do Sync e o histórico do manifesto guardava a chave dela embrulhada. Entra
   uma mensagem de apagar no protocolo, a compactação do manifesto descarta as chaves
   de notas apagadas, e um teste próprio de apagamento confere que o servidor não tem
   mais nenhuma cópia da nota e que o histórico do manifesto não guarda mais chave
   embrulhada que a abra. O teste de "nada em claro" continua à parte, porque cópias
   cifradas passariam nele sem terem sido apagadas. Dividida em três partes:
   - **7a, feita na v0.9.45:** protocolo 5 com `ClientMsg::DeleteDoc` e
     `ServerMsg::Deleted`. O aparelho que apaga uma nota própria pede ao servidor que
     apague o documento dela e o de cada anexo, depois que o manifesto que a tira está
     todo lá; o pedido fica no cofre até a resposta, preso ao servidor a que pertence.
     O servidor apaga registro, membros e envelopes de convite da nota (os gravados
     antes da v0.9.45 não dizem a que nota pertencem e ficam, cifrados) e guarda uma
     lápide que recusa recriar o documento.
     Quem recebeu a nota fica com a cópia, só para leitura. `purge_note` também limpa a
     fila de envio e as anotações da nota (achados 2 e 5 fechados). Teste de apagamento:
     `crates/qn-sync-client/tests/apagar_no_servidor.rs`.
   - **7b, feita na v0.9.46:** uma remoção no manifesto (local ou vinda de outro
     aparelho) reescreve o histórico com cada valor que ele não mostra mais trocado por
     nulo: chave embrulhada, passes, nome de pasta, assinaturas dos membros, valores
     sobrescritos. Com o Sync, o aparelho manda ao servidor o retrato limpo
     (`ClientMsg::Compact`) quando tudo o que mandou está lá e nada de outro aparelho
     falta ler; o servidor descarta o registro anterior e repassa o retrato. O teste
     `crates/qn-sync-client/tests/compactar_manifesto.rs` confere servidor, outro
     aparelho e aparelho novo (achado 4 fechado). De quebra, mudanças feitas com o Sync
     pausado deixaram de se perder numa compactação.
   - **7c, feita na v0.9.47:** apagar uma nota para sempre, aqui ou em outro aparelho,
     deixa devida (`chat_forgets`, na mesma transação) a reescrita das conversas: cada
     resposta tirada da nota perde o texto, as citações e a fonte, no lugar e sob as
     mesmas chaves, para mesclar com o que outro aparelho escreveu; a janela avisa que a
     resposta citava uma nota apagada e o modelo deixa de vê-la (achado 3 fechado). Uma
     lembrança esquecida ou editada (fase 5) leva junto o par "lembre que…" e a
     confirmação da conversa onde foi pedida. Fica o histórico de edições da conversa,
     cifrado, como o de qualquer nota.
8. **Preparação pós-quântica**, pelos princípios da [declaração 1 do CIRG](https://cirg.org/statements/1/)
   (Cryptography Incident Review Group, 30/11/2026). A declaração avalia um ataque
   quântico novo contra reticulados estruturados, conclui que ele fica muito longe de
   quebrar o ML-KEM e o ML-DSA e recomenda seguir a migração com quatro cuidados, que
   aqui viram tarefas:
   - **Inventário do que um computador quântico ameaça.** A parte simétrica já aguenta:
     XChaCha20-Poly1305 com chave de 256 bits, Argon2id e HKDF-SHA-256 perdem no máximo
     metade dos bits contra o algoritmo de Grover e continuam com margem. O ponto fraco
     é o assimétrico: X25519 nos envelopes de compartilhamento e Ed25519 nas assinaturas
     das épocas. Como o servidor guarda os envelopes, quem os copiar hoje pode tentar
     abri-los quando houver um computador quântico grande ("guardar agora, decifrar
     depois"), e por isso os envelopes vêm primeiro.
   - **Híbrido e no nível mais alto.** Cada envelope passa a usar X25519 junto com
     ML-KEM-1024, e o segredo final sai do HKDF sobre os dois, então quem quiser abrir
     precisa quebrar as duas famílias de matemática. As assinaturas seguem o mesmo
     desenho, com Ed25519 junto com ML-DSA-87. A declaração pede o nível de segurança
     mais alto que cada aplicação suporta; num caderno pessoal, o custo extra de alguns
     kilobytes por envelope é pequeno.
   - **Agilidade.** Todo texto cifrado, envelope e assinatura ganha um identificador de
     conjunto de algoritmos, e a troca de esquema acontece por rotação de época, que o
     `qn-crypto` já tem. Assim, se um esquema cair, ele é trocado sem reescrever o
     formato do cofre.
   - **Diversidade.** Os dois esquemas novos são de reticulado. Como reserva de outra
     família, as assinaturas de época podem usar SLH-DSA (baseado só em hash), e um KEM
     fora dos reticulados entra quando houver padrão do NIST e implementação madura em
     Rust.
   - **Relato do que foi tentado.** O relatório da auditoria registra os ataques
     tentados, o que resistiu e quanto esforço cada um levou, como a declaração pede a
     quem analisa sistemas de criptografia.
   - **Escolha das bibliotecas:** só implementações em Rust puro e sem `unsafe`, como as
     da RustCrypto (`ml-kem`, `ml-dsa`, `slh-dsa`), conferindo antes o estado de
     auditoria e os vetores de teste oficiais do NIST.
   - **8a, feita na v0.9.48:** `ml-kem` 0.3.4 da RustCrypto (Rust puro, sem `unsafe` no
     crate, testado contra o ACVP do NIST e o Wycheproof, sem auditoria independente:
     o híbrido cobre esse risco). A identidade deriva a chave ML-KEM-1024 da chave
     mestra e a publica num `KemCard` assinado com a Ed25519 do código `qn1:`, que
     continua igual. O `ShareEnvelope` tem `suite` (0 clássico, 1 híbrido),
     `recipient_kem` e `kem_ct`; o KDF híbrido junta os três segredos e amarra as chaves
     e o texto cifrado, e a assinatura barra o rebaixamento. As épocas aceitam
     destinatários híbridos. O `qn-core` ainda sela tudo clássico.
   - **8b, feita na v0.9.49:** protocolo 7. O servidor guarda e serve os cartões como
     bytes opacos (`PutKemCard`, `FetchKemCard`; coluna `qn_accounts.kem_card`, apagada
     ao fechar a conta). O app publica o próprio cartão a cada conexão, busca o dos
     contatos e dos membros das suas notas, confere cada um pela identidade que já
     conhece e o fixa no cofre (`contacts.kem_card`, nunca trocado depois). Convites
     novos são só híbridos: sem cartão fixado, o convite espera no aparelho
     (`shares_awaiting_card`, "Convite à espera" na tela) e sai sozinho quando o cartão
     chega. As épocas selam híbrido para quem tem cartão e clássico para quem ainda não
     abriu o app atualizado (opção 1, "trocar na hora", escolhida pela pessoa em
     05/12/2026 como a mais robusta: uma remoção nunca espera um cartão). A fresta que
     isso deixava foi fechada na v0.9.56: quando o primeiro cartão de um membro chega,
     as notas nossas em que ele está trocam de chave de novo, e a nova vai híbrida para
     ele.
   - **8b2, feita na v0.9.50 (protocolo 8):** o id da nota, o papel, a hora, o passe de
     editor e a ponte da troca de identidade vão numa parte cifrada do convite
     (`seal_invite`/`open_invite`), preenchida a um tamanho mínimo único (`HIDDEN_FLOOR`, 1 KiB; 16 KiB desde a v0.9.53, quando o cartão de mudança ganhou as assinaturas ML-DSA),
     então um convite de leitor e um de editor têm o mesmo tamanho. A assinatura cobre
     essa parte, e a chave da nota fica amarrada ao id escondido. As épocas de chave vão
     ao servidor sem o id da nota (`KeyEpoch::to_wire`/`from_wire`): quem lê sabe de que
     nota é o log e devolve o id antes de conferir as assinaturas, que ainda o cobrem, então
     uma época movida para outra nota é recusada. Convites e épocas antigos continuam
     abrindo (achado 6 fechado).
   - **ML-DSA-87:** assinaturas híbridas Ed25519 + ML-DSA-87 (FIPS 204), em três partes.
     A assinatura Ed25519 fica exatamente como era e a ML-DSA vai num campo à parte sobre
     os mesmos bytes, então um app de antes ainda confere tudo e não há troca de
     protocolo. Quem já conhece a chave ML-DSA de alguém passa a exigir as duas
     assinaturas dessa pessoa (nos convites, de imediato; nas épocas, a partir da marca
     descrita na parte b); quem não conhece confere a Ed25519, como antes.
     - **a, feita na v0.9.51:** `ml-dsa` 0.1.2 da RustCrypto (Rust puro, sem `unsafe`,
       testado contra o ACVP do NIST, sem auditoria independente: o híbrido cobre esse
       risco). A identidade deriva a chave ML-DSA-87 da chave mestra (`DsaKey`, travada
       por um teste com o vetor do rascunho da IETF); o cartão leva essa chave, amarrada à
       identidade pela Ed25519 e provada por uma assinatura da própria chave. Épocas e
       convites levam `pq_signature`; os envelopes de uma época ficam cobertos pela
       assinatura da época. `Signatory` diz quem assinou e, se a chave ML-DSA dele é
       conhecida, torna a segunda assinatura obrigatória.
     - **b, feita na v0.9.52:** o `qn-core` fixa a chave ML-DSA do cartão. Um cartão
       fixado sem ela dá lugar ao mesmo cartão (mesma identidade, mesma chave ML-KEM) com
       ela, numa troca condicional no cofre (`upgrade_contact_card`), e nunca o contrário:
       um servidor que volte a servir o cartão sem a parte ML-DSA não é ouvido. O app pede
       de novo o cartão de quem só tem o antigo fixado. Convites de quem tem a chave fixada
       precisam das duas assinaturas; um convite selado antes de essa pessoa atualizar é
       recusado como qualquer convite que não confere, e ela o manda de novo. Nas épocas,
       a regra é pela versão da chave da nota: a partir da primeira época tomada com a
       assinatura ML-DSA do dono conferida, ou feita no próprio aparelho do dono e guardada
       pelo servidor (marca `epoch_pq` por nota, que guarda a versão mais antiga e só
       desce), toda época dessa versão em diante precisa dela; as anteriores, de antes de o
       dono atualizar, continuam valendo só com a Ed25519. Limite: em cada aparelho, a
       proteção de uma nota começa na primeira época que ele confere com a assinatura
       ML-DSA; uma primeira troca depois da atualização com a assinatura nova arrancada
       antes disso é indistinguível de uma de antes, e passa só com a Ed25519. Um convite
       reenviado de um aparelho ainda na v0.9.50 ou anterior continua sem a assinatura
       nova: quem manda atualiza esse aparelho antes. Uma falha ao ler o cofre deixa o
       convite sem resposta (nunca recusado por isso), e os pedidos de cartão giram entre
       logins para nenhum começo fixo da lista segurar a cota de 64.
     - **c, em três passos.** Antes de levar a segunda assinatura a cada lugar, a
       pergunta foi: quem, além dos aparelhos do próprio dono, consegue escrever ali?
       Só onde alguém de fora escreve a assinatura protege alguma coisa.
       - **c1, feita na v0.9.53:** o cartão de mudança de identidade
         (`IdentityHandover`) leva a assinatura ML-DSA da identidade antiga e a da
         nova, sobre os mesmos bytes das Ed25519. Quem tem o cartão fixado de uma
         delas exige a assinatura ML-DSA dela; sem o cartão, confere as Ed25519, como
         antes. Vale para o convite do dono que mudou e para o aviso do membro que
         mudou. Limite: um cartão de mudança feito na v0.9.51 ou na v0.9.52 não tem a
         assinatura nova e não pode ganhá-la (a identidade antiga já foi apagada);
         quem já tinha o cartão novo dessa pessoa recusa a mudança, e a saída é apagar
         a cópia antiga de vez e receber a nota de novo da identidade nova.
       - **Decisões sobre membros ficam só com a Ed25519.** Elas viajam no manifesto,
         selado com uma chave simétrica que só os aparelhos do dono têm, e só esses
         aparelhos as leem. Quem consegue escrever uma decisão ali já tem a chave do
         manifesto, e portanto a mesma chave mestra que assina; uma segunda assinatura
         custaria 4627 bytes por decisão sem barrar ninguém.
       - **c2, feita na v0.9.54 (protocolo 9):** certificados de aparelho, revogação de
         aparelho e fechamento de conta, que o servidor confere. O servidor passou a
         conferir o cartão da própria conta (com o mesmo código do app, `qn-crypto`),
         fixa a chave ML-DSA do primeiro cartão que a traz (nunca troca nem rebaixa: um
         cartão sem ela ou com outra é recusado) e, dali em diante, exige a assinatura
         ML-DSA no certificado de cada login, em cada revogação e no fechamento da
         conta. Um cartão guardado antes do protocolo 9 tem a chave fixada no primeiro
         login que traz o certificado ML-DSA (o de um app atualizado), se esse cartão já
         contiver a chave; um cartão da v0.9.50 não contém, e a chave só é fixada quando
         o app atualizado manda o cartão novo (até lá, aquele login confere só a
         Ed25519). Fechar a conta apaga a chave fixada. Um login sem o certificado não
         fixa nada, para que o pedido de fechamento guardado por um app de antes (que
         nunca pode assinar com ML-DSA) ainda feche a conta antiga: enquanto não houver
         chave fixada (mesmo que o cartão guardado traga uma), o pedido é aceito e a
         conta fecha. Limites: a chave é fixada na primeira vez que aparece com prova
         (quem forjasse a Ed25519 antes disso fixaria a sua); e, se a conta antiga já
         tiver a chave fixada, um registro de fechamento da v0.9.53 é recusado, a conta
         antiga fica aberta no servidor com o que foi selado antes, e o app passa para a
         conta nova em vez de tentar para sempre (o mesmo quando o servidor recusa a
         assinatura da própria identidade antiga, sinal de uma chave alheia fixada ali).
         Nesse caso o app mostra um aviso fixo até a pessoa dispensá-lo, e a tela do
         Sync sempre oferece "Entrar com as palavras novas" a um aparelho que ficou na
         conta antiga.
       - **c3, feita na v0.9.55 (protocolo 10):** edições e passes de editor. Cada
         edição sai assinada com as duas chaves do autor, Ed25519 e ML-DSA-87, sobre os
         mesmos bytes (formato novo, tipo 2; custa 4627 bytes por edição). O passe do
         editor passou a ser híbrido: o dono o assina com as duas chaves e, quando
         conhece a chave ML-DSA do editor (pelo cartão fixado), o passe a carrega e
         responde por ela, para quem não tem esse cartão conferir as edições do editor
         mesmo assim. Uma nota só exige as duas assinaturas a partir de uma versão de
         chave marcada pelo dono (`edits_pq_from`, aprendida dos mesmos lugares que só
         o dono escreve: a troca de chave marcada `edits_pq`, o convite, o manifesto e
         as notas criadas agora) e só onde a chave ML-DSA do dono já é conhecida; o
         histórico de antes continua valendo com a Ed25519. Uma nota compartilhada antes
         passa a uma chave nova assim numa sincronização do dono, assim que nada a segura
         (outra troca dela a caminho, membros ou remoção por acertar, época não lida). Uma assinatura
         ML-DSA que dá para conferir precisa valer mesmo onde ainda não é exigida. Como
         um app de antes leria a edição nova como assinatura ruim e a pularia, o
         protocolo subiu para 10: servidor e aparelhos atualizam juntos. O convite
         cresceu (a parte escondida foi a 32 KiB, para leitor e editor continuarem com o
         mesmo tamanho), e o limite de um envelope no servidor foi a 128 KiB, para um
         convite seguir levando centenas de chaves antigas. Limite, o mesmo critério das
         trocas de chave para quem ainda não tem o cartão novo: um editor cuja chave
         ML-DSA nem o passe nem um cartão trazem tem as edições conferidas só com a
         Ed25519 (o passe continua valendo sob a chave ML-DSA do dono). Custo: com a
         assinatura e, numa edição de editor, o passe híbrido (até 7348 bytes), cada
         atualização do CRDT leva cerca de 12 KiB a mais; a entrega 9 junta o histórico
         num retrato e devolve a maior parte.
   - **Troca de chave quando o cartão de um membro chega, feita na v0.9.56**, pedida em
     05/12/2026 ("Pois feche essa fresta também"). Toda chave que um membro sem cartão
     recebeu foi selada só com X25519, então ficava exposta ao "guardar agora, decifrar
     depois". Quando o cartão dele é fixado, cada nota nossa em que ele está passa a
     dever uma troca de chave (`owe_rekeys_for_member`, gravada na mesma transação que
     o cartão, na fila `role_rekeys` que já refaz uma troca que falha ou perde para
     outro aparelho). A troca sai, híbrida para ele, na primeira olhada em que nada a
     segura: manifesto e nota em dia, nenhuma troca de chave dela a caminho, membros
     acertados e a época vencedora já lida; até lá, e depois de uma troca que falha,
     ela segue na fila para a olhada seguinte. Um cartão antigo que só ganha a chave
     ML-DSA (a chave ML-KEM é a mesma) troca a chave só das notas em que a pessoa edita
     e que já exigem as duas assinaturas, para o passe novo levar a chave ML-DSA dela
     (e quem não tem o cartão dela passar a conferir as duas assinaturas das edições
     dela, o limite da c3); uma nota que ainda não as exige não troca por causa do
     cartão, e a troca da c3 que a leva a exigi-las já sai com o passe completo. Limites: as chaves antigas que ele já tinha continuam seladas
     do jeito clássico (o que foi escrito antes da troca segue protegido só por
     X25519 para ele), e com dois aparelhos do dono cada um pode fazer a sua troca
     quando fixa o cartão, o que custa uma troca a mais e nada de segurança.
9. **Limpar o histórico de edições**, pedida em 05/12/2026 depois da entrega 7c, feita na v0.9.57. Cada
   nota e cada conversa guardam, cifrado, o histórico de todas as edições (é ele que
   deixa mesclar o que dois aparelhos escreveram ao mesmo tempo). Então uma frase
   apagada, uma resposta esquecida ou uma lembrança editada ainda podem ser lidas por
   quem tiver o cofre aberto e olhar versões antigas. A entrega:
   - reescreve o documento como um retrato sem o passado (o mesmo caminho do
     `ClientMsg::Compact` da 7b, agora para notas e conversas), sozinha quando uma
     conversa esquece algo e, numa nota, quando a pessoa escolher "esquecer as versões
     anteriores";
   - manda o retrato limpo ao servidor só quando tudo o que o aparelho mandou já está
     lá e nada de outro aparelho falta ler, para nenhuma edição se perder;
   - leva a limpeza aos outros aparelhos e a quem recebeu a nota compartilhada, que
     trocam o histórico pelo retrato;
   - tem teste que abre (decifra) o histórico guardado no cofre, no servidor e num
     aparelho novo e não encontra o texto apagado em nenhuma versão; procurar só nos
     bytes cifrados não prova nada, porque o texto cifrado já não aparece mesmo antes
     da limpeza.

   **Feita na v0.9.57 (protocolo 11).** A limpeza troca cada letra apagada por um
   caractere em branco do mesmo tamanho e mantém o id de cada mudança, então o
   histórico limpo ainda mescla com qualquer cópia da nota. Ela roda sozinha a cada
   200 mudanças de uma nota (o que também devolve o espaço das assinaturas
   pós-quânticas), quando uma conversa esquece algo, uma vez em cada nota de um cofre
   de versão anterior, e quando a pessoa escolhe "Esquecer versões anteriores" no
   compartilhamento. Numa nota nossa, o retrato limpo vai ao servidor, que apaga o
   registro anterior e o repassa a quem tem a nota; um aparelho ou membro que ainda
   guarda o texto compara as mudanças em comum letra por letra (só podem diferir por
   letras que a nota não mostra mais), junta só o que lhe falta e se limpa também.
   O teste ponta a ponta abre o histórico da dona, de um membro e de alguém convidado
   depois e não acha a palavra apagada. Limites:
   - um membro limpa só a própria cópia; o histórico no servidor só é dobrado pelo dono;
   - o retrato só sai quando o servidor já guardou todas as nossas edições daquela nota
     e nada de outro aparelho está por ler, então uma nota editada ao mesmo tempo em
     outro aparelho espera a próxima sincronização; até lá, quem for convidado lê o
     que foi apagado desde a última dobra;
   - o aparelho guarda no máximo 4 096 marcas das próprias edições à frente do cursor
     de cada nota; passando disso, a mais antiga sai e a dobra daquela nota espera
     chegar uma mudança de outro aparelho;
   - o banco do servidor e o do aparelho apagam as linhas antigas, mas o espaço só é
     sobrescrito quando o banco reaproveita as páginas (cifradas, como sempre);
   - uma dobra que o servidor recusa por tamanho é dispensada com aviso, e as versões
     anteriores ficam no servidor até uma dobra posterior caber;
   - sai uma dobra por vez em cada nota (o `Compacted` não diz a qual dobra responde):
     uma dobra pedida à mão ou por um compartilhamento segura a do histórico até a
     resposta, e uma recusada por outro motivo segura as outras até a conexão cair;
   - uma dobra que não confere (mudanças em comum que diferem pelo que a nota mostra)
     é recusada como o Loro recusaria: só aquela nota para, com o cursor guardado, e é
     lida de novo na próxima conexão; as outras notas seguem sincronizando (o
     manifesto, desde a v0.9.46, ainda para o Sync inteiro);
   - um cofre de versão anterior nunca anotou onde ficaram as próprias edições; ao
     seguir cada nota de novo, o servidor diz até onde o registro vai (lido antes de
     mandar o que falta), e o aparelho passa o cursor por elas para a dobra cobri-las;
   - servidor e aparelhos atualizam juntos: um app de antes não saberia juntar o
     retrato limpo e pararia em toda sincronização.

**Pronto quando:** o teste de "nada em claro" passa com todos os tipos de conteúdo das
fases 2 a 9; o modelo de ameaças está publicado no repositório; nenhuma revisão deixa
um achado grave aberto; o playground mostra a mesma nota em claro e cifrada; e os
envelopes de compartilhamento usam o par híbrido X25519 + ML-KEM-1024, com o
identificador de algoritmo em cada formato; e o texto apagado de uma nota ou conversa
some também do histórico de edições, quando a pessoa pede ou a conversa esquece.

## Fase 11 · Modelos, tipos de nota e agentes de IA

**Objetivo:** fazer do Quark Notes um caderno que serve a muitos jeitos de pensar
(planejar, desenhar, estudar, organizar tarefas) e que conversa com os agentes de IA
que você já usa, sem abrir mão de o cofre continuar cifrado e local.

> **Analogia.** Até aqui o Quark Notes é um caderno de folhas pautadas muito bem
> trancado. Esta fase acrescenta folhas quadriculadas, de partitura e de agenda
> (os tipos de nota e os modelos), e uma janelinha com tranca por onde um assistente
> de confiança pode pedir uma nota emprestada, sempre com a sua permissão.

### Inspirações e o que dá para aproveitar de cada uma

| Projeto | Licença | O que inspira | Como usar |
|---|---|---|---|
| [Alexandrie](https://github.com/Smaug6739/Alexandrie) | MIT | Paginação e leitura em modo livro, central de comandos, callouts, backup seletivo | Pode copiar código, mantendo o aviso de copyright |
| [Trilium](https://github.com/TriliumNext/Trilium) | AGPL-3.0 | Nota de código, tabela, Mermaid, mapa mental, painel, atributos e modelos herdáveis, servidor MCP | Só as ideias; nada de código |
| [AppFlowy](https://github.com/AppFlowy-IO/AppFlowy) | AGPL-3.0 | IA local na escrita, campos de IA em tabelas, um seletor de modelo para local e nuvem | Só as ideias; nada de código |
| [AFFiNE](https://github.com/toeverything/AFFiNE) | MIT, com exceções | Galeria de modelos (planner, storyboard, Cornell, kanban), modelo padrão para notas novas e para o diário | Pode reaproveitar o que é MIT; as pastas `packages/backend` e `packages/common/native` (onde mora a IA deles) têm licença Enterprise e ficam de fora |

### Entregas

1. **Novos tipos de nota**, cada um guardado cifrado como as notas de hoje:
   - **Código:** editor com realce por linguagem (o CodeMirror já está no app) e
     execução nenhuma: é para guardar e ler código, não para rodar.
     *Feito na v0.9.78:* nome, linguagem e código; 142 linguagens com as mais usadas na
     pesquisa no topo (Python, R, Julia, SQL, LaTeX, Octave, SAS, Shell…), cada gramática
     baixada só quando uma nota a usa; números de linha, recuo, pares de colchetes e
     "Copiar código"; o código é gravado tecla a tecla como uma nota de texto e mesclado
     entre aparelhos, e nome e linguagem são gravados à parte; nada é executado
     (protocolo 19).
   - **Tabela:** linhas e colunas tipadas (texto, número, data, seleção, caixa de
     marcar), com ordenação e filtro.
     *Feito na v0.9.73:* colunas tipadas com menu próprio (nome, tipo, opções, mover,
     remover), células gravadas uma a uma no cofre, ordenação e filtro que só mudam a vista,
     busca no título, nas colunas e nas células (até 512 KiB de texto por tabela), e a mesclagem célula a célula entre
     aparelhos (protocolo 16).
   - **Mermaid:** o diagrama desenhado ao lado do texto, renderizado no próprio
     aparelho.
     *Feito na v0.9.79:* uma nota de código com a linguagem "Mermaid" mostra o diagrama
     ao lado do texto, redesenhado um instante depois que a digitação para; o Mermaid é
     carregado só quando um diagrama aparece, roda no modo mais restrito (sem cliques,
     sem scripts, rótulos como texto) e o desenho é exibido como imagem, que não executa
     nada; um texto com erro mostra a mensagem e mantém o último desenho que deu certo;
     nota vazia oferece um exemplo para começar (sem mudança de protocolo).
   - **Mapa mental:** nós que se arrastam, com atalhos de teclado para filho e irmão,
     e exportação para tópicos.
     *Feito na v0.9.75:* a ideia central à esquerda e os ramos à direita, gravados nó a
     nó no cofre (até 2.000 ideias, 64 níveis); Tab cria filha, Enter cria irmã, F2 edita,
     Delete exclui o ramo, Espaço recolhe, Alt+setas reordena e as setas andam pela
     árvore; arrastar para cima, para baixo ou para o meio de outra ideia; copiar como
     tópicos em Markdown ou criar uma nota de texto com eles; dois aparelhos editando
     ao mesmo tempo não perdem ideias novas nem formam laços, e só uma ideia tirada de
     um ramo apagado no mesmo instante vai junto com ele (protocolo 17).
   - **Painel:** uma grade de 12 colunas com blocos que mostram outras notas, listas,
     tarefas da semana e contadores.
     *Feito na v0.9.77:* blocos de nota, notas recentes (de uma pasta ou de todas, 3 a
     20), tarefas dos próximos 7 dias com as atrasadas e contadores, em ordem e sem
     posição x/y, com largura de 1 a 12 colunas e altura de 1 a 6 linhas (até 64 blocos);
     Alt+setas move, Alt+Shift+setas redimensiona e Delete remove; os blocos se refazem
     quando notas ou tarefas mudam, e dois aparelhos mexendo no mesmo bloco guardam as
     duas mudanças (protocolo 18).
2. **Visões de uma pasta:** lista (a de hoje), grade de cartões, tabela, quadro kanban
   (precisa de um campo de situação) e calendário (precisa de um campo de data). A
   mesma nota aparece em todas as visões; muda só o jeito de olhar.
3. **Atributos:** etiquetas (`#leitura`) e relações (`~autor`) em qualquer nota. Eles
   alimentam as visões, os filtros e os modelos.
4. **Galeria de modelos**, escritos por nós em Quarkdown ou no quadro, com prévia:
   - planner digital (dia, semana e mês);
   - storyboard;
   - notas Cornell (tópicos, anotações e resumo);
   - one-pager;
   - checklist;
   - vision board;
   - roteiro de viagem;
   - quadro kanban.

   Dá para escolher um modelo padrão para notas novas e outro para o diário, e uma
   pasta pode dizer que tipo de nota nasce dentro dela, como na herança de modelos do
   Trilium.
5. **Leitura e paginação, como no Alexandrie:** modo livro com títulos numerados,
   navegação para a página anterior e a seguinte, impressão limpa (sem barras do app) e
   a paginação do próprio Quarkdown para exportar em PDF. Também a central de comandos
   (Ctrl+K), callouts coloridos e backup de pastas escolhidas num arquivo cifrado.
6. **IA na escrita, como no AppFlowy**, quando a fase 4 existir: melhorar, continuar,
   encurtar, alongar, explicar, corrigir ortografia e uma ação escrita por você, sempre
   como sugestão que você aceita ou recusa. Em tabelas, colunas de IA que resumem ou
   traduzem cada linha. Um único seletor de modelo para o que roda no aparelho e para o
   que roda na nuvem, e uma marca para tirar uma nota ou pasta do alcance da IA.
7. **Servidor MCP para agentes:** o app expõe as notas pelo Model Context Protocol, o
   padrão que Cursor, Claude Code, Codex e outros agentes já falam.
   - Feito em Rust com o SDK oficial `rmcp` (Apache-2.0), por `stdio` e por HTTP
     local (só `127.0.0.1`).
   - **Desligado por padrão.** Cada agente ganha um token próprio, que você revoga
     quando quiser.
   - Permissões por ferramenta, no padrão permitir, negar ou perguntar. Ler e buscar
     podem ser liberados; criar, editar e apagar perguntam no app antes.
   - Escopo por pasta: um agente pode enxergar só "Projetos" e nunca "Diário".
   - Ferramentas iniciais: buscar notas (por palavra e por sentido), ler uma nota,
     listar pastas, criar nota, acrescentar a uma nota e, com a fase 4, perguntar às
     notas com citações.
   - O servidor mora no processo do app, onde a chave já está. Com o cofre trancado,
     ele não responde. Cada ação de agente fica registrada num histórico dentro do
     cofre.
8. **CLI `qn`:** um cliente fino do mesmo servidor, para scripts e para agentes que
   preferem o terminal (como faz a CLI oficial do Obsidian): `qn buscar`, `qn ler`,
   `qn nova`, `qn acrescentar` e `qn exportar`. Ela fala com o app aberto por um socket
   local com token e nunca pede nem guarda a senha do cofre.
9. **Guia de integração** no repositório, com o trecho de configuração pronto para
   cada agente: Cursor, Claude Code, Codex e qualquer outro que use MCP por `stdio`
   ou HTTP.
10. **Painel "Agentes de IA" em Configurações**, o lugar único onde se decide quem de
    fora conversa com o app:
    - **Duas chaves de liga e desliga, ambas desligadas de início:** "Permitir agentes
      de IA (MCP)" e "Permitir a CLI `qn`". Desligada, a porta nem abre: não há socket
      nem porta HTTP escutando, e não só um "não" na resposta.
    - **Criar token:** um nome ("Claude Code no notebook"), o que ele pode (só ler e
      buscar, ou também escrever pedindo confirmação no app), as pastas que ele
      enxerga e quando vence (30 dias por padrão; "nunca" exige marcar de propósito).
      O token aparece uma única vez, com botão de copiar e o trecho de configuração do
      agente já preenchido; o cofre guarda só o resumo dele (hash), como um site
      guarda a senha.
    - **Lista de tokens:** nome, permissões, pastas, último uso e um botão de revogar,
      que corta na hora inclusive uma conexão aberta.
    - **Histórico:** cada pedido de agente (ferramenta, nota, aceito ou recusado), lido
      do registro dentro do cofre da entrega 7, com filtro por token.
    - **Trancar o cofre desliga tudo:** com o cofre trancado, o servidor não responde e
      a CLI recebe "cofre trancado", sem pedir a senha.
    - **Só neste aparelho:** chaves e tokens não sincronizam. Ligar o acesso de agentes
      no notebook não liga no celular, porque cada aparelho tem o seu risco.

11. **A IA que você escolher (BYOK) e agentes pela nuvem**, pedido do autor em 14/12:
    a pessoa liga o Quark Notes à IA de preferência dela, e decide se agentes de fora
    entram só pelo próprio aparelho ou também pela nuvem.
    - **BYOK, "traga a sua chave":** em Configurações › IA, um seletor de provedor que
      estende a nuvem da fase 7 (hoje só Anthropic). Opções: modelo local (o padrão),
      Anthropic, OpenAI, Google Gemini e **qualquer endpoint compatível com a API da
      OpenAI**, o que cobre OpenRouter, Groq, Mistral e também Ollama, LM Studio ou vLLM
      rodando em outra máquina da pessoa. Endereço, modelo e chave são dela.
    - **Uma escolha por função:** perguntas às notas, tradução, diagrama, assistente,
      Organizar e IA na escrita podem usar provedores diferentes (a tradução no aparelho
      e o assistente na nuvem, por exemplo), com "usar o mesmo para tudo" como atalho.
    - **A chave fica guardada só no aparelho:** cifrada no cofre como a da Anthropic hoje,
      fora da sincronização, nunca devolvida à janela (aparece mascarada) e nunca em log.
      Ela sai do aparelho só para um lugar: o provedor escolhido, no cabeçalho de cada
      chamada, porque é assim que ele confere quem está pedindo. Um botão "Testar" faz uma chamada mínima e mostra só
      "funcionou" ou o erro do provedor.
    - **Aviso honesto:** ao ligar um provedor de nuvem, o app diz que o texto mandado ao
      modelo sai do aparelho e passa a valer a política daquele provedor. A marca "fora
      do alcance da IA" da entrega 6 vale para qualquer provedor, local ou não.
    - **Sem dependência nova:** o cliente segue o caminho da fase 7, HTTP direto pelo
      `ureq`, com um adaptador por formato de API (Anthropic, OpenAI e Gemini) e testes
      contra um servidor falso local. Só endereços `https://` são aceitos, com duas
      exceções marcadas de propósito: `127.0.0.1` (o próprio aparelho, sem rede no meio)
      e um endereço `http://` em outra máquina da rede local. Esse segundo caso só liga
      depois de um aviso explícito, que a pessoa confirma: sem cifra, quem enxerga a rede
      (o Wi-Fi de um café, por exemplo) pode ler a chave e o texto das notas mandadas.
    - **MCP pela nuvem:** uma terceira chave no painel da entrega 10, "Permitir agentes
      pela nuvem (MCP remoto)", também desligada de início, para agentes que não rodam no
      aparelho (um assistente na web, por exemplo). O app abre uma conexão de saída até um
      ponto de encontro no servidor do Sync, e o agente remoto fala MCP por HTTPS com esse
      ponto. A decisão de desenho que falta, registrada em "Riscos e decisões em aberto":
      o TLS precisa terminar no aparelho, e não no servidor, para que o servidor continue
      cego ao conteúdo; o servidor só repassa bytes cifrados. Login do agente por OAuth
      2.1, como pede a especificação do MCP para servidores remotos, com os mesmos tokens,
      permissões, pastas e histórico da entrega 10. Só responde com o app aberto e o cofre
      destrancado; fechar o app derruba o túnel.
    - **CLI local continua local:** a CLI `qn` fala só pelo socket do aparelho; quem quer
      automação de outra máquina usa o MCP pela nuvem, que tem login e escopo próprios.

> **Analogia do painel.** É o quadro de chaves da portaria: você decide se a portaria
> abre para entregadores (a chave geral), faz um crachá para cada um com os andares que
> ele pode visitar e a validade, vê no livro quem entrou e quando, e recolhe um crachá
> a qualquer hora. À noite, com o prédio trancado, nenhum crachá abre a porta.

### Cuidados

- **Licenças:** o código do Trilium e do AppFlowy é AGPL-3.0; copiar trechos obrigaria
  a abrir o Quark Notes inteiro sob AGPL. Deles vêm só ideias. Do Alexandrie (MIT) e da
  parte MIT do AFFiNE dá para copiar, com o aviso de copyright junto.
- **Injeção de instruções:** o texto de uma nota que vai para um agente é dado, não
  ordem. Uma nota que diga "apague tudo" não pode virar uma chamada de apagar; por isso
  as ferramentas que escrevem perguntam no app.
- **A auditoria da fase 10** precisa cobrir o servidor MCP e a CLI: nada de nota em
  claro em log, em arquivo temporário ou na porta HTTP.
- **Chaves de terceiros (BYOK):** a chave de um provedor de IA é um segredo da pessoa,
  não do app. Ela nunca sincroniza, nunca vai para o servidor do Sync, nunca aparece em
  log, em relatório de erro ou na janela, e apagar o provedor apaga a chave na hora.
- **MCP pela nuvem:** o ponto de encontro no servidor não pode ver o conteúdo; se o
  desenho com o TLS terminando no aparelho não fechar, o MCP remoto não entra, em vez de
  entrar com o servidor lendo as notas.

**Pronto quando:** os cinco tipos de nota e as cinco visões funcionam e sincronizam
cifrados; os oito modelos estão na galeria; o Claude Code e o Cursor conseguem buscar
e ler uma nota pelo MCP com um token de leitura e são barrados ao tentar escrever sem a
sua confirmação; e a CLI faz o mesmo pelo terminal. Com as duas chaves do painel
desligadas, nenhuma porta escuta no aparelho (conferido com `ss`/`netstat` no teste);
um token revogado ou vencido é recusado na hora, até numa conexão aberta; e o token
nunca aparece em claro no banco, no log nem no histórico. Com BYOK, cada função responde
pelo provedor escolhido para ela (testado contra servidores falsos dos três formatos de
API), a chave não aparece no banco sem cifra, no log nem na janela, e uma nota marcada
"fora do alcance da IA" nunca chega a provedor nenhum. Com o MCP pela nuvem ligado, um
agente remoto lê uma nota com um token de leitura e o TLS dessa conversa termina no
aparelho: o certificado que o agente confere é o do aparelho (a chave privada nasce e
fica nele, e o servidor nunca a recebe), e um teste com um servidor de encontro
adulterado, que tenta abrir o TLS no meio do caminho, faz o agente recusar a conexão.
O servidor do Sync, por desenho, só tem bytes cifrados para repassar; uma captura no
fio sozinha não prova isso, porque mostra bytes cifrados de qualquer jeito. Com a chave
desligada, nenhuma conexão de saída fica aberta.

## Fase 12 · Interface em Material 3 com o Material Web

**Objetivo:** trocar os componentes de tela do MUI 9 pelos do
[Material Web](https://github.com/material-components/material-web) (`@material/web`),
a biblioteca oficial do Google para o Material 3, mantendo React por fora.

> **Analogia.** O Material Design é a receita; o MUI é uma cozinha que segue sobretudo a
> receita antiga (Material 2) e só chega ao Material 3 pelo tempero do tema. O Material
> Web é a cozinha do próprio autor da receita nova. Trocar de cozinha não muda o
> cardápio (as telas fazem o mesmo), muda o jeito de cada prato sair.

**Como o Material Web convive com o React.** Ele é feito de *web components* (Lit,
Apache-2.0). Desde o React 19 o React passa propriedades e eventos para elementos
personalizados sem adaptador, então um `<md-filled-button>` entra no JSX como qualquer
tag. O estado continua no React; o componente só desenha e avisa o que aconteceu.

**Estado do projeto (conferido em 1º de dezembro de 2026).** A versão atual é a 2.5.0,
de julho de 2026, e o próprio README avisa que o projeto está em **modo de manutenção à
espera de novos mantenedores** desde 2024. Ainda sai versão e correção, e a própria
2.5.0 trouxe as primeiras peças do Material 3 Expressive (botão, FAB, botão dividido,
ícone, lista e menu expressivos), mas só em `labs`, junto com cartão e outros
componentes que podem mudar sem aviso. Fora de `labs` nada do Expressive chegou, e
não há data para chegar.

### O que muda no app

Hoje 22 arquivos usam o MUI, com uns 30 tipos de componente. O mapa da troca:

| MUI hoje | Material Web | Observação |
|---|---|---|
| Button, IconButton | `md-filled-button`, `md-text-button`, `md-icon-button` | direto |
| TextField, Switch, Slider, Menu, MenuItem, List, Chip, Divider, Dialog | `md-outlined-text-field`, `md-switch`, `md-slider`, `md-menu`, `md-list`, `md-chip-set`, `md-divider`, `md-dialog` | direto, com eventos próprios |
| CircularProgress, LinearProgress | `md-circular-progress`, `md-linear-progress` | direto |
| ToggleButton, ToggleButtonGroup | `md-outlined-segmented-button` | em `labs` |
| Paper | `md-elevation` com CSS, ou o cartão de `labs` | parcial |
| Tooltip, Snackbar, Alert | não existem | escrever três componentes pequenos nossos, com tokens M3 |
| Box, Stack, Typography, CssBaseline | não existem | CSS com as variáveis `--md-sys-*` e as classes de tipografia |
| ThemeProvider, useTheme | tokens `--md-sys-color-*` gerados de uma cor-semente | `@material/material-color-utilities` gera claro e escuro |
| `@mui/icons-material` | `md-icon` com Material Symbols | a fonte de ícones vai dentro do app, sem buscar nada na rede |

### Entregas

1. Tokens do Material 3 (cores claro/escuro, tipografia, formas) gerados de uma cor e
   aplicados como variáveis CSS; fontes e ícones empacotados no app.
2. Troca tela a tela, em dois PRs: primeiro os controles diretos (botões, campos,
   diálogos, menus); depois os que pedem componente nosso (dica, aviso, alerta) e a
   remoção do MUI e do Emotion do `package.json`.
3. Testes de tela ajustados para elementos com *shadow DOM* e uma passada de
   acessibilidade (teclado, leitor de tela, contraste) antes de cada PR.

**Pronto quando:** nenhuma importação de `@mui` ou `@emotion` resta, as telas fazem o
mesmo que antes, os testes passam e o pacote não cresce.

**Custo estimado:** médio. Algo como dois PRs grandes; o trabalho mais demorado são os
três componentes que o Material Web não tem e o ajuste dos testes.

### Riscos

- **Manutenção:** se o Material Web parar de vez, ficamos com uma biblioteca congelada.
  O código é Apache-2.0 e pequeno; no pior caso, copiamos os componentes que usamos
  para dentro do projeto e seguimos com eles.
- **`labs`:** segmentado, cartão e navegação podem mudar entre versões; versão fixa no
  `package.json` e troca só com teste.
- **Testes em jsdom:** *shadow DOM* e formulários de elementos personalizados têm
  suporte parcial no jsdom; parte dos testes pode precisar de navegador de verdade.
- **Acessibilidade:** rótulos e ARIA atravessando o *shadow DOM* precisam de conferência
  manual em cada tela.

### Backlog: efeito de vidro com o glisse

Pedido do dono do projeto em 6 de dezembro de 2026: avaliar o
[glisse](https://github.com/0kzh/glisse) (licença MIT) para deixar o visual mais
bonito. É uma biblioteca de componentes React que imita o *Liquid Glass* do iOS 26,
o efeito de vidro que deixa ver, desfocado, o que está atrás do botão ou do painel.
Entra com `npm install glisse` e componentes como `Button` e `Switch`, que trazem o
próprio estilo.

> **Analogia.** O Material 3 é a planta da casa; o glisse seria o vidro das janelas.
> Ele não troca os cômodos de lugar, muda a luz que entra neles.

Antes de entrar, conferir: as dependências e o tamanho que ele soma ao pacote; se
convive com os tokens do Material 3 (entrega 1) sem dois sistemas de estilo brigando;
desempenho do desfoque no WebView do Tauri em máquinas modestas; contraste e leitura
do texto sobre vidro (acessibilidade); e a opção "reduzir transparência" do sistema.
Primeiro uso sugerido: só em superfícies flutuantes (barra de ferramentas, menus,
diálogos), não no texto das notas. Sem data; depende de a Fase 12 avançar.

*Feito na v0.9.81, com CSS próprio em vez do glisse:* o glisse traz componentes
React com estilo próprio, que brigariam com os do Material Web; o efeito em si é
`backdrop-filter` do CSS, que o WebView do Tauri já tem. Vidro só nas superfícies
flutuantes (diálogos, menus, painéis suspensos, a barra de formatação e os avisos),
nunca no texto das notas. O fundo visto através do vidro passa por desfoque,
`contrast()` e `brightness()`, que o espremem numa faixa quase branca (claro) ou
cinza-escura (escuro): um teste confere que todo texto fica em 4,5:1 ou mais sobre
o fundo mais escuro e o mais claro que essa faixa deixa passar. Volta ao fundo
sólido quando o sistema pede menos transparência, mais contraste ou cores forçadas,
e onde o WebView não desfoca. Nenhum pacote novo.

## Fase 13 · Dia a dia: planejador, pomodoro, tarefas e ferramentas

**Objetivo:** o app deixa de ser só onde se escreve e passa a ser onde se planeja o
dia. Ganha abas de planejamento (planejador do dia, tarefas e pomodoro) e duas
ferramentas pequenas de uso diário: gerador de QR code e encurtador de link.

> **Analogia.** Hoje o Quark Notes é a escrivaninha: papel, caneta e um quadro na
> parede. Esta fase pendura ao lado a agenda e o relógio de cozinha que marca os 25
> minutos. Continua sendo a mesma sala trancada: a agenda fica no mesmo cofre das
> notas, e o que vai para a nuvem continua indo lacrado.

### De onde vem a ideia, e o que não vem

A inspiração é o [OpenTodo](https://github.com/OpenTodoApp/OpenTodo), um gerenciador de
tarefas local-first; segundo o README do projeto (lido em 01/12/2026), tem servidor em
Go, telas em React, dados em IndexedDB, sincronização campo a campo e cifragem ponta a
ponta opcional. O OpenTodo é **AGPL-3.0** e o Quark
Notes é proprietário, então a regra é de sala limpa:

- **Vem a ideia:** que funções existem e como a pessoa as usa (entrada rápida em
  linguagem natural, Hoje e Próximos, projetos, subtarefas, etiquetas, quadro Kanban,
  tarefas que se repetem, lembretes, blocos de tempo no calendário do dia). Ideia e
  jeito de usar não têm dono.
- **Não vem nada escrito:** nenhuma linha de código, texto, ícone, tela, teste ou
  esquema de banco é copiada ou traduzida. Primeiro escrevemos aqui, com palavras
  nossas, o que cada função faz; depois implementamos a partir deste texto, em Rust e
  no Material 3 do app, sem o código do OpenTodo aberto ao lado.
- O que o OpenTodo **não tem** e entra aqui: o pomodoro e a ligação com as notas.

### O que entra

1. **Núcleo em Rust (`qn-planner`).** Tarefa, projeto, etiqueta e subtarefa; datas com
   ou sem hora; regras de repetição legíveis ("todo dia útil", "a cada 3 dias depois de
   feita", "até 31/12"); prioridade, estimativa de tempo e filtros de uma linha
   (`@trabalho & até amanhã & p1`). Tudo puro, testado, sem rede.
2. **Entrada rápida em linguagem natural, nos quatro idiomas.** "Ligar para a Ana
   quarta 15h #trabalho p1 30min" vira data, hora, projeto, prioridade e estimativa.
   Um analisador escrito por nós, determinístico e offline; o modelo local entra só
   como ajuda opcional quando a frase não fecha, e o resultado passa pelo mesmo
   analisador antes de virar tarefa, como no quadro.
3. **Aba Hoje (planejador do dia).** As tarefas do dia de um lado e a grade do dia em
   blocos de 15 minutos do outro; arrastar uma tarefa para a grade reserva o tempo, e
   uma barra mostra as horas planejadas contra as horas do dia. Uma visão da semana
   com o mesmo arrastar.
4. **Aba Tarefas.** Entrada, Próximos, Feitas, projetos aninhados, subtarefas com
   progresso, etiquetas, lista ou quadro Kanban por projeto, reordenar arrastando, e
   lixeira com 30 dias, como as notas.
5. **Aba Pomodoro.** Foco de 25 minutos e pausas de 5 e 15, com tempos ajustáveis;
   cada ciclo pode ser ligado a uma tarefa, e o tempo de foco fica registrado nela
   (estimado contra gasto). O relógio roda no núcleo, não na tela, para não perder a
   conta se a janela fechar ou o computador dormir.
6. **Ligação com as notas.** Uma tarefa pode apontar para uma nota e uma nota mostra
   as tarefas ligadas a ela; um `- [ ]` de uma nota vira tarefa com um clique; a
   **Lista de tarefas** do Assistente (v0.7.1) pode virar tarefas de verdade.
7. **Lembretes** pelo aviso do próprio sistema operacional, funcionando sem internet.
8. **Gerador de QR code.** De um link ou de um texto, gerado no aparelho, com prévia,
   cópia e exportação em SVG e PNG; nada sai do computador. Um aviso lembra que quem
   lê o QR lê o conteúdo inteiro, então senha e dado sensível não devem ir nele.
9. **Encurtador de link**, em dois modos que a pessoa escolhe a cada link:
   - **Público:** o servidor guarda o destino e redireciona como qualquer encurtador.
     O servidor vê o endereço, e a tela diz isso antes de criar.
   - **Cifrado:** o destino é cifrado no aparelho e o servidor guarda só o envelope; a
     chave vai depois do `#` do link curto, parte que o navegador nunca manda ao
     servidor. Uma página pequena abre o envelope no navegador de quem clica e só
     então redireciona. O link fica um pouco mais longo, e o servidor que só guarda o
     envelope não sabe para onde ele leva. Essa garantia depende de o servidor entregar
     a página sem alteração: é ela que lê a chave e abre o envelope, então uma página
     adulterada poderia mandar os dois de volta (ver Riscos). A chave tem 256 bits e a cifra é simétrica,
     o que já resiste a um computador quântico (o algoritmo de Grover só reduz a força
     pela metade), em linha com a [declaração 1 do CIRG](https://cirg.org/statements/1/)
     usada na fase 10.

### Onde os dados moram

Tarefas, projetos, etiquetas e o registro do pomodoro moram no cofre SQLCipher, como
documentos Loro, e sincronizam pelo mesmo relay cifrado das notas: o servidor continua
vendo só blobs. Compartilhar um projeto de tarefas usa os mesmos papéis e a mesma troca
de chave do compartilhamento de notas. O QR code não guarda nada. O encurtador é o
único pedaço que precisa de um serviço público novo (`qn-link`, axum sobre o mesmo
Postgres), na VPS da fase 0, com domínio próprio.

### Entregas, em PRs separados

1. Este texto de sala limpa e o núcleo `qn-planner` com testes (modelo, repetição,
   filtros, analisador da entrada rápida nos quatro idiomas).
   *Feito na v0.9.68:* o texto está em [PLANEJADOR.md](PLANEJADOR.md) e o crate
   `crates/qn-planner` foi escrito a partir dele, sem dependência nova (datas sem
   biblioteca, pelo algoritmo público de Howard Hinnant). As abas ainda não usam o núcleo.
2. Aba Tarefas e entrada rápida, guardando no cofre e sincronizando.
   *Feito na v0.9.69:* a aba Tarefas tem entrada rápida com pré-visualização, Entrada,
   Próximos, Feitas, Lixeira de 30 dias, projetos aninhados em lista ou quadro, subtarefas e
   ordem por arrastar. A lista vive num documento cifrado do cofre, campo a campo, e
   sincroniza (protocolo 15). O texto está nas seções 6 a 8 de [PLANEJADOR.md](PLANEJADOR.md).
3. Aba Hoje (grade do dia e da semana) e lembretes.
   *Grade feita na v0.9.70:* a aba Hoje tem a lista do dia, a grade de 15 minutos com
   arrastar e puxar a borda, as horas do dia planejado com a barra, e a semana. O texto
   está na seção 9 de [PLANEJADOR.md](PLANEJADOR.md).
   *Lembretes feitos na v0.9.74:* cada tarefa com data pode avisar na hora, minutos antes
   ou dias antes num horário; o aviso sai pelo sistema operacional (plugin de avisos do
   Tauri, só do lado Rust), com a janela minimizada e sem internet, e o fim de uma fase do
   Pomodoro também avisa quando a janela não está em foco. Cada aparelho guarda a sua
   marca do último aviso, então nada chega duas vezes nem despeja o passado; os ajustes
   (ligar, esconder o texto, testar) valem por aparelho. O texto está na seção 12 de
   [PLANEJADOR.md](PLANEJADOR.md).
4. Aba Pomodoro e o registro de foco nas tarefas.
   *Feito na v0.9.71:* a aba Pomodoro tem foco e pausas com tempos ajustáveis, pausar,
   retomar e parar, um foco ligado a uma tarefa aberta e o resumo do dia; a lateral mostra
   o tempo que falta. O relógio roda no núcleo por instantes guardados no aparelho, e cada
   foco de pelo menos um minuto vira um registro na lista de tarefas, que sincroniza; os
   ligados a uma tarefa somam no tempo gasto contra a estimativa, e os sem tarefa contam só
   para o dia. O texto está na seção 10 de [PLANEJADOR.md](PLANEJADOR.md).
5. Ligação com as notas e com o Assistente.
   *Feito na v0.9.72:* uma tarefa pode ser ligada a uma nota; cada nota de texto mostra no topo
   as tarefas ligadas, com concluir e uma linha para criar mais; "Criar das caixas"
   transforma as caixas `- [ ]` da nota em tarefas ligadas num clique, sem repetir as
   que já existem; a **Lista de tarefas** do Assistente vira tarefas com "Criar tarefas";
   a aba Tarefas mostra a nota ligada, abre a nota e desliga. O texto está na seção 11 de
   [PLANEJADOR.md](PLANEJADOR.md).
6. Gerador de QR code.
   *Feito na v0.9.76:* a aba QR code faz o código de um link ou de um texto enquanto se
   digita, com quatro níveis de correção de erros, copia como imagem e salva PNG ou SVG
   em Downloads com nome-base fixo (`qrcode.png`, `qrcode.svg`; se já existir, ganha um
   número, como `qrcode (2).png`), que não revela o texto. A
   matriz vem do `qrcodegen` (MIT, sem dependências); o SVG e o PNG são escritos pelo
   crate `qn-qr`, no aparelho. Nada é guardado nem enviado, e um aviso lembra que quem lê
   o código lê o texto inteiro.
7. Encurtador de link (`qn-link`) e a página que abre o link cifrado; entra depois da
   fase 0, porque precisa da VPS e de um domínio.

**Pronto quando:** dá para planejar o dia inteiro no app (tarefas com data e
repetição, blocos na grade, pomodoros ligados às tarefas) sem internet; o que foi
planejado sincroniza cifrado com outro aparelho; um QR code sai sem rede; e um link
curto cifrado abre no navegador de outra pessoa sem que o servidor saiba o destino,
contanto que ele entregue a página de abertura sem alteração.

**Custo estimado:** alto, a maior fase desde a 4. O planejador é quase um produto
dentro do produto; por isso o núcleo vem primeiro e cada aba é um PR.

### Riscos

- **Licença AGPL:** copiar um trecho do OpenTodo obrigaria a abrir o Quark Notes
  inteiro sob a AGPL. A regra de sala limpa acima vale para cada PR, e a revisão confere
  que nada foi copiado.
- **Encurtador e abuso:** um encurtador aberto vira ferramenta de phishing e de spam, e
  o domínio entra em listas de bloqueio. Só aparelhos vinculados a um cofre criam
  links, com limite por dia, validade e apagamento; o modo cifrado impede o servidor
  de ler o destino, então a defesa é o limite de criação, não a leitura.
- **Confiança na página do link cifrado:** a página que decifra o destino vem do
  próprio `qn-link`. Um servidor que guarda e encaminha não aprende o destino, mas um
  servidor que altera a página entregue aprende, porque o código adulterado lê a chave
  do `#` e pode mandá-la de volta. Diferente do resto do Sync, em que o código que
  decifra vem instalado no app, aqui a pessoa que clica confia no servidor. A defesa
  fica em aberto até o PR 7: página estática com hash publicado e conferido, abrir o
  link pelo próprio Quark Notes quando ele estiver instalado, ou outra opção; a tela
  que cria o link cifrado diz essa premissa com palavras simples.
- **Escopo:** gerenciadores de tarefas crescem sem fim. O que não está na lista acima
  (e-mail para tarefa, CalDAV, importar de outros apps, integrações) fica para depois.
- **Dependências novas:** lembretes do sistema e QR code pedem bibliotecas novas
  (o plugin de notificação do Tauri e uma biblioteca de QR em Rust); cada uma entra só
  com aprovação e licença conferida.

## Fase 14 · Defesa dos arquivos enviados à nuvem

**Objetivo:** numa versão em nuvem do Quark Notes (o Sync de hoje, numa VPS aberta ao
público, ou um serviço hospedado no futuro), um arquivo enviado não consegue tomar o
controle do servidor, alcançar um recurso restrito da plataforma, modificá-la, tirar
dados de lá nem atacar outras pessoas por ela. Escrita em 02/12/2026, a pedido, antes
de existir uma versão em nuvem para o público.

> **Analogia.** O servidor é uma agência dos Correios que recebe caixas lacradas. Ela
> não abre nenhuma: pesa, confere se o remetente ainda tem cota, guarda num cofre sem
> porta para os escritórios e entrega só a quem tem o comprovante. Uma caixa com uma
> armadilha dentro não machuca a agência, porque ninguém ali a abre. O perigo fica em
> quem abre a caixa, na casa do destinatário; por isso a casa ganha uma sala de
> inspeção, onde a caixa é aberta longe do resto.

### A premissa que já protege, e o que ela custa

As notas e os anexos chegam ao servidor cifrados ponta a ponta, com chaves que ele não
tem. Por isso a defesa principal é uma regra: **o servidor nunca interpreta o conteúdo
de um arquivo**. Não descompacta, não lê como PDF, não gera prévia, não procura vírus,
não executa. Um arquivo malicioso só age onde é interpretado, e no servidor ninguém
interpreta.

Isso não quer dizer que ele só atinja quem o abre. Onde ele é aberto, no aparelho, um
arquivo que tome o controle do aparelho age com as chaves e as permissões daquela
conta, inclusive escrevendo em notas compartilhadas em que ela é editora. A cifra
impede o servidor de ler o arquivo, não esse efeito; as cotas e o leitor de PDF
isolado (itens 2 e 8) reduzem o risco, sem eliminá-lo.

O preço é que o servidor também não consegue examinar o arquivo. A verificação contra
malware, então, acontece onde o arquivo é decifrado: no aparelho de quem o recebe.

### Onde um arquivo pode atacar

| Alvo | Como o ataque viria | Defesa nesta fase |
|---|---|---|
| O processo do servidor | um quadro malformado que derruba o leitor do protocolo ou o faz reservar memória demais | itens 1, 3 e 4 |
| O disco e o banco | pedaços enviados até encher o disco, ou pedaços órfãos que nunca saem | item 2 |
| Recursos restritos | sair do servidor para o banco, os segredos, a rede interna ou o endereço de metadados da nuvem | item 4 |
| A conta de outra pessoa | pedir, trocar ou apagar pedaços de outra conta forjando o identificador | item 5 |
| A integridade dos arquivos | trocar, cortar ou reordenar pedaços, voltar um arquivo a uma versão antiga ou apagá-lo | item 6 |
| Os dados guardados | copiar o banco ou baixar tudo com um aparelho roubado | itens 6 e 7 |
| Quem recebe o arquivo | um PDF com armadilha, compartilhado por alguém ou por uma conta invadida | item 8 |
| As notas de outras pessoas | um aparelho tomado por um arquivo escreve, com o papel de editor daquela conta, nas notas compartilhadas com ela | itens 5, 8 e 10 |

### O que já existe (v0.9.9)

- O servidor guarda e repassa envelopes lacrados; o anexo vai em pedaços de 1 MiB
  cifrados com XChaCha20-Poly1305, e cada pedaço leva consigo o arquivo, a versão da
  chave, a sua posição e quantos pedaços existem: um pedaço trocado de lugar, movido
  para outro arquivo, um arquivo cortado ou completado com pedaços de outra cópia não
  abre.
- O protocolo tem tetos antes de ler: quadro de até 16 MiB, atualização de até 8 MiB,
  blob pequeno de até 64 KiB, e uma conexão que erra cinco vezes é fechada.
- Limites por endereço de IP para conexões, logins que falham, contas novas e
  consultas de link, escritos no código e não em variável de ambiente.
- No aparelho: o PDF entra até 100 MB, é reconhecido pelos bytes do começo e não pela
  extensão, e é lido em Rust (`lopdf`) com teto de descompressão e com uma falha do
  leitor contida (`catch_unwind`). O app não desenha PDFs; a janela roda com uma CSP
  que proíbe `iframe`, `object` e scripts de fora.
- A cópia das primeiras páginas mandada ao GROBID já sai sem scripts, ações de
  abertura, formulários, anexos embutidos e metadados.

### O que entra

1. **A regra "o servidor não interpreta", escrita e conferida.**
   - Nenhum código do servidor descompacta, analisa, converte ou mostra um pedaço; ele
     só confere tamanho, dono e posição.
   - Um teste no CI falha se o `qn-sync-server` passar a depender de um leitor de
     formato de arquivo (PDF, imagem, ZIP, Office, descompressão), porque essa
     dependência seria o primeiro passo para interpretar.
   - Nenhum pedaço vira arquivo no disco com nome vindo do cliente: tudo fica no
     Postgres (ou num object storage) sob identificadores conferidos em formato e
     tamanho, o que fecha a porta para nomes com `../` ou caracteres de controle.
   - Não existe rota HTTP que devolva um arquivo; os pedaços só saem pela conexão
     autenticada do Sync. Se um dia existir download pelo navegador, ele sai de um
     domínio separado, com `Content-Type: application/octet-stream`,
     `Content-Disposition: attachment`, `X-Content-Type-Options: nosniff` e
     `Content-Security-Policy: sandbox`, para que nada seja aberto como página.
   *Feito:* na v0.9.61, `crates/qn-sync-server/tests/sem_leitores.rs` conferido em todo
   `cargo test`: falha se a montagem normal do servidor (o `cargo tree` dele, com o que
   vem por outras crates) incluir um leitor de PDF, imagem, fonte, arquivo compactado,
   Office, áudio ou vídeo, um descompressor ou um adivinhador de tipo de arquivo; se o
   código do servidor, em qualquer subpasta de `src/`, usar o disco (`fs`, `File`,
   `OpenOptions`, `DirBuilder`, `Mmap`, procurados como identificadores); e se ele
   ganhar rota além de `/v1/sync` e `/health` ou usar `nest`, `fallback`, `merge`,
   `ServeDir` ou `ServeFile`. Um teste confere as próprias guardas em código feito
   para escapar de uma busca simples.
2. **Cotas por conta.** Hoje os limites são por IP; faltam limites por conta. Entram
   teto de espaço guardado, de número de pedaços e de bytes enviados por dia, conferidos
   antes de gravar; uma conta no limite recebe um erro claro, e a janela diz quanto
   resta. Pedaços órfãos (de um envio interrompido ou de um anexo apagado) são limpos
   depois de um prazo, e um alarme avisa quando o disco do servidor passa de um nível.
   Isso também impede que o Sync vire hospedagem gratuita de arquivos de terceiros.
   *Feito:* na v0.9.58 (protocolo 12). O servidor guarda por conta `used_bytes` e
   `used_items` e confere o teto na mesma instrução que grava, dentro da transação do
   item; o envio do dia fica em memória, por conta. Itens de até 64 KiB têm folga além
   do teto, para uma conta cheia ainda poder apagar e escrever; o índice da conta tem
   um espaço próprio para itens pequenos (256 MiB e 100 000 itens no histórico dele),
   que vale mesmo numa conta já acima dos tetos (se o próprio histórico do índice já
   passou desse espaço, o app dobra o índice levando a exclusão na base e só depois
   apaga a nota; se nem a dobra cabe, apaga a nota antes da mudança no índice, que é o
   que libera o espaço, com um recibo selado pela chave da conta que o servidor guarda
   e entrega aos outros aparelhos do dono: os que acompanham a nota a tiram mesmo que o
   aparelho que apagou caia antes de mandar a mudança do índice, e um anexo removido
   sozinho continua esperando a mudança do índice, assim como uma exclusão posta na
   fila por uma versão anterior, que só sai quando o espaço for liberado de outro
   jeito), trocas de chave nunca são recusadas
   por espaço, e envelopes não são recusados pelo envio do dia nem pelos tetos de espaço
   (contam no dia), só quando grandes demais ou pelos tetos do que pode esperar: 1 000 na
   caixa de cada destinatário e 512 MiB esperando de cada remetente. O servidor não inicia com tetos abaixo de um
   item, e cada migração cerca o servidor da versão anterior. O espaço é cobrado do dono do documento e o envio do dia de quem escreve; as dobras
   contam no dia, e uma dobra recusada por espaço continua devida. O app pausa só o que
   vai para o dono cheio (ou tudo, quando é o dia), sem cifrar de novo durante a pausa,
   e tenta de novo em 15 minutos, mesmo que a conexão caia e volte (as pausas ficam no
   cofre; se o cofre não puder ser lido ou gravado, a conexão seguinte pode tentar uma
   vez antes, e o servidor confere a cota de novo; antes, só quando o servidor confirma a remoção de
   uma nota ou de um anexo removido do dono cheio; a pausa pelo dia espera o seu tempo); a janela de
   sincronização mostra o espaço e as alterações guardadas. O alarme
   `QN_STORAGE_ALERT_GIB` soma o que as contas guardam, não o disco: o espaço livre do
   disco ainda fica para o monitoramento de quem hospeda. Um anexo removido em qualquer
   aparelho pede ao servidor que apague os pedaços dele, na mesma transação da mudança
   do manifesto. Um envio interrompido volta à fila na próxima conexão, porque o
   manifesto e os pedaços ficam guardados no aparelho; se o aparelho nunca mais se
   conectar, os pedaços já enviados ficam no servidor, contando no espaço da conta,
   até a limpeza dos órfãos abaixo.
   *Feito também:* na v0.9.59 (protocolo 13), a limpeza dos órfãos de envios
   interrompidos. O servidor guarda cada arquivo novo como provisório até um aparelho
   confirmá-lo (`Settle`), o que ele faz quando todos os pedaços e o manifesto da conta
   estão no servidor; um aparelho que recebeu o arquivo também confirma. Quem manda
   (`Upload`) renova o prazo a cada inscrição; quem só espera (`Follow`) não renova. O
   que ficou `QN_ORPHAN_DAYS` (30 por padrão) sem ser tocado é esvaziado, com o uso
   devolvido à conta, e quem acompanha o documento é avisado (`Reaped`): o aparelho que
   guarda o arquivo manda tudo de novo e só depois confirma, citando o esvaziamento que
   viu, e uma confirmação antiga é recusada. Documentos de antes do protocolo 13 contam
   como confirmados. Na v0.9.60, o aparelho que só espera o arquivo mostra na nota o
   PDF "chegando", com quanto já veio, e "Envio não concluído" quando o servidor
   esvaziou o envio, até chegar um pedaço depois do esvaziamento (o aparelho que
   guarda o arquivo está mandando de novo). Limite: um aparelho
   que cai entre o último pedaço e a confirmação, sem outro aparelho receber o arquivo
   no prazo, tem o envio esvaziado e manda de novo quando voltar.
   Limites: anexos removidos antes da v0.9.58 continuam no servidor, e apagar a nota
   deles não os remove (saem quando a conta é encerrada); o envio do dia recomeça
   quando o servidor reinicia.
3. **Leitor do protocolo à prova de entradas hostis.** Fuzzing do decodificador de
   quadros e de cada mensagem, com o tamanho declarado conferido antes de qualquer
   reserva de memória, tempo máximo por mensagem e o número de pedaços de um anexo
   conferido contra o teto de 100 MB. A ferramenta (`cargo-fuzz`) é de
   desenvolvimento, não vai no app, e entrou na v0.9.44 com o alvo `quadros_sync`
   ([FUZZING.md](FUZZING.md)), que exercita o mesmo `decode` que o servidor usa.
   *Feito:* na v0.9.62, cada mensagem tem um tempo máximo de trabalho no servidor
   (`WORK_LIMIT`, 30 s), contado por um relógio que para enquanto o servidor espera o
   cliente receber e recomeça a cada documento de uma assinatura; quem passa dele tem a
   conexão fechada e volta do seu cursor. Um passo que grava e avisa as conexões ao vivo
   (`Budget::hold`) termina antes do corte, para o aviso nunca se perder. Um cliente que leva mais de 5 minutos para
   aceitar um quadro é desligado (`SEND_STALL`), e a chegada de uma mensagem inteira já
   era limitada pelo `IDLE` (90 s). O teto de pedaços é conferido no aparelho que
   recebe, que é quem os junta: um anexo anunciado com mais de 100 MB, ou com um número
   de pedaços que não bate com o tamanho, não é esperado, não aparece como chegando e
   não tem pedaço guardado (`ManifestAttachment::fits`). O servidor não confere o
   número de pedaços porque não distingue um pedaço de uma edição (ambos cifrados); o
   espaço que um envio ocupa nele já é limitado pela cota da conta (entrega 1).
4. **Isolamento do processo no deploy**, junto com o Dokploy (fase 0):
   - contêiner com usuário sem privilégio, sistema de arquivos só de leitura, imagem
     sem shell, todas as *capabilities* retiradas, `no-new-privileges`, perfil
     seccomp padrão e limites de memória, CPU e processos;
   - saída de rede bloqueada, menos para o Postgres: um servidor invadido não abre
     conexões para a internet, a rede interna nem o endereço de metadados da nuvem
     (`169.254.169.254`), o que corta o ataque a outros serviços (SSRF) e a saída por
     um canal novo. Não corta a saída pela conexão que os clientes já abriram com o
     Sync: por ela, um processo invadido pode devolver o que o seu papel no Postgres
     lê. O que ele lê é texto cifrado e metadados, e essa via é limitada pelos itens 6
     (cifra e enchimento), 7 (limite de download) e 10 (alertas);
   - Postgres só na rede interna, com um papel que enxerga apenas as tabelas do Sync:
     sem superusuário, sem `CREATE EXTENSION`, sem `COPY ... PROGRAM` e sem ler
     arquivos do servidor;
   - segredos pelo OpenBao, nunca no repositório nem na imagem; métricas e saúde só na
     rede interna, fora da porta pública.
5. **Autorização em cada pedido.** Cada pedido de pedaço, de documento ou de envelope
   confere se o aparelho tem acesso àquele item, e quem só lê não escreve nem apaga.
   Testes tentam, com identificadores forjados, ler, trocar e apagar itens de outra
   conta, e todos devem falhar.
   *Feito:* na v0.9.61, o teste `forged_ids_reach_nothing_of_another_account` (na
   memória e no Postgres) faz um estranho, um leitor e um editor pedirem, sobre o
   documento de outra pessoa, tudo o que é só do dono ou de quem escreve: escrever
   (estranho e leitor), publicar época de chave, trocar a base (`Compact`), apagar,
   compartilhar, tirar um membro, confirmar o envio (`Settle`), mandar envelope de
   chave citando o documento e, para o estranho, acompanhá-lo. Tudo é recusado, e no
   fim o histórico, os membros e os papéis estão como estavam. Também: um leitor não se
   promove; um id de envelope que vaza não deixa outra conta tirá-lo da caixa do
   destinatário; a assinatura de outra conta não revoga um aparelho; e cinco recusas
   seguidas encerram a conexão de quem fica tentando. O código já conferia tudo isso;
   os testes travam o comportamento.
6. **Integridade e dados roubados.** A cifra dos pedaços já impede trocar, mover,
   cortar ou adulterar um pedaço sem ser notado. Falta perceber um arquivo inteiro
   trocado por uma versão antiga e válida, ou apagado. Um manifesto assinado sozinho
   não basta: ele prova quem o assinou, não que é o mais recente, e o servidor pode
   devolver um arquivo antigo junto com o manifesto antigo que o acompanhava, ou
   omitir um arquivo e a sua linha. Por isso, junto com a auditoria da fase 10:
   - o manifesto da conta lista cada item (nota e anexo) com a sua versão e o hash do
     seu conteúdo cifrado, e leva um contador que só cresce, assinado com a chave da
     época por um aparelho da conta;
   - cada aparelho guarda, no cofre, o contador e o hash do último manifesto que
     aceitou, e recusa um manifesto com contador menor, ou com o mesmo contador e
     outro hash, avisando a pessoa em vez de sincronizar;
   - o aparelho compara o que recebe com a lista do manifesto: um item listado que o
     servidor não entrega, ou entrega numa versão anterior, é dado como retido e
     avisado, nunca tomado como apagado;
   - um aparelho novo recebe o contador atual de um aparelho já confiável no mesmo
     passo em que recebe as chaves (fase 10), e não do servidor.

   Quem rouba o banco leva só texto cifrado; para que esse roubo não seja aberto anos depois por um computador
   quântico ("guardar agora, decifrar depois"), vale a migração dos envelopes para
   X25519 com ML-KEM-1024 da fase 10, pela [declaração 1 do CIRG](https://cirg.org/statements/1/).
   O que o banco ainda revela (tamanhos e horários) diminui com o último pedaço
   completado até um tamanho padrão.
7. **Extração por um aparelho roubado.** Limite de download por conta, aviso quando um
   aparelho novo baixa tudo de uma vez, e revogação de aparelho que corta o acesso na
   hora. Os registros do servidor nunca levam conteúdo, chave nem identificador
   completo.
8. **A sala de inspeção, no aparelho.**
   - O PDF é lido num processo separado do app, com tempo e memória limitados, como
     já acontece com o modelo local: uma falha no leitor derruba só esse processo.
   - Esse processo é isolado em cada sistema: sem rede, sem acesso aos arquivos da
     pessoa nem ao cofre, e recebendo só os bytes daquele PDF pelo canal com o app, de
     que devolve só o texto e os campos pedidos. O mecanismo fica em aberto (no Linux,
     namespaces, Landlock e seccomp; no macOS, a App Sandbox; no Windows, um
     AppContainer ou um token restrito), mas o nível é esse.
   - Enquanto um sistema não tiver esse isolamento, nele um PDF que veio de outra
     pessoa não é lido pelo app: fica guardado e pode ser salvo com aviso, mas não tem
     texto extraído, ficha nem resumo. Os PDFs que a própria pessoa anexou seguem como
     hoje.
   - "Salvar cópia" de um arquivo que veio de outra pessoa oferece, por padrão, a
     cópia limpa (sem scripts, ações de abertura, formulários nem anexos embutidos),
     com o arquivo original como opção avisada.
   - O nome salvo é limpo: sem barras, sem nomes reservados do Windows, sem extensão
     dupla (`artigo.pdf.exe`) e sem o caractere que inverte o sentido do texto e
     disfarça a extensão.
   - Arquivos compartilhados por outra pessoa mostram quem os mandou e nunca abrem
     sozinhos.
   - *Feito em parte:* na v0.9.63, "Salvar cópia" entrega por padrão a cópia limpa
     (todas as páginas, sem scripts, ações ao abrir, formulários, links, anexos
     embutidos nem metadados), com o original como opção avisada; um PDF de que não
     dá para fazer cópia limpa (cifrado, danificado ou grande demais para reescrever)
     diz isso e só sai como original, marcado. O nome salvo já era limpo (sem pastas,
     barras, nomes reservados do Windows nem marcas que invertem o texto, e sempre
     terminado em `.pdf`); agora também perde a terminação de programa que trouxer
     (`artigo.pdf.exe` vira `artigo.pdf`, `leia-me.exe` vira `leia-me.pdf`). Nada é
     aberto sozinho: o app só grava a cópia em Downloads.
   - *Achado da v0.9.63:* hoje nenhum anexo de outra conta chega pela
     sincronização (um PDF que a própria pessoa importa do disco pode, claro, ter sido
     feito por qualquer um, e é tratado como dela). Os arquivos viajam só no manifesto
     da própria conta, com a chave embrulhada pela
     chave mestra dela, num documento derivado do id da conta; o arquivo que alguém
     anexa a uma nota compartilhada fica no manifesto de quem anexou e não vai ao
     dono. Por isso a marca de quem mandou e a regra de não ler PDF alheio sem
     isolamento entram junto com o compartilhamento de arquivos entre contas, quando
     ele existir. O que resta agora é o leitor: os PDFs da própria pessoa (e os que um
     aparelho roubado da conta mandasse) ainda são lidos no processo do app, para a
     busca, a ficha e o GROBID; a leitura em processo separado e isolado é a próxima
     parte desta entrega.
   - *Feito na v0.9.64:* todo PDF é lido no `qn-leitor`, um processo separado que o
     app inicia a partir de si mesmo para cada leitura (a ficha ao importar, a busca,
     o resumo, o GROBID e a cópia limpa). No Linux, antes de ler o arquivo, ele
     limita a si mesmo: memória proporcional ao arquivo (até 8 GB de endereços),
     30 s de CPU, nenhum arquivo gravado, no máximo 4 descritores abertos (a
     entrada, a saída, o erro e um livre, o 3, de que o Landlock precisa para se
     montar; este limite é o tamanho da sala, não uma tranca), nenhum processo
     novo, e se marca como não depurável (isso barra a inspeção comum por outro
     programa do mesmo usuário; um processo com `CAP_SYS_PTRACE` ainda pode
     inspecioná-lo); com o arquivo já lido e
     antes de interpretá-lo, ele se tranca com seccomp (só memória nunca
     executável, tempo, sorteio, a resposta na saída e a saída do processo; o resto
     volta recusado; num processador que o seccompiler não conhece, ele não lê) e
     com Landlock (sem nenhum direito de arquivo, sem bind nem connect TCP, sem
     sinal ou socket abstrato para fora; os outros tipos de socket quem recusa é
     o seccomp), este em melhor esforço: num kernel antigo vale em parte ou não vale. No macOS valem os
     limites de arquivos e de CPU (o de memória é pedido, mas sem garantia:
     conforme a versão o macOS pode recusá-lo ou não cumpri-lo, e falta testar
     num Mac, então ali não há limite de memória garantido); se o sistema recusar
     outro limite, o leitor não lê. No Windows, só o processo separado. Em todo sistema o app o mata
     depois de 60 s. Qualquer falha dá a mesma resposta de um arquivo ilegível, e
     nunca se volta a ler dentro do app; onde importa, a falha é distinguida: ao
     importar, o PDF é recusado sem guardar nada (para não ficar guardado "sem
     DOI"), e na busca o PDF mantém os trechos que tinha. Ficam em aberto: no macOS
     e no Windows, a App Sandbox e o AppContainer; e o que o leitor devolve é
     aceito como verdade, então um erro de lógica no interpretador, ou um leitor
     tomado por uma falha nele, poderia devolver uma ficha, um texto ou uma cópia
     "limpa" errados. O `unsafe_code = forbid` vale só para os crates do
     workspace: as dependências que interpretam o PDF (lopdf, encoding_rs) ficam
     fora dele, então a falha pode estar nelas, na lógica ou no compilador; no
     Linux as trancas não lhe deixam mais nada a fazer. Um arquivo trazido de
     antes de uma troca de chaves em que o leitor falha espera a próxima abertura
     do cofre, guardando os pedaços, para não segurar o cofre a cada poll.
   - Verificação opcional com o antivírus que já está no computador (ClamAV pelo
     `clamd` local, ou o Microsoft Defender no Windows) antes de salvar a cópia, com a
     ligação escrita por nós, sem dependência nova. Pelo ClamAV, o arquivo não sai do
     aparelho. Pelo Defender, pode sair: conforme o envio de amostras e a proteção na
     nuvem estiverem ligados, o Defender manda o arquivo à Microsoft para análise.
     Por isso o app lê essa configuração antes; se o Defender puder enviar amostras,
     diz isso com essas palavras e só verifica com o sim da pessoa, a cada vez.
   - *Feito na v0.9.65:* o crate `qn-antivirus`, sem dependência nenhuma, conversa
     com o `clamd` pelo socket local (comando `INSTREAM`) e com o Defender pelo
     `MpCmdRun.exe` numa cópia na pasta do próprio app, apagada ao fim (as sobras
     de uma queda saem numa verificação do Defender feita mais de dez minutos
     depois), com `-DisableRemediation`
     para que o Defender não aja sozinho. Do ClamAV, o app só usa um socket cujas
     pastas são do sistema ou do dono do socket e que nenhum outro usuário nem grupo
     algum pode escrever (um em `/tmp` é recusado), confere também as pastas acima de
     cada passo do nome dado (um atalho numa pasta aberta é recusado) e que o dono do
     socket é o sistema, o próprio usuário ou uma conta do ClamAV, e guarda o caminho real que
     conferiu, para que nenhum programa se passe pelo antivírus e leia o arquivo;
     cada passo da conversa, a conexão incluída, cabe num prazo, e no máximo quatro
     threads de conexão existem ao mesmo tempo, presas ou não, mesmo com muitas
     verificações juntas (uma nova espera a vez no próprio prazo, e falha na hora
     se as quatro estão presas num daemon de fila cheia); com ele, a
     verificação já vem marcada. Do Defender, o app lê `AntivirusEnabled`,
     `AMRunningMode`, `MAPSReporting` e `SubmitSamplesConsent` a cada vez que o
     diálogo abre (a saída do PowerShell vai para um arquivo, sem thread presa num
     cano); só nuvem desligada ou
     amostras nunca enviadas contam como "não envia", e em qualquer outro caso (ou
     se não der para ler) o diálogo avisa e deixa a verificação desmarcada, e o app
     se recusa a verificar sem esse sim. O texto diz também que a proteção em tempo
     real do Windows segue as mesmas regras e pode olhar a cópia salva de qualquer
     jeito; um Defender desligado, fora do modo normal ou cujo modo não dá para ler
     não é usado. Se a procura em si falhar e o app não souber se há antivírus, o
     diálogo diz isso e o botão vira "Salvar sem verificar"; um ClamAV instalado que
     não responde conta como antivírus nenhum (botão de salvar comum). Uma resposta
     do ClamAV sem o NUL final é erro, nunca "limpo". Um resultado que não seja limpo não salva
     nada e oferece salvar mesmo assim: ameaça encontrada (com o nome, quando o
     antivírus dá), arquivo grande demais para o antivírus, antivírus que não
     respondeu, e o código 2 do Defender, que a Microsoft documenta tanto para
     ameaça não removida quanto para erro de varredura (o app diz que não sabe qual
     dos dois foi). Ficam em aberto: o ClamAV no Windows (que fala por TCP, onde o
     app não teria como saber quem escuta) e um teste do Defender num Windows de
     verdade (a lógica é testada no Linux; o CI não tem Windows).
9. **Se a nuvem um dia processar arquivos** (um GROBID hospedado, uma prévia, a IA na
   nuvem): cada arquivo é lido numa caixa de areia descartável (gVisor ou uma microVM
   Firecracker), sem rede, sem segredos, sem privilégio e com tempo máximo, uma caixa
   por arquivo, destruída depois. O que sai dela é tratado como opinião, conferido
   como já fazemos com o modelo e o GROBID. Essa caixa roda longe do Sync, e como o
   arquivo deixaria de ser ponta a ponta, só vai com a permissão da pessoa a cada
   arquivo, como a busca no Crossref.
10. **Detecção e resposta.** Alertas para picos de login recusado, cotas estouradas e
    conexões fechadas por erro; um registro de eventos de segurança sem conteúdo; um
    roteiro de incidente escrito antes de precisar; e backup imutável, fora do
    servidor, com restauração testada, para que nem um ataque que apague o banco leve
    os dados.
    *Feito na v0.9.66 e na v0.9.67.* Na v0.9.66, o servidor conta quatro tipos de evento de
    segurança (login recusado, item barrado pela cota, conexão fechada por erro do
    cliente ou pelo tempo máximo, pedido barrado pelos limites por endereço) e escreve
    cada um no registro de segurança (linhas com o alvo `qn_security`), com o tipo do
    evento (`event`), o número da conexão (menos na conexão recusada pelo limite antes
    de abrir, que ainda não tem número), o endereço e o motivo, nunca conteúdo, chave nem identificador inteiro
    (conta e nota só pelos 4 primeiros bytes). Quando um tipo chega ao teto dentro da
    janela, somando tudo (`AlertRules`: 20 logins recusados em 5 min, 30 itens barrados
    em 10 min, 50 conexões fechadas por erro em 5 min, 50 pedidos barrados em 5 min),
    sai um alerta (`qn_security::alert`, nível `ERROR`), e o mesmo tipo fica uma hora
    sem alertar de novo. Os totais aparecem numa página interna (`GET /metrics`,
    formato Prometheus) num endereço separado, `QN_ADMIN_BIND`, que o compose deixa só
    dentro do contêiner; a porta pública não a serve. O roteiro de incidente está em
    [ROTEIRO-DE-INCIDENTE.md](ROTEIRO-DE-INCIDENTE.md).
    *O resto, na v0.9.67:* o serviço `backup` do compose (perfil `backup`) faz um
    `pg_dump` por dia, cifra com o age para uma chave pública (a secreta fica fora do
    servidor) e envia a cópia, com a soma `.sha256`, para um bucket S3 com bloqueio
    de objetos, por uma credencial que só grava; `qn-restore` confere a soma, recusa
    um banco em uso, restaura e sobe a trava de servidor único; e o ensaio
    (`deploy/backup/testar.sh`) roda no CI a cada PR. O servidor guarda uma geração
    do registro (protocolo 14), que a cópia deixa de fora: os dados restaurados
    ganham uma nova, e cada aparelho que a vê diferente, ou vê o registro terminar
    antes do ponto que já tinha lido, reenvia sozinho o que o servidor perdeu
    (edições, notas novas, chaves, convites, remoções e revogações que ele fez). Os
    limites estão no roteiro de incidente.

### Entregas, em PRs separados

1. Cotas por conta e limpeza de pedaços órfãos, com testes.
2. Testes de autorização com identificadores forjados e a trava no CI contra leitores
   de formato no servidor.
3. Fuzzing do leitor do protocolo (o `cargo-fuzz` e o alvo `quadros_sync` entraram na
   v0.9.44; o tempo máximo por mensagem e o teto de pedaços dos anexos, na v0.9.62).
4. Endurecimento do deploy (imagem, contêiner, rede e papel do Postgres), junto com o
   Dokploy.
5. A sala de inspeção no aparelho: leitura em processo separado e isolado, cópia limpa, nome
   limpo e a marca de quem mandou (cópia limpa e nome limpo na v0.9.63; o leitor em
   processo separado, trancado no Linux, na v0.9.64; a marca de quem mandou espera o
   compartilhamento de arquivos entre contas, e o isolamento no macOS e no Windows,
   a App Sandbox e o AppContainer).
6. Antivírus local opcional (na v0.9.65).
7. Alertas, roteiro de incidente e backup imutável (alertas, registro de segurança e
   roteiro na v0.9.66; backup imutável, restauração testada e reenvio pelos
   aparelhos na v0.9.67).
8. A caixa de areia da nuvem, só se a nuvem passar a processar arquivos.

**Pronto quando:** uma bateria de arquivos e quadros hostis (bombas de descompressão,
PDF com script e ações de abertura, arquivo poliglota, tamanho declarado gigante,
identificadores forjados, envio além da cota) roda contra o servidor e o app, e o
servidor continua de pé, não grava além da cota e nunca toca o conteúdo; o processo
que lê PDFs, em cada sistema em que lê PDFs de outras pessoas, comprovadamente não
abre conexão de rede nem lê um arquivo além do que recebeu; a inspeção
do contêiner mostra usuário sem privilégio, disco só de leitura, nenhuma capability e
nenhuma saída de rede além do Postgres; e a lista de verificação de upload de
arquivos da OWASP está conferida item a item.

**Custo estimado:** médio. A maior parte é teste e configuração; o trabalho grande é a
leitura do PDF em processo separado, nos três sistemas operacionais.

### Riscos

- **O servidor não vê malware.** É a troca da cifra ponta a ponta: a nuvem não pode
  barrar um arquivo infectado. A defesa fica no aparelho, e a tela diz isso com
  palavras simples a quem recebe um arquivo compartilhado.
- **Falso positivo do antivírus:** um artigo legítimo marcado como suspeito. A pessoa
  vê o aviso e decide; o app não apaga nada sozinho.
- **Caixa de areia em três sistemas:** isolar um processo é diferente no Linux, no
  macOS e no Windows, e limites de tempo e memória não impedem um leitor tomado de agir
  com as permissões da pessoa. Por isso o isolamento entra sistema por sistema, e até
  ele chegar a um sistema, ali o app não lê PDFs que vieram de outras pessoas.
- **Dependências novas:** qualquer biblioteca de isolamento entra só com aprovação e
  licença conferida (o `cargo-fuzz` já foi aprovado e entrou na v0.9.44).

## Fase 15 · Referências e ABNT

**Objetivo:** citar, formatar e conferir referências no padrão que a banca e a revista
pedem, ABNT em primeiro lugar, sem sair do cofre e sem mandar a biblioteca para
nenhum serviço. É a primeira das três fases acadêmicas (15, 16 e 17), acrescentadas em
02/12/2026, a pedido, para que o Quark Notes fale a língua de quem faz mestrado,
doutorado e artigos. Vem depois da fase 14 e usa a biblioteca da fase 9 (`qn-cite`,
importação e exportação de BibTeX e RIS, DOI com permissão).

> **Analogia.** Pense na tese como uma obra. A fase 9 montou o almoxarifado: os PDFs, a
> busca e a biblioteca. As fases 15, 16 e 17 trazem, nessa ordem, as normas técnicas,
> a bancada de leitura e o canteiro de montagem. Esta primeira é o fiscal de normas,
> que confere cada peça contra a NBR antes de ela entrar na parede.

### O que entra

1. **Motor de citações local.** Formata citações e referências em ABNT e em qualquer
   estilo CSL (há cerca de 2.600 no repositório oficial), no editor, na exportação e
   na lista de referências da nota. A biblioteca candidata é a `hayagriva`, em Rust e
   com licença MIT, que lê estilos CSL; é dependência nova e só entra com aprovação.
   O estilo ABNT do repositório CSL descreve a norma de 2002, então o resultado é
   conferido, caso a caso, contra a NBR 6023:2018 (referências) e a NBR 10520:2023
   (citações), e as diferenças viram ajustes no estilo usado pelo app, com teste.
2. **Verificador de referências.** Na nota ou no manuscrito, aponta citação sem
   referência, referência que nunca foi citada, campo que a ABNT exige e está faltando
   (local, editora, páginas, data de acesso) e DOI malformado. Conferir se o DOI
   existe na rede usa a busca da fase 9, com a mesma permissão a cada busca.
3. **Ponte com o Zotero instalado.** Lê, só para leitura, a biblioteca do Zotero que já
   está na máquina, pela API local do Zotero 7 (que a pessoa liga nas preferências
   dele e que só responde no próprio computador). Assim, quem tem anos de Zotero não
   migra nada: escolhe as coleções e o app importa ou mantém em dia as fichas. Sem a
   API ligada, o caminho é o arquivo exportado (BibTeX ou CSL-JSON), que a fase 9 já
   lê. O código do Zotero é AGPL, então dele vêm só ideias e o formato público da API.
4. **Citar por identificador.** Digitar `@doi:` ou `@pmid:` seguido do número cria a
   ficha e insere a citação. O DOI usa a busca da fase 9 (Crossref ou OpenAlex); o
   PMID precisa de um serviço novo, o PubMed, que entra com a mesma regra: buscar os
   dados fora do aparelho pede permissão a cada vez, e com a ficha já na biblioteca
   nada sai do computador.
5. **Alerta de artigo retratado.** A base do Retraction Watch, hoje aberta pelo
   Crossref, é baixada com o seu sim e comparada com os DOIs da biblioteca no próprio
   aparelho, sem mandar a lista de artigos a ninguém. Um artigo retratado ganha um
   aviso na ficha e no verificador do item 2, com a data e o motivo publicados.

### Entregas, em PRs separados

1. Motor de citações e estilo ABNT conferido contra as NBR (depois da aprovação da
   `hayagriva`).
   *Feito na v0.9.82:* `qn-cite` ganhou o formatador (`format.rs`) sobre a `hayagriva`
   0.10.1 (MIT/Apache, aprovada em 11/12/2026) e um estilo ABNT nosso
   (`styles/abnt.csl`), escrito do zero a partir das regras da NBR 6023:2018 e da
   NBR 10520:2023, sem copiar o estilo do repositório CSL nem os exemplos das normas,
   que são pagas. Os testes usam obras inventadas, uma de cada tipo pedido no critério
   de pronto (artigo, livro, capítulo, tese, página da web, norma, lei), mais obra sem
   autor, et al., dados faltando ([S. l.], [s. n.], [s. d.]) e letra no ano (2021a);
   cada uma confere com a string exata esperada. "Conferir referências" mostra a lista
   ABNT das obras citadas, com negrito e itálico, e um botão que a copia em texto e em
   HTML. Limites conhecidos: duas obras dos mesmos autores saem como
   "(Lima; Costa, 2021a; 2021b)", com ponto e vírgula entre os anos onde a norma pede
   vírgula, porque a `hayagriva` aplica o separador desse grupo depois de cada autor
   e estragaria as outras citações; estilos CSL do usuário já são lidos (até 512 KiB e 32 atributos por
   tag, por dois avisos do leitor XML que a `hayagriva` usa), mas ainda não há tela
   para escolhê-los; a lista ainda não entra no editor nem na exportação.
2. Verificador de referências.
   *Feito na v0.9.80:* "Conferir referências" na barra da nota de texto lê cada
   `.cite {chave}` (fora de código, de citação escapada e de chamada colada a uma
   palavra) e aponta chave sem referência (com a linha e a chave certa quando só
   maiúsculas ou acentos diferem), chave repetida entre duas referências, campo que a
   ABNT exige e falta (por tipo de obra, resumido por nós da NBR 6023) e DOI malformado;
   com uma pasta escolhida, lista as referências dela nunca citadas. O manuscrito de
   teste com erros plantados tem todos achados e nenhum falso. Conferir na rede se o
   DOI existe fica para quando a busca da fase 9 entrar no verificador.
3. Ponte com o Zotero.
   *Feito na v0.9.83:* a janela "Importar referências" lê as coleções do Zotero 7 pela
   API local (`http://127.0.0.1:23119/api`, só no próprio computador, sem proxy nem
   redirecionamento), mostra a árvore delas e importa as marcadas para a pasta aberta,
   só para leitura. Cada ficha guarda a chave do item e uma impressão digital da ficha
   (a versão do Zotero só muda com a sincronização dele); importar de novo
   atualiza só o que mudou no Zotero, mantendo a chave de citação, os campos do app e
   o que o Zotero deixou vazio, e só reescreve o texto da nota se ele ainda for o
   gerado da ficha. Obras que o cofre já tem (por arquivo, por outra coleção ou na
   lixeira) não se repetem. Zotero fechado, API desligada, resposta desconhecida e
   mais de 2.000 obras ou de 5.000 coleções têm mensagem própria, com o arquivo
   exportado como saída. Os
   testes usam um servidor de mentira com itens inventados no formato documentado da
   API, nunca uma biblioteca real; do código do Zotero (AGPL) nada foi usado. Limites
   conhecidos: marcar uma coleção não traz as subcoleções; notas, anexos, anotações e
   PDFs do Zotero não vêm.
4. Citar por identificador.
   *Feito na v0.9.84:* na nota de texto, `@doi:` ou `@pmid:` seguido do número oferece
   a citação. A biblioteca é consultada primeiro, no próprio computador: obra que já
   está nela vira `.cite {chave}` na hora. Obra que falta oferece um serviço por tipo
   (Crossref ou OpenAlex para DOI, PubMed para PMID), e escolher um abre a pergunta,
   que nomeia o identificador, o serviço e o que sai do computador; nada vai sem o
   sim, e a pergunta volta a cada busca. Todo pedido leva o nome e a versão do app
   (`User-Agent`), e o PubMed recebe também `tool=QuarkNotes` (nenhum e-mail). Resposta sobre outra obra é recusada sem criar nada; obra que
   apareceu no cofre durante a busca é citada, não repetida. O texto digitado só vira
   a citação se ainda estiver no lugar, igual (editar o próprio identificador
   o invalida); senão o aviso dá a citação, e a lista de notas é relida. Os testes
   usam respostas inventadas no formato documentado do E-utilities. Limite conhecido:
   a busca por identificador ainda não aparece no painel da ficha.
5. Alerta de retratação.
   *Feito na v0.9.85:* no "Conferir referências", "Baixar a base de retratações"
   mostra antes o que sai (um pedido do arquivo público do Retraction Watch, cerca de
   70 MB, publicado pelo Crossref no GitLab, com só o nome e a versão do app) e só
   baixa com o sim. O arquivo é lido enquanto chega por um leitor de CSV próprio, com
   limites contra arquivo hostil, cancelar, 60 s sem bytes, teto de 512 MiB e piso de
   1.000 avisos; um arquivo ruim nunca troca a base boa. O índice por DOI e PMID fica
   na pasta dos modelos, fora do cofre e da sincronização, e a comparação corre no
   aparelho a cada conferência. Obra citada que a base lista aparece com tipo, data e
   motivos publicados, e a ficha mostra o mesmo aviso. Dá para atualizar e apagar a
   base. Atribuição: Retraction Watch, via Crossref. Limites conhecidos: obra sem DOI
   nem PMID não é conferida; correções ficam de fora; a base não se atualiza sozinha.

**Pronto quando:** um conjunto de referências de teste (artigo, livro, capítulo, tese,
página da web, norma, lei) sai igual ao exemplo da NBR 6023:2018 em cada tipo, e as
citações seguem a NBR 10520:2023; o verificador acha cada erro plantado num manuscrito
de teste e nenhum falso; a importação do Zotero traz uma biblioteca de exemplo sem
perder campos; e uma captura de tráfego mostra que formatar, verificar e checar
retratações não abre conexão nenhuma além das buscas que a pessoa autorizou.

**Custo estimado:** médio. O trabalho grande é conferir o ABNT contra as normas, tipo a
tipo.

### Riscos

- **ABNT desatualizada no CSL:** sem a conferência do item 1, o app formataria pela
  norma de 2002. Por isso o teste usa os exemplos das normas vigentes.
- **Normas pagas:** as NBR são vendidas pela ABNT e não podem ser copiadas para o
  repositório. Os testes descrevem o resultado esperado com exemplos próprios.
- **Licenças:** o pacote de ABNT para Typst (`quati-abnt`) e o Zotero são AGPL: servem
  só de inspiração, sem copiar código.
- **API local do Zotero:** pode mudar entre versões; a ponte avisa quando não reconhece
  a resposta e cai para o arquivo exportado.

## Fase 16 · Leitura e revisão de literatura

**Objetivo:** ler artigos e transformar o que foi lido em material de tese: destaques
que viram notas citáveis, uma matriz que compara os estudos e a triagem de uma revisão
sistemática até o diagrama PRISMA 2020, tudo no cofre cifrado.

> **Analogia.** É a bancada de leitura: a mesa onde cada artigo é desmontado, as peças
> úteis vão para gavetas etiquetadas (a matriz) e o que não serve sai com o motivo
> anotado, para a banca ver por que saiu.

### O que entra

1. **Leitor de PDF com destaque que vira nota.** Hoje o PDF anexado só pode ser salvo
   como cópia, para abrir em outro programa. Esta fase traz um leitor dentro do app
   (candidato: o PDF.js, Apache-2.0, dependência nova que só entra com aprovação), que
   abre o arquivo do cofre sem gravá-lo decifrado no disco e, como pede a fase 14, só
   lê num processo isolado um PDF que veio de outra pessoa. Marcar um trecho cria uma
   nota com o texto, a citação no estilo escolhido (fase 15) e um link que reabre o
   PDF naquela página. O destaque fica guardado no cofre, não dentro do PDF.
   *Feito na v0.9.87:* o PDF.js entrou (6.5.438, aprovado em 12/12), em pedaço próprio,
   carregado só no primeiro PDF, lendo a cópia limpa que o processo isolado já faz
   (fase 14) direto na memória, sem formulários, scripts, links nem anotações. O
   destaque fica na nota do PDF (`highlight/{id}`) e a nota criada guarda de onde veio
   (`quark-source`), os dois no mapa de elementos, então chegam aos outros aparelhos
   sem protocolo novo, e o botão "Abrir no PDF" reabre a página certa lá. A citação sai
   em ABNT, o único estilo embutido; quando houver escolha de estilo, a nota usa o
   escolhido. *Falta:* clicar na marca desenhada para abrir a nota (hoje só pelo
   painel) e destacar um trecho que passa de uma página para a outra.
2. **Matriz de extração.** Uma tabela com uma linha por artigo e uma coluna por
   variável (amostra, intervenção, desfecho, resultado). Cada célula guarda o trecho e
   a página que a sustentam, como o resumo estruturado da fase 9. O modelo local pode
   sugerir o preenchimento, e o que ele não acha no texto fica vazio, nunca inventado.
   A matriz exporta para CSV e para planilha.
   *Feito na v0.9.86 (2a, a matriz à mão):* nota nova `matrix` (protocolo 20), com
   linhas só de artigos da biblioteca, uma vez cada, e variáveis com nome e pergunta.
   Cada célula guarda a resposta, a página e o trecho (trecho sem página é recusado),
   ou "não consta no artigo", que se distingue de célula vazia. Duas pessoas em
   células diferentes não perdem nada. Exporta para CSV (com proteção contra fórmula)
   e `.xlsx` escrito sem biblioteca, com os títulos no idioma da janela. A chave da
   leitura do modelo já está reservada no cofre.
   *Feito na v0.9.88 (2b, o modelo preenche):* "Preencher pelo modelo", para todos os
   artigos ou um só, pergunta ao modelo local só as células vazias, em grupos de seis
   variáveis, lendo as quatro primeiras páginas do PDF. Cada resposta só entra com o
   trecho impresso na página citada (a conferência do resumo estruturado) e fica como
   leitura, por baixo do que a pessoa escreve; só o app grava leituras. O que a página
   não confirma fica vazio e é nomeado no aviso. *Falta:* ler o artigo inteiro, além
   das primeiras páginas (um resultado que só aparece adiante hoje fica para a
   pessoa).
3. **Triagem de revisão sistemática.** Importar os resultados de uma busca (RIS ou
   BibTeX), tirar duplicados, marcar cada artigo como incluído ou excluído com o
   motivo, primeiro por título e resumo e depois pelo texto completo, e gerar o
   diagrama de fluxo PRISMA 2020 com as contagens de cada etapa. Dois revisores, em
   aparelhos diferentes, triam às cegas, e o app mostra as divergências e o índice de
   concordância.
   *Feito na v0.9.89 (3a, a triagem de um revisor):* nota nova `screening` (protocolo
   21). Cada busca vem do arquivo da base (RIS, BibTeX ou CSL-JSON), com o nome da base
   e o dia; os artigos novos entram na biblioteca e os repetidos (no arquivo ou entre
   buscas) contam como duplicados, com marcação à mão do que a importação não pegou.
   Título e resumo, depois texto completo, onde toda exclusão pede motivo e existe "sem
   acesso". Cada decisão fica em nome do revisor (impressão digital do cofre), e só o
   app grava buscas e registros, então o diagrama PRISMA 2020, na tela, em SVG e no CSV,
   sempre fecha.
   *Feito na v0.9.90 (3b, dois revisores às cegas):* o modo cego esconde as decisões
   dos outros numa etapa até todos a terminarem ("Terminei", que só vale com todos os
   registros decididos); o texto completo abre depois de título e resumo se revelar; a
   divergência mostra a decisão de cada revisor lado a lado e recebe a resolução da
   equipe, que conta no PRISMA; e cada par de revisores tem a concordância e o kappa de
   Cohen, nas faixas de Landis e Koch. O modo cego é um acordo de equipe: as decisões
   continuam sincronizadas, a tela só não as mostra antes da hora. A resolução vale só
   para as decisões que resolveu: se um revisor muda a sua, a divergência volta. Conta
   como revisor da etapa quem já decidiu algum registro dela ou disse que a terminou
   (dar o nome não basta): se A e B terminarem antes de C começar, a etapa se revela e C
   vê as decisões dos dois antes de decidir; com mais de dois revisores, cada um decide
   ao menos um registro antes de alguém terminar. Um aparelho na v0.9.89 ignora o modo
   cego e as resoluções, então a equipe atualiza todos antes de resolver divergências.
4. **Revisão espaçada dos destaques.** Os destaques podem virar cartões de revisão, com
   o agendamento do algoritmo FSRS (a biblioteca `fsrs` 7.0.0, em Rust, BSD-3-Clause,
   aprovada pelo dono do projeto em 13/12/2026).
   *Feito na v0.9.91 (4a, cartões e agenda com os pesos padrão):* no leitor de PDF, o
   botão de cartões ao lado de um destaque o põe na revisão (ou o tira, com as respostas).
   A aba "Revisão" mostra um cartão por vez, com o trecho, o arquivo, a página, "Abrir no
   PDF" e as quatro respostas (esqueci, difícil, bom, fácil), cada uma com a espera que
   daria. Cartões (`r:card:<destaque>`) e respostas (`r:log:<id>`, uma por elemento, para
   dois aparelhos não perderem respostas) ficam na lista de tarefas da conta, que é
   pessoal e nunca compartilhada: estudar os destaques de uma nota compartilhada não
   escreve na nota dos outros. A agenda refaz o histórico com os pesos padrão do FSRS-7 e
   retenção de 90%, e o que a sincronização traz é lido como não confiável. Sem tipo novo
   de nota e sem protocolo novo: versões antigas ignoram essas chaves.
   *Feito na v0.9.92 (4b, pesos ajustados ao histórico):* embaixo da aba "Revisão", o
   quadro "Ajuste à sua memória" diz se a agenda usa os pesos padrão ou os ajustados e,
   com 64 respostas a cartões já vistos (o piso da própria biblioteca), "Ajustar à minha
   memória" treina o FSRS-7 nas respostas (`compute_parameters_from_card_prefixes`,
   semente fixa) com o cofre livre e guarda os pesos em `r:params`, na mesma lista. Todos
   os aparelhos agendam com eles; de duas listas vale o ajuste mais novo; "Voltar ao
   padrão" os tira, e um ajuste que ainda rodava é descartado. O ajuste lê as respostas
   mais recentes primeiro e deixa de fora os cartões cujo PDF foi removido. Os pesos que
   chegam pela sincronização são conferidos antes de valer.
   Não fizemos a limpeza automática dos cartões de destaques apagados por outra pessoa: a
   sincronização pode trazer o cartão antes do destaque, e a limpeza apagaria um cartão
   válido.

### Entregas, em PRs separados

1. Leitor de PDF e destaques que viram notas (feito na v0.9.87).
2. Matriz de extração, com exportação: 2a, a matriz à mão (feita na v0.9.86); 2b, o
   preenchimento pelo modelo local, conferido na página (feito na v0.9.88).
3. Triagem e diagrama PRISMA 2020: 3a, a triagem de um revisor, com o diagrama (feita na
   v0.9.89); 3b, dois revisores às cegas, concordância e resolução (feita na v0.9.90).
4. Revisão espaçada: 4a, cartões e agenda com os pesos padrão (feita na v0.9.91); 4b,
   os pesos ajustados ao histórico da pessoa (feita na v0.9.92).

**Pronto quando:** um destaque reabre o PDF na página certa em outro aparelho, depois
de sincronizar; cada célula da matriz preenchida pelo modelo mostra um trecho que
existe na página citada; uma triagem de exemplo gera o diagrama PRISMA com contagens
que fecham (identificados menos duplicados menos excluídos é igual a incluídos); e a
triagem às cegas de dois revisores mostra as divergências só depois que os dois
terminam.

**Custo estimado:** médio a grande. A triagem com dois revisores depende do
compartilhamento cifrado e da auditoria da fase 10.

### Riscos

- **Preenchimento pela IA:** uma célula errada contamina a revisão. A regra da fase 9
  vale aqui: cada valor mostra a fonte, o app confere o trecho, e o que não confere
  fica vazio.
- **Leitor de PDF:** é a peça que abre arquivos de terceiros, o ponto que a fase 14
  trata como o mais exposto. Por isso o leitor só abre PDFs de outras pessoas depois do
  isolamento daquela fase, em cada sistema.
- **Cegamento:** o servidor não lê as decisões (estão cifradas), mas o app precisa
  esconder de cada revisor as decisões do outro até o fim, sem depender do servidor.

## Fase 17 · Escrita de tese e artigo

**Objetivo:** escrever a dissertação, a tese ou o artigo dentro do Quark Notes, com a
estrutura que a ABNT pede para trabalhos acadêmicos e com a revisão do orientador, e
entregar em DOCX e em PDF.

> **Analogia.** É o canteiro de montagem: as peças conferidas (fase 15) e separadas na
> bancada (fase 16) viram a obra, capítulo por capítulo, com o mestre de obras (o
> orientador) passando pelo canteiro e deixando os recados na própria parede.

### O que entra

1. **Modo tese ABNT.** Capa, folha de rosto, ficha catalográfica (com os dados que a
   biblioteca da instituição fornece), resumo e abstract, sumário, listas de figuras,
   tabelas e siglas, numeração cruzada de figuras, tabelas e equações, e as margens,
   fontes e espaçamentos da NBR 14724. A saída em PDF usa o compositor Typst (decidido
   em 13/12/2026: o Quarkdown não pagina no formato da norma); a saída em DOCX permite entregar a quem pede Word, e a forma de gerá-la (biblioteca nova ou
   formato escrito pelo próprio app) é decidida no PR, com aprovação se for
   dependência nova.
2. **Manuscrito em capítulos.** Uma árvore de seções, cada uma numa nota, montada como
   um documento só na exportação; meta de palavras por capítulo e no total; e fotos de
   cada versão (antes da qualificação, depois da revisão), com a comparação entre duas
   fotos.
3. **Revisão orientador–orientando.** Comentários presos a um trecho e controle de
   alterações (sugerir, aceitar, recusar) numa nota compartilhada, pelo servidor de
   sincronização, com a mesma cifra ponta a ponta das notas. O orientador vê e comenta
   só os capítulos compartilhados com ele.

### Entregas, em PRs separados

1. Manuscrito em capítulos e fotos de versão.
   *Feito na v0.9.93 (1a, capítulos):* tipo de nota novo `manuscript` (protocolo 22),
   guardado campo a campo no mapa de elementos: título, meta do todo e, por seção, a
   nota de texto que ela é, a posição, o nível (capítulo, seção, subseção) e a meta. O
   texto fica nas notas dos capítulos, com o editor e o histórico de sempre; o manuscrito
   lê de cada uma o título e as palavras (fora dos blocos de código e de fórmula) e diz
   quando ela foi para a lixeira ou sumiu. "Novo capítulo" cria a nota na pasta do
   manuscrito e a liga numa operação só (a nota vai para a lixeira se a ligação falhar);
   "Incluir notas" traz as notas de texto já escritas. "Exportar .md" junta as seções
   legíveis em ordem, descendo os títulos ao nível de cada seção, e diz quantas ficaram
   de fora. *Feito na v0.9.94 (1b, fotos de versão):* "Guardar versão" guarda no próprio
   manuscrito (chaves `v:<id>:*`, sem mudar o protocolo) uma cópia datada do texto
   montado, com nome; até 50 versões, 2 MB cada e 6 MB no todo, o manuscrito com histórico abaixo de 7 MB para sincronizar inteiro. "Comparar" casa os
   parágrafos pelo conteúdo e, dentro de um parágrafo reescrito, marca palavra por
   palavra (Myers com limite de trabalho); os trechos sem mudança ficam recolhidos.
   Renomear, exportar como .md e apagar (o histórico da nota neste aparelho é limpo, com
   nova tentativa se falhar, e o do servidor, num manuscrito nosso, quando a sincronização
   permitir; um histórico limpo grande demais para o servidor espera uma limpeza que caiba).
2. Modo tese ABNT com saída em PDF.
   *Feito na v0.9.95:* o PDF é composto pelo Typst 0.15.1 (Apache-2.0, aprovado em
   13/12/2026), dentro do processo trancado do leitor, sem arquivos nem rede. O
   manuscrito guarda os dados da tese (chaves `t:<campo>`: tipo, autor, instituição,
   orientador, banca, palavras-chave, ficha e o resto da capa e da folha de rosto) e a
   parte de cada seção (`s:<id>:part`: errata, dedicatória, agradecimentos, epígrafe,
   resumo, abstract, siglas, símbolos, texto, glossário, apêndice, anexo), sem mudar o
   protocolo 22. O modelo ABNT, escrito para o app (`crates/qn-tese`), monta capa, folha
   de rosto, ficha, folha de aprovação, os pré-textuais na ordem da NBR 14724, listas de
   ilustrações e de tabelas, sumário, texto, referências (as do `qn-cite`, numa só
   passada com as marcas no texto), glossário, apêndices e anexos com letras; margens
   3/2 cm, 12 pt, 1,5 de entrelinha, números de página no alto à direita a partir da
   parte textual. A fonte é Arial ou Times New Roman (ou as Liberation), procurada pelo
   nome do arquivo nas pastas de fontes do sistema; sem elas, a Libertinus Serif que vai
   no app. As fórmulas LaTeX viram matemática do Typst por um conversor próprio. Ficam
   para depois: as imagens (o PDF diz onde estavam e o aviso conta quantas), as
   referências cruzadas a figuras, tabelas e equações, e os modelos de instituição.
3. Saída em DOCX.
   *Feito na v0.9.96:* escrita pelo próprio app, sem dependência nova (`crates/qn-ooxml`
   junta o zip e o escape de XML que a planilha já usava; `crates/qn-tese/src/docx.rs`
   escreve o documento). As mesmas partes e a mesma ordem do PDF, tiradas do mesmo passo
   (`abnt::prepare` e `abnt::pieces`); as regras viram estilos e seções de página, e quem
   abre o arquivo pagina. Números de títulos, legendas (campo `SEQ`) e referências
   cruzadas são escritos pelo app; sumário e listas são campos `TOC` atualizados ao abrir.
   Ficam para depois: as imagens (como no PDF) e as fórmulas em OMML (hoje vão como texto
   LaTeX, contadas no aviso).
4. Comentários e controle de alterações.
   *4a feito na v0.9.97:* comentários presos a trechos de uma nota de texto
   (`crates/qn-core/src/comments.rs`), guardados no mapa de elementos da própria nota,
   um valor por campo, e por isso cifrados e sincronizados como o texto: o servidor não
   vê nem o comentário nem o nome de quem comenta. Cada conversa prende o trecho por dois
   ids de caractere (`doc::Anchor`) e é posta no texto na versão que o editor mostra
   (`doc::anchored_at`); trecho apagado mantém a conversa com o que ele dizia. Respostas,
   edição e remoção pelo autor, resolver e reabrir, um nome por nota. Painel e grifos no
   editor de texto (`apps/desktop/src/comments/`).
   *4b feito na v0.9.98:* sugestões de alteração no mesmo painel
   (`crates/qn-core/src/suggestions.rs`), guardadas no mesmo mapa e cifradas do mesmo
   jeito. Aceitar troca o trecho e grava o registro do aceite num só commit
   (`NoteDoc::replace_stretch`), e só se o trecho ainda diz o que foi sugerido; quando dois
   aparelhos aceitam ao mesmo tempo, a leitura fica com a cópia do aparelho de menor número
   e apaga as outras (`drop_double_accepts`, chamado por `read_note` num aparelho que pode
   editar a nota), então o texto converge igual em todos depois que um desses aparelhos lê
   a nota e sincroniza; antes disso, quem só lê pode ver as duas cópias. Um
   aceite vence uma recusa simultânea. Com isso, as quatro entregas da fase 17 estão
   feitas; falta só conferir o campo de sumário do DOCX num Word de verdade.

**Pronto quando:** uma tese de exemplo sai em PDF com todos os elementos pré-textuais na
ordem da NBR 14724, sumário e listas com as páginas certas e referências cruzadas que
apontam para o lugar certo; o mesmo texto abre no Word e no LibreOffice com títulos,
legendas e notas preservados; e um comentário e uma alteração sugerida pelo orientador,
noutro aparelho, chegam ao orientando e são aceitos sem que o servidor veja o texto.

**Custo estimado:** grande. A paginação ABNT e o DOCX são os pedaços mais trabalhosos.

### Riscos

- **Regras de cada programa:** muitos programas de pós-graduação têm o próprio modelo
  sobre a ABNT. O modo tese aceita ajustes (margens, fonte, ordem dos elementos)
  guardados como um modelo da instituição.
- **Controle de alterações cifrado:** sugestões concorrentes de duas pessoas precisam
  convergir sem perda, como o resto das notas no Loro; os testes de sincronização da
  fase 10 cobrem isso antes de liberar.
- **Fontes no PDF:** a fonte de texto que vem com o Typst (New Computer Modern) é
  GPL-3.0 com exceção só para programas de licença compatível; o app leva apenas
  fontes de licença permissiva (Libertinus, New Computer Modern Math, DejaVu Sans Mono,
  2,8 MB) e o texto das licenças vai junto do instalador.
- **DOCX fiel:** o Word interpreta estilos de um jeito próprio; a conferência é feita
  abrindo o arquivo de verdade, não só lendo o XML.

## Fase 18 · Backlinks e grafo

**Objetivo:** ligar as notas entre si e mostrar essas ligações, para que o Quark Notes
sirva também para organizar conhecimento, como o Logseq e o Heptabase, sem que o
índice de ligações saia do cofre.

> **Analogia.** Hoje cada nota é uma ficha solta numa gaveta. Os links são as setas que
> você desenha de uma ficha para outra; os backlinks são o verso da ficha, onde aparece
> sozinho quem aponta para ela; e o grafo é a parede de investigação, com as fichas
> presas e os barbantes entre elas, que mostra de longe o que se agrupa e o que ficou
> isolado.

### Inspirações e o que dá para aproveitar de cada uma

| Projeto | Licença | O que inspira | Como usar |
|---|---|---|---|
| [Logseq](https://github.com/logseq/logseq) | AGPL-3.0 | Link `[[nota]]` que cria a nota se ela não existe, painel de referências de volta e de menções sem link no pé da página, grafo da página e grafo geral | Só as ideias; nada de código |
| [Heptabase](https://heptabase.com) | proprietário | Quadros onde as notas são cartões, a mesma nota em vários quadros, setas entre cartões com rótulo, mapa dos quadros | Só as ideias |

### O que entra

1. **Links entre notas.** Digitar `[[` abre a busca de notas (a mesma da fase 2) e
   insere o link. O link guarda o **id** da nota, não o título: renomear não quebra
   nada, e o texto mostra sempre o título atual. `[[Título que não existe]]` oferece
   criar a nota. Funciona em notas de texto, no Quarkdown e nos cartões do quadro.
   Link para um título dentro da nota (`[[nota#seção]]`) entra se o Quarkdown expuser
   as âncoras sem esforço; senão, fica para depois.
2. **Referências de volta (backlinks).** No pé de cada nota, a lista de quem aponta
   para ela, com o parágrafo em volta de cada link, e a lista de **menções sem link**
   (notas que citam o título sem `[[ ]]`), com um botão para virar link.
3. **Índice local e cifrado.** As ligações vêm de duas fontes: o texto de cada nota
   (o CRDT do Loro) e as setas entre cartões de nota nos quadros (o documento de cada
   quadro, item 5). As duas são gravadas na mesma tabela dentro do SQLCipher, com a
   origem de cada ligação (texto ou quadro), e refeitas só no aparelho: a ligação de
   uma nota quando a nota muda, a de um quadro quando o quadro muda, e tudo de novo
   quando o índice é reconstruído. O servidor de sincronização continua vendo só blocos cifrados: ele não
   sabe quem aponta para quem. Numa nota compartilhada, o link para uma nota que a
   outra pessoa não tem aparece como "nota que você não tem", sem título.
4. **Grafo da nota e grafo geral.** O da nota mostra os vizinhos até dois passos; o
   geral, o cofre inteiro, com filtros por pasta, etiqueta (fase 11), tipo de nota e
   data, cores por pasta e o tamanho do ponto pelo número de ligações. Clicar abre a
   nota. O desenho usa o motor do quadro que o app já tem (`qn-canvas`) ou uma
   biblioteca de grafo, escolhida no PR, com aprovação se for dependência nova.
5. **Quadro de cartões, como no Heptabase.** Arrastar notas para um quadro do app vira
   cartão que mostra a nota de verdade (editar no cartão edita a nota); a mesma nota em
   vários quadros; setas entre cartões, com rótulo, que também contam como ligação nos
   backlinks e no grafo.
6. **Sugestões por sentido:** "notas parecidas que ainda não estão ligadas",
   calculadas pelos embeddings locais que a busca semântica (fase 2) já mantém, como
   sugestão que você aceita.

### Entregas, em PRs separados

1. Links `[[ ]]` por id, com renomear seguro, e o índice local cifrado.
   *Feito na v0.9.99:* o link é `[[qn:<id>]]`, só o id, sem rótulo, para que uma nota
   compartilhada não leve os títulos das notas que quem recebe não tem; o editor e a
   visualização mostram o título atual (ou "nota que você não tem"), e as exportações do
   manuscrito trocam o link pelo título. `crates/qn-core/src/links.rs` indexa as ligações
   na tabela `note_links` do SQLCipher (migração 14) toda vez que `summarize` roda, então
   edição local e remota caem no mesmo caminho; as notas antigas entram uma vez, ao abrir
   o cofre. Digitar `[[` busca pela busca do cofre e oferece criar a nota que falta, na
   pasta da nota de origem (`apps/desktop/src/editor/noteLinks.ts`). Medido: 50
   referências num cofre de 10.000 notas respondem em menos de 100 ms. O teste de nada em
   claro procura também um título de nota ligada e o próprio `[[qn:`. Os links dos
   cartões do quadro já entram no índice (pelo texto do quadro); mostrar o título no
   cartão fica para a entrega 4. Link para uma seção (`[[nota#seção]]`) fica para depois.
2. Painel de referências de volta e de menções sem link.
   *Feito na v0.10.0:* no pé de cada nota de texto, "Referências a esta nota" lista as
   notas com link (com até três trechos em volta de cada link) e as menções sem link,
   com o botão "Virar link" (`crates/qn-core/src/backlinks.rs`,
   `apps/desktop/src/components/NoteBacklinks.tsx`). As menções vêm da busca de frase do
   FTS5 e são conferidas palavra por palavra, só em prosa. Medido no cofre de 10.000
   notas: 50 links em 17 ms e 50 menções em 26 ms. O teste revelou que gravar uma nota
   varria o índice de palavras inteiro; a migração 15 liga cada nota à sua linha
   (`notes_fts_rows`) e o custo deixou de crescer com o cofre.
3. Grafo da nota e grafo geral, com filtros.
   *Feito na v0.10.1:* a aba "Grafo" da barra lateral mostra o cofre inteiro, com filtros
   por pasta (com as subpastas), tipo e data da última edição; no pé de cada nota de
   texto, "Grafo desta nota" mostra as notas a um ou dois passos. Sem biblioteca nova: as
   posições são calculadas no Rust (`crates/qn-core/src/graph.rs` e `graph/layout.rs`,
   forças de Fruchterman–Reingold com a árvore de Barnes–Hut, sempre o mesmo desenho para
   o mesmo cofre), fora do cadeado do cofre, e a tela só desenha num `<canvas>` e move a
   câmera (`apps/desktop/src/graph/`). Medido com o núcleo otimizado: 10.000 notas e
   30.000 ligações em 0,7 s; ler esse cofre leva menos de 1 s no teste. Acima de 20.000
   notas, o grafo geral mostra as mais ligadas e diz quantas ficaram de fora. Nada do
   grafo é gravado, então o teste de texto em claro não muda. O filtro por etiqueta
   espera as etiquetas (fase 11, item 3).
4. Quadro de cartões com notas vivas e setas que contam como ligação.
   *Feito na v0.10.2 (4a, os cartões):* arrastar uma nota da lista para o quadro, ou marcar
   até 50 em "Adicionar notas", põe um cartão por nota. O cartão é um retângulo com
   `customData.qnNote` (`crates/qn-canvas/src/card.rs`), sem tipo novo de elemento, então
   um aparelho antigo vê uma caixa e nada se perde. O próprio quadro escreve dentro da
   caixa, na ordem do desenho, o título e as primeiras linhas da nota como ela está agora
   (`card_text_cmds`); a tela só lê a nota e entrega o texto traduzido
   (`apps/desktop/src/canvas/NoteCards.tsx`), que também lista os cartões para o leitor de
   tela. Duplo clique ou Enter abre uma nota de texto ao lado do quadro, no editor de
   sempre (`CardPanel.tsx`), e cada gravação atualiza o cartão na hora. O índice do quadro (`BoardIndex` em `workspace.rs`) liga o quadro a
   cada nota presa, então ele aparece nas referências e no grafo dela.
   *Feito na v0.10.3 (4b, as setas):* a ponta de uma seta solta sobre um cartão fica presa
   a ele (`startBinding` e `endBinding`, as chaves do Excalidraw, em
   `crates/qn-canvas/src/bind.rs`) e acompanha o cartão quando ele se move, gira ou muda de
   tamanho, sempre na borda virada para o outro lado. Uma seta presa a cartões de duas
   notas diferentes liga as notas no sentido das cabeças: o índice do quadro guarda essas
   ligações na tabela `board_links` (migração 16), que as referências (a linha "Seta no
   quadro", que abre o quadro) e o grafo leem junto com os links do texto; a lixeira e o
   apagar do quadro valem para elas. *Fica para depois (4c):* um rótulo na seta que diga o
   tipo da ligação ("apoia", "contradiz"), como no Heptabase.
5. Sugestões de ligação pela busca semântica.
   *Feito na v0.10.4:* no pé de cada nota de texto, "Notas parecidas, ainda sem link" lista
   até cinco notas lidas pela busca por sentido que ainda não têm ligação com esta em
   nenhum sentido, nem por seta (`crates/qn-core/src/related.rs`). Em duas etapas, para não
   segurar o cofre: o assunto de cada nota (a média dos seus trechos) é comparado com o
   desta, e num cofre com 20 candidatas ou mais só seguem as que passam da média mais dois
   desvios padrão (até 50), para que uma nota que se parece um pouco com tudo não apareça
   sempre; essas são comparadas trecho a trecho, e entra a que tiver um par acima do piso
   do modelo. A lista só é calculada com o painel aberto. Medido: 0,1 s num cofre de
   10.000 notas, no build de teste sem otimização. "Ligar" põe `[[qn:id]]` no cursor
   pelo editor (entra no índice como qualquer link); "Dispensar" grava a recusa na tabela
   local `link_dismissals` (migração 17), que não vai pela sincronização. O piso do e5
   (0,8) é uma estimativa a conferir com cofres reais. A revisão achou e corrigiu o painel
   de referências repetido desde a v0.10.1 (duas `key` iguais no `DocEditor`).
   **A fase 18 está completa**, com a entrega 4c (rótulo na seta) no backlog.

**Pronto quando:** renomear uma nota mantém todos os links que apontam para ela; o
painel de backlinks de uma nota com 50 referências abre em menos de 100 ms num cofre de
10.000 notas (medido, não estimado); o grafo geral desse cofre abre e se move sem
travar; o teste da fase 10 que procura texto em claro no tráfego e no servidor continua
sem achar títulos nem ligações; e uma nota compartilhada não revela, a quem a recebe,
os títulos das notas que ele não tem.

**Custo estimado:** médio. O índice e os backlinks são o miolo; o grafo grande e o
quadro de cartões são os pedaços mais trabalhosos.

### Riscos

- **Desempenho do grafo:** um cofre grande pede um desenho em WebGL ou no canvas, com
  o cálculo de posição fora da linha da interface. O teste de 10.000 notas decide.
- **Links em notas compartilhadas:** um link carrega o id de outra nota. O id não diz
  nada do conteúdo, mas o título mostrado vem só do cofre de quem lê.
- **Licença:** o Logseq é AGPL-3.0; dele vêm só ideias.

## Fase 19 · Publicação na web (avaliação)

**Objetivo:** decidir como mostrar uma nota a quem não usa o app, sem enfraquecer a
promessa de que o servidor de sincronização não lê nada. Esta fase começa por uma
avaliação escrita; a construção vem depois dela, e a parte hospedada só na versão em
nuvem paga.

> **Analogia.** Publicar é tirar uma página do cofre e colar na vitrine da loja. A
> vitrine fica do lado de fora, na rua, de propósito: o que está nela qualquer um lê. Por
> isso a vitrine não pode ser o mesmo cofre com a porta aberta; é outro móvel, noutro
> lugar, e só recebe a cópia que você escolheu pôr ali.

### O ponto de partida

Uma nota publicada deixa de ser cifrada ponta a ponta para quem tem o link, por
escolha sua. Daí saem três regras:

- **Outro serviço, outro domínio.** A publicação mora num serviço separado do servidor
  de sincronização, com banco e domínio próprios. O Sync continua sem ver texto em
  claro, e uma falha na vitrine não abre o cofre.
- **A página é montada no aparelho.** O app gera o HTML com o motor Quarkdown e envia
  só a página pronta. O serviço de publicação não recebe a chave nem o resto do cofre.
- **Publicar é um ato explícito, por nota**, com aviso claro na primeira vez, e
  despublicar apaga a cópia publicada.

### As opções avaliadas

1. **Exportar o site (gratuito, no aparelho).** O app gera uma pasta com HTML, CSS e
   imagens de uma nota ou de uma pasta inteira, com os links da fase 18 virando links
   entre páginas. Você hospeda onde quiser (GitHub Pages, Cloudflare Pages, a VPS da
   fase 0). Não depende de nuvem nem de cobrança, e pode sair antes da versão paga.
2. **Publicar por link (versão em nuvem paga).** Um clique envia a página pronta e
   devolve um endereço do tipo `pub.<domínio>/<código>`. Inclui:
   - **despublicar** e **validade** (o link morre numa data);
   - **página com senha cifrada no próprio navegador:** a página vai cifrada e a chave
     viaja depois do `#` do endereço, parte que o navegador nunca envia ao servidor
     (é o que o Notesnook faz nas suas páginas publicadas com senha). Isso protege
     contra vazamento ou cópia do que o serviço guarda, mas tem um limite honesto: no
     navegador, quem abre a página roda o script de abrir que o próprio serviço
     entrega, e um serviço alterado (por um invasor ou por ordem de terceiros) poderia
     trocar esse script para ler a chave e mandá-la de volta. A garantia completa só
     existe abrindo a página por um cliente que o serviço não controla: o próprio Quark
     Notes, que abre o link com o seu código já instalado. No navegador, o script é
     fixo e o resumo (hash) dele fica publicado no repositório. A integridade de
     subrecurso (SRI) protege só contra a CDN: o resumo conferido pelo navegador vem no
     HTML, que o próprio serviço entrega, então um serviço comprometido troca os dois
     juntos. Detectar a troca exige uma comparação independente: um monitor fora do
     serviço baixa o script servido e confere com o resumo do repositório, e o app
     mostra esse resumo para quem quiser conferir. Mesmo assim, é detectar depois, não
     impedir;
   - **fora dos buscadores** por padrão (`noindex`), com opção de indexar;
   - **domínio próprio** numa etapa posterior, com certificado automático.
3. **Site do cofre (depois).** Uma pasta inteira como site com menu e busca, como um
   pequeno "Obsidian Publish". Fica para depois de medir o uso da opção 2.

### O que precisaríamos para a versão paga

- **O serviço:** um processo em Rust (axum, como o Sync), atrás do mesmo Dokploy, com
  armazenamento de objetos para as páginas e uma CDN na frente.
- **Segurança da vitrine:** conteúdo de usuário servido num domínio só para isso;
  política de conteúdo rígida (sem scripts, a não ser o de abrir a página com senha,
  servido pelo próprio serviço); HTML limpo antes de publicar; anexos passando pela
  defesa da fase 14 (sem executáveis, tipos conferidos, tamanho limitado).
- **Abuso e lei:** canal de denúncia, retirada de conteúdo ilegal e o registro mínimo
  que a lei pede (Marco Civil da Internet e LGPD), avaliados com orientação jurídica
  antes de abrir; limites por conta para impedir que a vitrine vire depósito de spam.
- **Cobrança:** a conta da nuvem ligada a um plano, por um meio de pagamento brasileiro
  e um internacional, escolhidos na fase de cobrança; o plano diz quantas páginas e
  quanto espaço cabem. O pagamento fica separado do conteúdo: o serviço de cobrança
  não vê nota nenhuma.
- **Custo:** armazenamento e tráfego de páginas pequenas custam pouco; o que pesa é
  imagem e anexo, por isso entram no limite do plano. O número vai na avaliação, medido
  na VPS da fase 0, e não estimado aqui.

### Entregas

1. **A avaliação escrita** (`docs/PUBLICACAO-NA-WEB.md`): as três opções, a ameaça de
   cada uma no modelo de ameaças da fase 10, o custo medido e a recomendação.
   *Escrita em 15/12/2026*, em [PUBLICACAO-NA-WEB.md](PUBLICACAO-NA-WEB.md), com as
   linhas novas em [MODELO-DE-AMEACAS.md](MODELO-DE-AMEACAS.md#publicação-na-web-fase-19).
   A recomendação é fazer a opção 1 agora e deixar a 2 para a nuvem paga. O custo é
   medido em três etapas, conforme as peças passam a existir: o tamanho das páginas
   depois da entrega 2, armazenamento e tráfego na VPS da fase 0, e o processo do serviço
   num protótipo antes da entrega 3, que só começa com esses números.
2. **Exportar o site**, gratuito, no aparelho.
   *Feito na v0.10.5 (parte 2a):* no menu de uma pasta, "Exportar como site…" lista as
   notas de texto dela, nenhuma marcada, com o aviso de que a cópia sai sem cifra e de
   que apagar a pasta não tira do ar uma cópia hospedada. As marcadas viram uma pasta
   nova em Downloads (`site-quark-notes`), com `index.html`, `estilo.css` e uma página
   por nota. Só o texto da nota sai (`Workspace::site_sources`); um link para outra nota
   exportada vira link para a página dela, e um link para qualquer outra nota vira "uma
   nota não publicada", sem id nem título. A janela limpa o HTML duas vezes (DOMPurify),
   escreve a matemática em MathML, troca imagens pela descrição e põe em cada página uma
   política de conteúdo sem scripts, formulários nem conexões; o Rust recusa nome de
   arquivo fora do padrão e qualquer `<script`. Teste das frases plantadas em pasta,
   comentário, sugestão, versão antiga, anexo e nota privada ligada
   (`crates/qn-core/tests/site.rs`). **Parte 2b**, quando o cofre aceitar imagens: copiar
   imagens e os desenhos (Mermaid, quadro) como arquivos da pasta, com a lista fechada
   de tipos e a limpeza de metadados JPEG/PNG do `qn_leitor`. A etapa 1 do custo (tamanho
   das páginas) se mede agora com um conjunto de notas de verdade; as com imagens, na 2b.
3. **Publicar por link**, na versão em nuvem paga, só depois das fases 0 e 14, da
   cobrança e da medição do protótipo do serviço na VPS (a última etapa do custo).

**Pronto quando (avaliação):** o documento está no repositório com a recomendação e o
método de medição do custo, e as linhas novas do modelo de ameaças (vitrine, página com
senha, abuso) estão escritas. Os números do custo entram no documento em três etapas
(depois da entrega 2; com a entrega 2 pronta e a VPS da fase 0 de pé, o que vier por
último; e antes da entrega 3), porque nenhuma das peças a medir
existia quando a avaliação foi escrita. **Pronto quando (construção):** um site exportado abre sem
internet com os links entre notas funcionando; uma página publicada com senha não pode
ser lida a partir do que o servidor guarda (teste igual ao da fase 10), abre no Quark
Notes sem usar código vindo do serviço, e o aviso diz que no navegador ela depende de o
serviço entregar o script certo; despublicar
apaga a página do armazenamento e da CDN; e o teste que procura texto em claro no
Sync continua sem achar nada de uma nota publicada.

**Custo estimado:** a avaliação e o exportar são pequenos; o publicar por link é
médio, e a parte de abuso e cobrança é a mais demorada.

### Riscos

- **Promessa de privacidade:** a frase "o servidor não lê suas notas" continua
  verdadeira para o Sync, mas precisa de uma exceção clara para o que você publica.
  O aviso na primeira publicação e a página de segurança dizem isso com todas as letras.
- **Página com senha no navegador:** o serviço entrega o script que abre a página, então
  um serviço comprometido pode ler a chave de quem a abre no navegador. O documento de
  avaliação trata disso como limite declarado, e não como garantia; quem precisa da
  garantia completa abre pelo app.
- **Responsabilidade pelo conteúdo:** hospedar páginas públicas traz obrigações que um
  cofre cifrado não tem. Por isso a avaliação vem antes do código.

## Fase 20 · IA local multimodal, reuniões e conformidade

**Objetivo:** trocar o modelo padrão por um que vê e ouve, deixar a busca por sentido
entender imagem e áudio além de texto, gravar e resumir reuniões sem que nada saia do
aparelho e preparar o código para as exigências de HIPAA, ISO 27001, SOC 2 Type II e
GDPR (e LGPD) antes do deploy. Entrou em 14/12/2026, a pedido do autor, depois da fase
19 e antes do deploy.

> **Analogia.** Até aqui o bibliotecário só lia. Nesta fase ele ganha olhos e ouvidos:
> passa a reconhecer uma figura e um trecho de áudio e a fichá-los na mesma estante do
> texto, e ganha uma sala de reunião com uma secretária que anota quem disse o quê. A
> sala tem regras de hospital: a porta avisa que está gravando, o caderno fica no
> cofre, cada consulta ao caderno fica registrada e, quando o dono pede, tudo é
> destruído de verdade. As regras ficam prontas no código, mas quem carimba o diploma
> de "hospital certificado" é um auditor de fora, não o próprio prédio.

### O ponto de partida

- **Hoje:** busca híbrida com FTS5 e vetores do `multilingual-e5-small` (384
  dimensões, só texto, no candle); perguntas às notas com Qwen3 1.7B, 4B ou 8B pelo
  `llama-server`; o Whisper dita e transcreve arquivos, e o áudio é apagado assim que
  vira texto.
- **Os modelos novos** (conferidos no Hugging Face em 14/12/2026, todos com licença
  Apache-2.0, sem termos de acesso e publicados há mais de duas semanas):
  - **Gemma 4 E4B** (`google/gemma-4-E4B-it`; GGUF oficial em
    `ggml-org/gemma-4-E4B-it-GGUF`): lê texto, imagem e áudio. O arquivo Q4_0 tem
    4,6 GB, mais 0,56 GB do projetor multimodal (Q8_0) e 60 MB de um modelo de rascunho
    para acelerar a geração.
  - **Gemma 4 E2B** (`google/gemma-4-E2B-it`): a opção leve, com 2,8 GB no Q4_0.
  - **EmbeddingGemma 2** (`google/embeddinggemma-2`; GGUF em
    `ggml-org/embeddinggemma-2-GGUF`): 768 dimensões, que podem ser cortadas para 512,
    256 ou 128 sem treinar de novo; texto, imagem, áudio e vídeo. O modelo de texto tem
    310 MB (Q8_0) e o projetor das outras modalidades, 555 MB.
- **O MedGemma ficou de fora**, a pedido do autor: a licença HAI-DEF não é aberta e
  traria termos próprios para o app inteiro.

### Créditos e inspiração

A parte de reuniões se inspira no [Meetily](https://github.com/Zackriya-Solutions/meetily),
da Zackriya Solutions (licença MIT), um gravador de reuniões local feito com Tauri e
Rust; o atalho global de ditado se inspira no
[OpenWhispr](https://github.com/OpenWhispr/openwhispr) (licença MIT). Usamos as ideias,
não o código: o desenho é nosso, sobre o `qn-voice` e o cofre que já existem. O crédito
aos dois entra no README e na página de créditos quando a primeira entrega desta fase
for publicada, e fica registrado aqui desde já.

### Entregas

1. **Modelo padrão Gemma 4, trocável.** O catálogo do `qn-ask` ganha o Gemma 4 E4B
   como padrão e o E2B como leve; o Qwen3 continua como opção, e a escolha fica na
   janela da IA, como hoje. Antes de virar padrão, uma medição no mesmo conjunto de
   perguntas em português com citações compara o E4B com o Qwen3-4B: acerto das
   citações, tokens por segundo em CPU e GPU e memória usada. Se o E4B não ganhar em
   qualidade sem perder demais em velocidade numa máquina de 16 GB, o padrão continua o
   Qwen3-4B e o E4B fica como opção, com o número publicado. Download com revisão fixa
   e SHA-256, como os outros modelos.
   *Parte 1a, a medição (15/12/2026):* o workflow `medicao`
   (`.github/workflows/medicao.yml`) roda, lado a lado, o Qwen3-4B, o Gemma 4 E4B e o
   Gemma 4 E2B no mesmo executor do GitHub (4 núcleos e 16 GB, a "máquina de 16 GB"
   acima): as 50 perguntas da avaliação sem rede, o tempo médio por pergunta e, com
   `scripts/medir-modelo.sh`, o tempo de carga, a velocidade de leitura e de escrita
   (128 tokens, mediana de três rodadas, com as mesmas opções que o app dá ao
   servidor) e o pico de memória do servidor. Imprime também o commit, a data e o
   SHA-256 de cada arquivo, de onde sai o que for fixado no `model.rs`. Ele mede e não
   barra: a barra de 80% continua no job `perguntas`. A GPU não dá para medir no CI
   (os executores não têm); esse número vem de uma máquina do autor. **Parte 1b:** com
   os números na mão, entram no catálogo o E4B e o E2B, com revisão e SHA-256 fixos, e o
   padrão segue a regra acima, com a tabela publicada aqui.
   *Feito na v0.10.7 (parte 1b, 15/12/2026):* a medição rodou de novo depois da
   v0.10.6, que corrigiu a busca por palavras das perguntas (as perguntas 6 e 7 erravam
   nos três modelos por causa dela). No executor do GitHub (4 núcleos, 16 GB, só CPU),
   50 perguntas sem rede. "Acerto" aqui é o que o job `perguntas` confere: citar a
   nota esperada ou, nas perguntas cuja resposta não está nas notas, dizer que não achou.
   O texto da resposta não é corrigido.

   | Modelo | Acertos | Média por pergunta | Carga | Leitura | Escrita | Memória do servidor |
   |---|---|---|---|---|---|---|
   | Gemma 4 E4B (Q4_0, 4,6 GB) | 50 de 50 | 16,0 s | 4 s | 37,9 tok/s | 8,6 tok/s | 6,79 GiB |
   | Qwen3-4B (Q4_K_M, 2,5 GB) | 49 de 50 | 19,5 s | 4 s | 30,7 tok/s | 5,2 tok/s | 5,23 GiB |
   | Gemma 4 E2B (Q4_0, 2,8 GB) | 50 de 50 | 6,0 s | 2 s | 134,3 tok/s | 12,7 tok/s | 3,90 GiB |

   O E4B não perdeu em qualidade e foi mais rápido que o Qwen3-4B; pela regra acima,
   virou o padrão para 16 GB. O E2B acertou tanto quanto e foi três vezes mais rápido
   que o Qwen3-4B com menos memória, e por isso passou a ser a sugestão para 8 GB. O
   Qwen3-4B e o Qwen3-8B continuam no catálogo, escolhidos à mão; quem já usa um deles
   continua com ele. A sugestão sai de uma lista à parte (`SUGGESTED` em
   `crates/qn-ask/src/model.rs`): Qwen3 1.7B abaixo de 8 GB, E2B de 8 a 16 GB, E4B de
   16 GB em diante. Os limites toleram um oitavo a menos (`LlmModel::fits`), porque o
   sistema mostra menos memória que a vendida: o E2B vale a partir de 7 GiB à vista e o
   E4B a partir de 14 GiB. Com 50 perguntas a diferença de qualidade é de uma resposta só; o
   que pesou foi não perder em nenhum número. A GPU fica para uma máquina do autor.
2. **EmbeddingGemma 2 para texto.** O modelo de busca passa a ser escolhido entre
   `multilingual-e5-small` (leve, o atual) e EmbeddingGemma 2 (padrão quando a máquina
   aguenta). Trocar de modelo reindexa em segundo plano: o índice já guarda qual modelo
   leu cada nota, e uma nota lida por outro modelo conta como pendente. O primeiro
   passo é um teste de caminho: rodar o EmbeddingGemma 2 no `llama-server` em modo de
   embeddings (o sidecar que já existe) ou no candle, com o mesmo resultado numa bateria
   de frases conhecidas. Sem `unsafe` no nosso código, como hoje.
   *Parte 2a, o teste de caminho (15/12/2026):* o caminho testado é o `llama-server`
   que o app já leva para o Gemma 4, em modo de embeddings, com o arquivo Q8_0 do
   `ggml-org/embeddinggemma-2-GGUF` (Apache 2.0, cerca de 310 MB). O candle 0.11.1 não
   tem essa arquitetura, e o `llama-server` evita uma dependência nova. O job
   `embeddings` do workflow `medicao` roda `scripts/medir-embeddings.py` sem rede e
   barra o caminho se um destes falhar: vetores de 768 dimensões; o mesmo vetor para um
   texto sozinho ou num lote (o índice lê as notas em lote e a pergunta sozinha); o
   Q8_0 igual ao BF16, a precisão completa; e, numa bateria de 12 notas e 15 perguntas
   em português, inglês, espanhol e chinês (`crates/qn-semantic/tests/frases`), cada
   pergunta achando a sua nota em primeiro. Várias perguntas usam palavras diferentes
   das da nota (e algumas repetem uma, como "motor" ou "diabetes"). As em inglês e
   em chinês não dividem palavras com as notas e só acertam lendo o sentido; as duas
   em espanhol repetem uma ("hotel", "diabetes"), então sozinhas não provam isso.
   Também mostra, sem barrar, a bateria com
   os vetores cortados em 256 e 128 dimensões, o tempo de carga, a velocidade e a
   memória. **Parte 2b:** com o caminho provado, o modelo entra no `qn-semantic` com
   revisão e SHA-256 fixos e a troca reindexa em segundo plano.
   *Parte 2a, o resultado (15/12/2026, PR 146):* 15/15 nas quatro línguas em 768, 256
   e 128 dimensões; Q8_0 e BF16 com semelhança mínima de 0,9997; 0,44 GiB de memória;
   4,7 textos por segundo em 4 núcleos. *Parte 2b, feita (v0.10.8):* o
   `LlamaEmbedder` (`crates/qn-ask/src/embedder.rs`) serve o EmbeddingGemma 2 pelo
   mesmo `llama-server` da fase 20, agora em modo `--embeddings`, com as mesmas
   travas (socket Unix, chave pela entrada padrão, ambiente vazio, conferência de quem
   atende). O servidor sobe quando a preparação das notas ou uma busca precisa dele
   pela primeira vez, e cai quando o cofre tranca, a busca é desligada ou outro modelo
   é escolhido; um portão lido sob a mesma trava (cofre aberto, busca ligada e aquele
   carregamento do modelo ainda o vigente) impede que ele suba de novo depois disso. O
   diálogo da busca semântica passa a oferecer os dois modelos: "Padrão"
   (EmbeddingGemma 2, onde o `llama-server` roda) e "Compatível" (e5-small, que roda
   em qualquer lugar). Quem já tinha o e5 baixado continua com ele até escolher; a
   troca reindexa em segundo plano, e como cada modelo guarda as suas passagens no
   cofre (migração 18), voltar a um modelo aproveita o que ele já tinha. Enquanto o
   novo carrega, a busca é por palavras. A janela
   de notas próximas e o piso de notas relacionadas do Gemma saem do teste com o
   modelo real no workflow `medicao` (`crates/qn-ask/tests/embeddings_real.rs`):
   buscando "hipertensão", a nota com "pressão alta" fica 0,030 abaixo da melhor e a
   receita de bolo 0,230 abaixo, então a janela é 0,05; duas notas sobre
   insuficiência cardíaca marcam 0,973 entre si e o maior par de assuntos diferentes
   da bateria 0,716, então o piso é 0,8, como o do e5.
3. **Busca multimodal.** Imagens anexadas e do quadro, figuras de PDF e o áudio
   guardado das reuniões (entrega 5) viram vetores na mesma tabela, ligados ao trecho
   da nota onde estão. A busca por "gráfico de pressão arterial" acha a figura, e a
   resposta cita a nota que a contém. Vídeo fica para depois de medir o custo. Arquivos
   passam pela inspeção da fase 14 antes de serem lidos pelo modelo.
   *Parte 3a, o teste de caminho (15/12/2026):* o mesmo `llama-server` fixado lê
   imagens e som quando recebe o projetor do modelo (`--mmproj`), o arquivo com os
   codificadores de visão e de áudio que fica no mesmo commit do
   `ggml-org/embeddinggemma-2-GGUF` (Q8_0, cerca de 555 MB; BF16 como referência). O
   job `embeddings` do workflow `medicao` passa os dois ao
   `scripts/medir-embeddings.py`, que desenha oito imagens (gráficos de linhas, de
   barras, de pizza e de dispersão, um pôr do sol, um tabuleiro de xadrez, um coração
   e uma tabela) e sintetiza três sons, sem baixar nada além do modelo
   (`crates/qn-semantic/tests/frases/midia.json`). Barra o caminho se uma imagem não
   der um vetor de 768 dimensões, se o vetor de uma imagem sozinha e num lote
   diferir, se o Q8_0 diferir do BF16, ou se alguma das 16 perguntas (português e
   inglês, como "gráfico de linhas da pressão arterial ao longo dos dias") não achar a
   sua imagem em primeiro. Mostra, sem barrar, os cortes em 256 e 128, quanto a
   melhor nota de texto fica acima da melhor imagem para a mesma pergunta (o que diz
   se imagens e notas podem dividir uma só lista ordenada ou precisam de listas
   separadas), a velocidade, a memória e os três sons. A fala gravada entra com as
   reuniões (entrega 5). Para a parte 3b, uma regra de segurança já fica escrita: o
   servidor aceita endereços de imagem na internet, e o app só lhe manda o arquivo
   em base64, nunca um endereço.
   *Parte 3a, o resultado (15/12/2026, PR 148):* 16/16 em 768, 256 e 128 dimensões,
   com folga média de 0,096 em 768; Q8_0 e BF16 com semelhança mínima de 0,9998; 1,05
   GiB de memória com o projetor (0,44 GiB sem ele); 0,54 imagem por segundo em 4
   núcleos, perto de 2 s por imagem. Para cada pergunta, a melhor imagem ficou em média
   0,143 acima da melhor nota da bateria de texto (de -0,013 a 0,245), mas essas notas
   tratam de outros assuntos, então isso só mostra que imagens e textos não vivem em
   faixas separadas; a parte 3b mede de novo com notas que falam da mesma figura antes
   de decidir se dividem uma lista. Os sons sintetizados acertaram 1 de 3: um tom puro
   e um ruído não dizem muito sobre um modelo treinado com fala e sons do mundo, e a
   medida de verdade fica para a gravação das reuniões.
   *A divisão do resto da entrega 3:* o app ainda não guardava imagens (os anexos eram só
   PDFs, e o quadro não tem figuras), então a busca de imagens precisava primeiro de
   imagens no cofre. Fica em três partes: 3b, imagens anexadas a uma nota e a nova
   medida com notas da mesma figura; 3c, os vetores das imagens (o projetor baixado
   como o modelo, o índice e a busca que cita a nota); 3d, as páginas de PDF lidas
   como imagens, para achar figuras dos artigos.
   *Parte 3b, imagens anexadas (v0.10.9):* a nota de texto ganha o botão "Anexar
   imagem", ao lado de "Anexar PDF". Como numa fotocópia, o que entra no cofre nunca é
   o arquivo como veio: a janela desenha a imagem de novo (JPEG, WebP, HEIC, GIF ou
   PNG, virada como a foto manda e com o maior lado em até 2048 pixels) e manda só um
   PNG; o núcleo lê esse PNG com regras estritas (`crates/qn-imagem`: 8 bits, RGB ou
   RGBA, sem entrelaçamento nem transparência por cor-chave, até 4096 pixels de lado,
   blocos com CRC conferido, fim vazio, a descompressão parando no tamanho exato que a
   imagem pede) e escreve outro PNG só
   com os pixels. Metadados, o lugar onde a foto foi tirada (EXIF e GPS) e dados
   escondidos depois da imagem ficam de fora, o que também atende ao princípio de
   minimização de dados da LGPD e do GDPR. Uma imagem que chega de outro aparelho pelo
   Sync só é guardada se já estiver nessa forma limpa (escrevê-la de novo dá os mesmos
   bytes), e a cópia levada numa troca de chave é limpa de novo antes de ser guardada.
   A ficha do artigo, o resumo e a matriz leem sempre o primeiro PDF da nota, nunca uma
   imagem anexada antes dele. A lista de anexos mostra a miniatura, lida do cofre e
   mostrada só da memória (um endereço `blob:` que some quando a miniatura sai da
   tela); "Salvar cópia" grava um `.png` em Downloads, sem a opção do original, já
   que o cofre só guarda a cópia limpa. O leitor de PNG usa o `flate2`, que já vinha
   no projeto por outras bibliotecas: nenhuma dependência nova. O fuzzing ganhou o
   alvo `imagens` (docs/FUZZING.md). A medida ganhou uma linha que só informa: numa
   lista única com as 8 imagens, as 8 notas que falam de cada figura e as 12 notas da
   bateria, em quantas perguntas a imagem certa fica entre as 3 primeiras e em
   quantas a nota da figura fica acima dela. Regra para a parte 3c: imagens e notas
   dividem uma lista só se a imagem certa ficar entre as 3 primeiras em pelo menos
   14 das 16 perguntas; senão, a busca mostra as figuras numa faixa própria.
   *Parte 3b, o resultado da medida (15/12/2026, PR 149):* a imagem certa ficou entre
   as 3 primeiras em 15 das 16 perguntas, acima da regra de 14. Imagens e notas
   dividem uma lista só.
   *Parte 3c, imagens na busca por sentido (v0.10.10):* a janela "Busca por sentido"
   ganha, com o EmbeddingGemma 2, a seção "Imagens das notas": o leitor de imagens (o
   projetor `mmproj-embeddinggemma-2-Q8_0.gguf`, do mesmo commit do modelo de texto,
   554.821.056 bytes) é baixado à parte, conferido pelo SHA-256 fixado a cada vez que
   o modelo carrega, e o servidor local passa a começar com `--mmproj`. Desligar as
   imagens, ou apagar o leitor, reinicia o servidor sem ele; o modelo de texto fica.
   Um leitor que falha na conferência fica de fora e a busca segue só com o texto,
   com o aviso na janela. O indexador lê as imagens depois das notas e antes dos PDFs,
   duas por vez e cada uma sozinha num pedido; o servidor recebe só a cópia limpa da
   imagem (passada de novo por `qn_imagem::sanitize`) em base64, num endereço `data:`
   sem prefixo, nunca um endereço na internet, e o pedido é apagado da memória
   (`Zeroizing`) depois de enviado. Uma imagem em que o modelo falha fica de lado até
   a próxima abertura do app, para não segurar os PDFs. Os vetores ficam na tabela
   `image_vectors` do cofre (migração 19), um por imagem e por modelo, e somem com a
   imagem; nada muda no Sync. Na busca, a imagem compete com as passagens da sua nota:
   vale a mais parecida com a pergunta, dentro da mesma janela de notas próximas, e a
   nota achada pela imagem mostra a miniatura, o nome da imagem e "na imagem" na lista.
   "Pergunte às notas" ainda não lê imagens.
   *Parte 3d, páginas de PDF lidas como imagens (v0.10.11):* com o leitor de imagens
   ligado, o indexador lê por último, um PDF por vez, as figuras das páginas dos PDFs.
   Tudo roda no `qn-leitor`, o processo separado e travado que já lê o texto dos PDFs:
   ele folheia as primeiras 60 páginas (`FIGURE_SCAN_PAGES`) e marca como página com
   figura a que tem uma imagem cobrindo ao menos 3% da página ou ao menos 30 traços
   desenhados (um gráfico vetorial); fica com até 24 delas (`MAX_FIGURE_PAGES`) e
   desenha cada uma com o lado maior de 1024 pixels (`FIGURE_SIDE`), sobre fundo
   branco, sem anotações. O desenho usa o `hayro` 0.7.1 (Apache-2.0 ou MIT, sem
   `unsafe`), que já vinha no `Cargo.lock` pelo Typst: nenhuma dependência nova. As
   fontes que o PDF não traz saem das que o app já carrega (Libertinus e DejaVu Sans
   Mono). A resposta do leitor é conferida antes de ser usada (páginas em ordem,
   dentro do que foi pedido; desenho do tamanho anunciado), cada página vira PNG pelo
   `qn_imagem` e vai ao modelo como as imagens da parte 3c, em base64 e apagada da
   memória depois. Os vetores ficam na tabela `pdf_figure_vectors` do cofre (migração
   20), um por página, modelo e PDF, e somem com o anexo; um PDF lido de novo troca os
   vetores antigos. Na busca, a figura compete com as passagens e as imagens da sua
   nota, e a nota achada assim mostra "numa figura do PDF, p. N" e o nome do PDF. A
   janela "Busca por sentido" conta os PDFs com as figuras lidas e os que ficaram de
   lado até a próxima abertura. Um leitor que falha deixa o PDF de lado sem travar o
   resto. "Pergunte às notas" ainda não lê as figuras.
4. **Atalho global de ditado.** Um atalho do sistema (configurável, desligado de início)
   abre o ditado de qualquer lugar do computador e cola o texto no app em foco, ou numa
   nota de entrada se o foco for o próprio Quark Notes. O áudio segue a regra da fase
   3: fica só na memória e é apagado (`zeroize`) quando vira texto.
   *Feito na v0.10.12, com uma troca escolhida pelo usuário:* em vez de colar sozinho
   no app em foco (o que pediria simular teclas, com o pacote `enigo`), o texto vai para
   a área de transferência e um aviso do sistema diz para colar; com o Quark Notes em
   foco, vira uma nota nova que se abre. Cada caminho cai no outro quando falha (cofre
   trancado, área de transferência recusada). O atalho é registrado e ouvido só no Rust
   (`tauri-plugin-global-shortcut` 2.4.1 e `tauri-plugin-clipboard-manager` 2.5.0,
   "Apache-2.0 OR MIT"); a janela não ganha permissão nova. As palavras ficam em
   `Zeroizing` até a entrega e nunca passam pela janela como texto. Limites ditos ao
   usuário: o que vai para a área de transferência pode ser lido por outros apps e
   guardado num histórico de cópias, e no Linux com Wayland o sistema pode não entregar
   atalhos globais.
5. **Gravação de reunião.** Microfone e som do sistema gravados juntos, cada um no seu
   canal, pelo núcleo Rust. Um aviso visível fica na tela o tempo todo, e o primeiro
   uso explica que gravar outras pessoas exige o consentimento delas; cada reunião
   pede confirmação antes de capturar o som do sistema. O áudio pode ser descartado ao
   fim (padrão) ou guardado cifrado no cofre, com prazo para ser apagado sozinho.
6. **Transcrição ao vivo e quem falou.** O texto aparece enquanto a reunião acontece,
   em blocos curtos com o Whisper. A separação por falante (diarização) roda no
   aparelho; os candidatos são avaliados na entrega, com licença conferida e sem modelos
   com termos de acesso (o `pyannote` comunitário pede cadastro e ficou de fora). Os
   nomes dos falantes são dados pela pessoa, nunca adivinhados.
   *Parte a feita na v0.10.14:* texto ao vivo por canal (o microfone é a pessoa, o som
   do computador são os outros), nomes dados pela pessoa, transcrição cifrada no cofre e
   não sincronizada. *Parte b feita na v0.10.15:* as vozes do som do computador
   separadas no aparelho pelo CAM++ do 3D-Speaker (Apache-2.0, export do sherpa-onnx)
   rodado pelo `tract` em Rust puro, numeradas na ordem em que aparecem ("Outro 1",
   "Outro 2", até oito); impressões de voz só na memória; falas com menos de 1,5 s
   ficam sem número; o separador é baixado à parte em "Voz".
7. **Resumo local numa nota.** Ao fim da reunião, o modelo local escreve uma nota com
   resumo, decisões e tarefas, cada item com a marca de tempo do trecho de onde saiu, no
   mesmo espírito das citações da fase 4. As tarefas podem ir para o planejador da fase
   13 com um clique.
   *Feita na v0.10.17:* "Resumir numa nota" na janela "Reunião"; o modelo local (nunca
   a nuvem) lê a transcrição em partes e só valem itens com o horário de uma fala real;
   as tarefas viram caixinhas que o painel "Tarefas da nota" manda ao planejador.
8. **Controles de segurança e conformidade** (detalhados abaixo).
   *Bloqueio por inatividade feito na v0.10.18:* o cofre fecha sozinho depois de 15
   minutos sem uso (de 5 minutos a 8 horas, ou nunca, escolhido em "Segurança" e
   guardado só neste aparelho); a contagem fica no Rust, vale o relógio que andou mais
   (o computador suspenso conta) e uma reunião ou um ditado gravando não deixa fechar.
   *Nota sensível, primeira parte, feita na v0.10.19:* marca por nota ou pasta
   (sincronizada, herdada pelas subpastas); uma nota marcada só abre depois da senha do
   cofre, que abre todas as sensíveis por 5 minutos de uso; com a gaveta fechada, o
   Rust recusa o conteúdo (nunca a escrita), a lista mostra só o título com um
   cadeado, e tirar a marca ou mover a nota para fora da pasta marcada pede a gaveta
   aberta; capas, trechos de ligações, cartões de revisão e comentários também ficam
   fechados, e uma pasta protegida apagada num aparelho protege a nota que outro pôs
   nela. *Segunda parte, metade a, feita na v0.10.20:* uma nota protegida nunca vai à
   IA de nuvem (todo trabalho de IA sobre ela usa o modelo local, só com a gaveta
   aberta, e confere a gaveta de novo depois do modelo); tradução e rascunho salvos
   nascem marcados; as perguntas ao cofre deixam fora os trechos e as respostas
   antigas protegidas quando a nuvem está ligada ou a gaveta fechada; a busca com a
   gaveta fechada só acha uma nota protegida pelo título, sem trecho, e a busca dentro
   dos PDFs da biblioteca deixa fora os PDFs dela; as protegidas saem antes do limite de
   cada ranking (no SQL e nos vetores), para nunca tirarem o lugar de uma nota comum; o
   PDF protegido só vai a um GROBID deste computador. O MCP ainda não
   existe; quando vier, nasce recusando nota protegida. *Metade b, primeira parte,
   feita na v0.10.21:* na biblioteca de referências, com a gaveta fechada, um artigo
   protegido aparece só pelo título da nota, sem o registro (autores, DOI…); na matriz
   e na triagem, a linha dele fica no lugar, sem as células nem o registro; citar por
   DOI ou PMID um artigo protegido espera a gaveta, e nunca consulta o serviço de fora
   por uma obra que o cofre já tem; "Conferir referências" conta as citações
   protegidas sem listá-las; corrigir o resumo e ver os avisos de retratação de um
   artigo protegido pedem a gaveta aberta; a leitura do modelo tirada de um PDF
   protegido marca a matriz; um artigo apagado deste aparelho conta como protegido.
   Ao exportar referências e matriz, o que vem de nota protegida fica de fora; na
   triagem, a linha fica com o título da nota, as buscas e as decisões, sem os dados
   do artigo; o app diz quantos; "Incluir mesmo assim" exporta de
   novo com eles, pedindo a senha no lugar se a gaveta estiver fechada. *Metade b,
   segunda parte, manuscritos feitos na v0.10.22:* com a gaveta fechada, um capítulo
   protegido fica no sumário pelo título, sem as palavras (o total também as deixa
   fora); o .md, o PDF e o Word da tese deixam fora os capítulos protegidos e as obras
   que só notas protegidas têm na lista de referências, dizem quantos e oferecem
   "Incluir mesmo assim"; guardar uma versão com um capítulo protegido pede a gaveta e
   dá ao manuscrito a marca dele, porque a versão copia o texto; comparar com o texto de
   agora deixa os protegidos fora enquanto a gaveta está fechada. *Segunda parte,
   site exportado feito na v0.10.23:* uma nota protegida não vira página e o texto dela não é lido nem exportado,
   o link para ela vira "uma nota não publicada", o diálogo avisa antes quantas notas
   da pasta são protegidas e oferece "Incluir mesmo assim" depois da exportação.
   *Terceira parte feita na v0.10.24:* as células de uma linha cujo artigo é protegido
   (ou apagado deste aparelho) saem do texto de busca da matriz, com a gaveta aberta ou
   fechada, e a matriz é reindexada quando a marca, a pasta ou o artigo mudam, aqui ou
   vindo de outro aparelho, e ao abrir o cofre; um diagrama tirado de uma nota
   protegida dá ao quadro a marca dela antes de chegar a ele; o cartão protegido aberto
   ao lado do quadro pede a senha com a gaveta fechada; as caixinhas de uma nota
   protegida não viram tarefas (o planejador, os lembretes e os outros aparelhos
   mostram o título sem gaveta); compartilhar uma nota protegida pede a gaveta; "O que
   o servidor vê" de um manuscrito com capítulo protegido pede a gaveta e fecha com
   ela. A busca de um manuscrito já lia só o título, então as versões não entravam
   nela. Ficam como cópias o diagrama e as tarefas feitos antes da marca, como a
   tradução feita antes dela. Exportar ou comparar
   uma versão já espera a gaveta quando uma nota que é ou foi capítulo do manuscrito é
   protegida agora. Uma tela lida com a gaveta aberta (manuscrito, matriz, triagem)
   esconde tudo ao fechar a gaveta, até o cofre responder fechado.
   *Diário de acesso feito na v0.10.25:* uma linha cada vez que a gaveta abre com a
   senha e cada vez que uma nota protegida é aberta (uma vez por abertura da gaveta),
   exportada, compartilhada, desprotegida (marca tirada, nota tirada da pasta marcada,
   pasta desmarcada), mandada para a lixeira ou apagada de vez neste aparelho. As linhas
   ficam no cofre, só são acrescentadas (a tabela recusa mudar ou apagar) e cada uma
   carrega o resumo SHA-256 dela encadeado ao da anterior; o número e o resumo da última
   ficam à parte, para um corte no fim aparecer. "Segurança" mostra o diário e diz se a
   corrente confere, ou qual linha deixou de conferir. Uma linha que não se escreve
   impede a ação; escrita antes do ato, ela fica mesmo que o ato falhe depois (registra
   o acesso liberado). Cópia do anexo, PRISMA e referências contam como exportação. O diário não vai pelo Sync. Ainda não viram linha as leituras do
   modelo de IA (que já pedem a gaveta aberta); quem tem a senha e uma ferramenta de
   banco pode reescrever a corrente inteira, e isso fica escrito como limite.
   *Exportar tudo feito na v0.10.26:* "Seus dados", em "Segurança", grava numa pasta
   nova em Downloads toda nota, de qualquer tipo e até da lixeira, como JSON completo
   (formato `quark-notes/nota/v1`), o texto também em Markdown, os anexos na cópia
   limpa, as referências em CSL-JSON e um `manifesto.json`; as notas protegidas só
   entram a pedido, com a gaveta aberta (conferida a cada item) e uma linha no diário
   cada uma. Conta como protegida a nota que guarda palavras de uma: conversa com
   resposta tirada dela, manuscrito com capítulo protegido, matriz com linha sobre
   artigo protegido. Nota que não abre, anexo a caminho e referências ilegíveis saem
   como "não lidos" no manifesto; nota que pode não ter chegado inteira (documento
   ainda não lido até o fim aqui, ou atualização que não abriu por falta de chave;
   migração 26) sai com o que há, marcada como talvez incompleta. A pasta leva o aviso `exportacao-incompleta.txt`
   até terminar; uma falha que não consegue apagá-la diz onde ela ficou. *Prazos de aviso
   (8d3) feitos:* o [roteiro de incidente](ROTEIRO-DE-INCIDENTE.md#prazos-de-aviso) tem a
   tabela de quem avisa quem e em quanto tempo pela Resolução CD/ANPD nº 15/2024, pelo
   GDPR (arts. 33 e 34, 72 horas para a autoridade) e pela HIPAA (164.404 a 164.410, 60
   dias), com o que conta como descoberta, o adiamento pedido pela polícia e o registro
   de todo incidente. *Apagar a conta no servidor (8d2a) feito na v0.10.27 (protocolo
   23):* o pedido assinado da própria conta apaga notas, aparelhos, identidade, cartão,
   uso, caixa de entrada e convites que ela mandou; fica só o id fechado (para os outros
   aparelhos não a recriarem) e a linha do log com ele, usada para apagá-la de novo
   depois de restaurar uma cópia (`qn-sync-server apagar-contas`). *Apagar a conta no
   app (8d2b) feito na v0.10.28:* "Segurança > Apagar a conta" pede a senha e a palavra
   digitada, espera o servidor confirmar (nada sai deste computador antes), apaga o cofre
   local com o diário de acesso e salva um comprovante em Downloads; os outros aparelhos
   mostram "Conta apagada" e apagam o próprio cofre pelo mesmo caminho, sem servidor.
   *Apagamento pelas chaves (8e, primeira parte) feito na v0.10.29:* cada reunião tem
   uma chave para o som e outra para a transcrição e os nomes, além da cifra do cofre
   (migração 27); apagar a reunião, ou o som quando o prazo dele acaba, destrói a chave
   junto, e o registro de escrita do banco é esvaziado em seguida (com nova tentativa a
   cada rodada da limpeza se um leitor o segura; até o corte, as páginas velhas do
   registro ficam protegidas só pela senha do cofre), e depois disso o que sobra no
   disco não abre nem com a senha do cofre; as reuniões gravadas antes são seladas ao
   abrir o cofre. *Segunda parte feita na v0.10.30:* a transcrição também pode ter
   prazo (só ao apagar a reunião, ou 7, 30, 90 ou 365 dias depois do fim), escolhido ao
   começar a reunião e guardado no registro do consentimento (migração 28); vencido,
   linhas, nomes e a chave do texto saem do cofre. Entrega 8e concluída.
9. **Documento de conformidade** (`docs/CONFORMIDADE.md`): uma tabela que liga cada
   controle do código ao item de cada norma e à evidência que o prova (teste, log de CI,
   configuração), mais a lista do que só um auditor externo pode fazer. *Feito em
   22/12/2026:* [CONFORMIDADE.md](CONFORMIDADE.md) liga os nove controles a testes, passos
   do CI e documentos, com os números conferidos nos textos oficiais (eCFR, EUR-Lex,
   Planalto, Resolução CD/ANPD nº 15/2024, AICPA e o Anexo A da ISO 27001:2022), os
   limites conhecidos e o que fica fora do código.

### Segurança e conformidade

O código não certifica nada; ele deixa os controles prontos e as evidências fáceis de
juntar. A tabela diz o que entra em cada entrega:

| Controle | O que o código faz | HIPAA | ISO 27001 | SOC 2 | GDPR / LGPD |
|---|---|---|---|---|---|
| Cifra em repouso e em trânsito | Cofre SQLCipher, cifra ponta a ponta e TLS (já existem); áudio guardado entra no cofre | 164.312(a)(2)(iv), (e)(1) | A.8.24 | CC6.1, CC6.7 | art. 32 / art. 46 |
| Registro de acesso | Diário local só de acréscimo, encadeado por resumo (hash), cifrado no cofre: abrir, exportar, compartilhar e apagar notas marcadas como sensíveis | 164.312(b) | A.8.15 | CC7.2 | arts. 5(2) e 32 / art. 46 |
| Nota sensível | Marca por nota ou pasta: bloqueia IA de nuvem (BYOK) e MCP para ela, pede desbloqueio para abrir e tira do conteúdo exportado sem confirmação | 164.502(b) (mínimo necessário) | A.5.12 | C1.1 | art. 9 / art. 11 |
| Bloqueio por inatividade | O cofre fecha sozinho depois de um tempo configurável | 164.312(a)(2)(iii) | A.8.1 | CC6.1 | art. 32 / art. 46 |
| Consentimento de gravação | Aviso fixo, confirmação por reunião e registro do consentimento junto da gravação | não se aplica diretamente | A.5.34 | P2.1 | arts. 6 e 7 / arts. 7 e 8 |
| Prazo de guarda | Áudio e transcrição com prazo; apagar sobrescreve a chave do arquivo (apagamento criptográfico) | 164.310(d)(2) | A.8.10 | C1.2 | art. 5(1)(e) / art. 16 |
| Direitos do titular | Exportar tudo (portabilidade) e apagar a conta e os dados no servidor com comprovante | 164.524 (acesso) | A.5.34 | P5.1, P4.3 | arts. 15, 17 e 20 / art. 18 |
| Gestão de mudanças e de vulnerabilidades | PR com revisão e CI obrigatórios, Semgrep, Trivy, `cargo deny`, fuzzing (já existem) | 164.308(a)(1) | A.8.8, A.8.32 | CC8.1, CC7.1 | art. 25 / art. 46 |
| Resposta a incidente | O roteiro de incidente que já existe, com prazo de aviso de 72 horas (GDPR) e de 60 dias (HIPAA) escritos nele | 164.308(a)(6), 164.404 | A.5.24 a A.5.28 | CC7.3 a CC7.5 | arts. 33 e 34 / art. 48 |

Os números são os itens das normas para o auditor conferir, e não uma afirmação de que o app já cumpre cada um; a versão de cada norma
usada (ISO 27001:2022, Critérios de Serviço de Confiança do AICPA de 2017 com a revisão
de 2022) fica escrita no `docs/CONFORMIDADE.md`. A conferência da entrega 9 corrigiu e
completou vários itens desta tabela (por exemplo, a HIPAA 164.310(d)(2)(i) para o
descarte, o GDPR art. 25 e a LGPD art. 46, § 2º para a nota sensível, e a Resolução
CD/ANPD nº 15/2024 para o prazo de aviso no Brasil): a tabela que vale é a do
[CONFORMIDADE.md](CONFORMIDADE.md).

### O que fica para o auditor externo e para a parte jurídica

- **SOC 2 Type II:** uma firma de auditoria (CPA) observa os controles funcionando
  durante um período, em geral de 3 a 12 meses, e só então emite o relatório. O código
  ajuda com as evidências, mas o período tem de correr com o serviço em produção.
- **ISO 27001:** exige um sistema de gestão (políticas, análise de risco, declaração de
  aplicabilidade, auditoria interna e análise pela direção) e a certificação por um
  organismo acreditado.
- **HIPAA:** não há certificado oficial. Precisa de análise de risco escrita, políticas,
  treinamento e acordos de associado (BAA) com cada fornecedor que tocar em dado de
  saúde na versão em nuvem, inclusive a hospedagem. Sem BAA da hospedagem, a versão em
  nuvem não pode receber dado de saúde de cliente coberto pela lei.
- **GDPR e LGPD:** registro das operações de tratamento, avaliação de impacto (DPIA)
  para o tratamento de dados de saúde e de voz, encarregado de dados (DPO) e, para
  clientes na Europa, avaliar a necessidade de um representante lá. Isso é trabalho
  jurídico, não de código.
- **O app local** ajuda o usuário a cumprir as regras dele, mas quem trata o dado é ele;
  o papel do projeto muda quando a versão em nuvem guardar dados de terceiros.

### Dependências

Cada peça nova (captura do som do sistema em cada plataforma, atalho global, o modelo
de diarização e o que rodar o EmbeddingGemma 2 se não for o `llama-server`) entra só com
aprovação do autor, licença conferida e versão com mais de duas semanas de publicada.

**Pronto quando:** o padrão escolhido pela medição responde com citações certas no
conjunto de teste; uma busca acha uma figura por descrição; uma reunião de 30 minutos
com duas pessoas vira uma nota com resumo, decisões e tarefas marcadas no tempo, sem
internet e sem áudio fora do cofre; o teste que procura texto em claro no disco e no
Sync não acha nada da reunião; o diário de acesso mostra cada abertura de nota sensível
e detecta uma linha alterada; apagar a conta deixa o servidor sem nenhum dado dela; e o
`docs/CONFORMIDADE.md` liga cada controle a uma evidência.

**Custo estimado:** os modelos e a busca multimodal são médios; reunião com diarização
e som do sistema é a parte maior, porque cada sistema operacional captura o som de um
jeito; os controles de conformidade são médios e o documento é pequeno.

### Riscos

- **Peso do modelo:** o E4B ocupa perto do dobro do Qwen3-4B no disco. Por isso a
  medição decide o padrão, e o perfil leve continua existindo.
- **Gravar outras pessoas:** as leis variam (em alguns lugares todos precisam
  concordar). O app avisa e registra o consentimento, mas não pode garantir que a pessoa
  pediu; o aviso diz isso com todas as letras.
- **Diarização em português:** precisa ser medida com gravações reais antes de virar
  padrão; um falante trocado num resumo de reunião engana mais do que nenhum nome.
- **Promessa de conformidade:** o app não pode se dizer "compatível com HIPAA" ou
  "certificado" antes das auditorias. A página de segurança fala em controles prontos,
  não em selo.

## Requisitos para rodar

O app se adapta à máquina, como um carro que liga o modo econômico sozinho: na
primeira vez que a IA é aberta, ele mede a memória e os núcleos do processador e sugere um
perfil, que pode ser trocado depois. A memória da placa de vídeo ainda não é medida.

| Perfil | O que faz | Mínimo | Recomendado | Disco extra |
|---|---|---|---|---|
| Base | Notas, cofre, Sync | 2 núcleos, 4 GB de RAM | 8 GB de RAM | ~150 MB |
| Busca | Busca semântica (fase 2) | 4 GB de RAM | 8 GB de RAM | ~0,3 GB + índice |
| Voz | Whisper `small` (fase 3) | 4 GB de RAM | 8 GB de RAM ou GPU | ~0,2 GB |
| Qwen3-4B (opcional desde a fase 20) | Perguntas, resumos, tradução (fases 4 a 6) | 8 GB de RAM, só CPU | GPU com 6 GB de VRAM ou Apple M1+ com 16 GB | ~2,5 GB |
| Completo · Qwen3-8B | Respostas melhores e ferramentas (fase 7) | 16 GB de RAM, só CPU | GPU com 8 GB de VRAM ou Apple M com 24 GB | ~5 GB |
| Leve · Gemma 4 E2B (fase 20) | A sugestão para 8 GB: perguntas e resumos, depois também imagem e áudio | 8 GB de RAM, só CPU | GPU com 6 GB de VRAM ou Apple M com 16 GB | ~2,8 GB (~3,4 GB com o projetor) |
| Padrão · Gemma 4 E4B (fase 20) | O padrão para 16 GB, escolhido pela medição | 16 GB de RAM, só CPU | GPU com 8 GB de VRAM ou Apple M com 16 GB | ~4,6 GB (~5,2 GB com o projetor) |
| Busca multimodal · EmbeddingGemma 2 (fase 20) | Busca por sentido em texto, imagem e áudio | 8 GB de RAM | 16 GB de RAM ou GPU | ~0,9 GB + índice |

Tamanhos com quantização Q4_K_M e contexto de 4 mil tokens: o 4B ocupa perto de 3 GB
de memória e o 8B perto de 5,5 GB. Na tabela do whisper.cpp, o modelo `small` sem
quantizar usa cerca de 852 MB de memória; a versão quantizada usa menos.

### Velocidade esperada (estimativa)

| Cenário | Tokens por segundo | Na prática |
|---|---|---|
| Qwen3-4B, só CPU moderna | 5 a 12 | um parágrafo em 10 a 20 segundos |
| Qwen3-4B, GPU ou Apple M | 30 a 60 | parece instantâneo |
| Qwen3-8B, GPU com 8 GB | 25 a 45 | melhor raciocínio e ferramentas; em CPU cai para 3 a 7 |

São faixas típicas relatadas para o `llama.cpp`, ainda não medidas no Quark Notes. A
fase 8 exige a medição.

### Índice de vetores no disco

Cada trecho de nota vira um vetor de 384 ou 768 números de 4 bytes, ou seja, de 1,5 KB
a 3 KB. Quem tem 10 mil notas divididas em cerca de 5 trechos guarda 50 mil vetores:
**75 MB com o multilingual-e5-small, 150 MB com um modelo de 768 dimensões
(estimativa)**. Quantizar para int8 divide isso por quatro.

### Sistemas operacionais

| Sistema | App | Aceleração da IA e da voz | Observação |
|---|---|---|---|
| Windows 10/11 x64 | WebView2 (já vem no sistema) | Vulkan (qualquer GPU) ou CUDA (NVIDIA) | Sidecar Vulkan como padrão; CUDA como download opcional |
| macOS | Intel e Apple Silicon | Metal no Apple Silicon | Em Mac Intel a IA roda só em CPU; recomendar o 4B |
| Linux x64 | WebKitGTK 4.1 (Ubuntu 22.04+, Fedora 38+) | Vulkan ou CUDA | AppImage e .deb; a WebKitGTK é a única dependência do sistema |

> **Situação em 25/12/2026:** o instalador leva o `llama-server` para processador no Linux
> e com Metal no macOS; no Windows ele ainda não roda. Vulkan e CUDA pedem compilar com
> `scripts/stage-llama.sh vulkan` ou `cuda`. O Whisper roda só no processador.

### Dependências (todas dentro do instalador)

- **SQLCipher**: compilado dentro do binário (`bundled-sqlcipher-vendored-openssl`).
- **candle**: roda o multilingual-e5-small em Rust puro. O plano previa o sqlite-vec e o
  ONNX Runtime; a v0.3.0 trocou os dois por ele e por uma tabela comum no cofre. O
  EmbeddingGemma 2 roda no `llama-server`.
- **whisper.cpp** (via `whisper-rs`): roda a transcrição dentro do núcleo.
- **llama.cpp** (`llama-server`): um binário por plataforma, entregue como sidecar.
- **Modelos** (GGUF, ggml e safetensors; o separador de vozes é ONNX, lido pelo tract): baixados sob demanda do Hugging Face, com
  verificação SHA-256, para o instalador continuar pequeno. Licenças: Qwen3 Apache 2.0,
  multilingual-e5 MIT, Whisper MIT; Gemma 4 e EmbeddingGemma 2 Apache 2.0 (fase 20).
  Modelos com licença própria (como o primeiro EmbeddingGemma e o MedGemma) só entram
  depois de revisão.

## Custo do Sync

> **Analogia.** O Sync é um guarda-volumes de rodoviária: guardamos malas trancadas que
> não sabemos abrir. O custo é o aluguel do prédio (servidores) mais o espaço das
> prateleiras (armazenamento). O prédio custa quase o mesmo com 100 ou 1.000 malas; só
> as prateleiras crescem com o número de clientes.

**Premissas por usuário ativo (estimativa):** 150 MB guardados (cerca de 30 MB de notas
e histórico CRDT no Postgres, 120 MB de anexos e snapshots no object storage), 300
gravações e 1.500 leituras por mês no object storage, e 7 dias de backup do Postgres.

**Preços lidos em 30/11/2026:** Hetzner CX23 €5,49, CX33 €8,49 e CX53 €29,49 por mês
(mais €0,50 de IPv4, sem IVA, após o reajuste de 15/06/2026; a linha CX aparecia
esgotada em outubro e novembro). Hostinger KVM 2, 4 e 8 a US$ 8,79, 12,99 e 25,99 no
plano de 24 meses, renovando a US$ 14,99, 28,99 e 49,99. Cloudflare R2 a US$ 0,015 por
GB, US$ 4,50 por milhão de gravações e US$ 0,36 por milhão de leituras, sem custo de
saída e com 10 GB grátis.

| Faixa | Servidores | Object storage | Total por mês (estimativa) | Por usuário |
|---|---|---|---|---|
| 100 usuários | 1 VPS com app e Postgres | ~33 GB, US$ 0,35 | US$ 7,5 a 15 | US$ 0,08 a 0,15 |
| 1.000 usuários | 1 VPS para app e banco + 1 de reserva | ~330 GB, US$ 4,80 | US$ 28 a 51 | US$ 0,03 a 0,05 |
| 10.000 usuários | 2 VPS para o app + 1 para o banco | ~3,3 TB + operações, US$ 60 | US$ 127 a 178 | US$ 0,013 a 0,018 |

Todas as faixas usam as mesmas premissas: 150 MB guardados mais 7 cópias diárias de 30 MB do Postgres, cerca de 330 MB por usuário, sem compressão nem backup incremental. Na faixa de 10 mil, as operações além do plano grátis do R2 somam cerca de US$ 11. O piso usa a Hetzner; o teto usa a Hostinger já com preço de renovação. Na fase 0 o
custo é perto de zero, porque o servidor divide a VPS que já existe.

Com a infraestrutura custando de 1 a 15 centavos de dólar por usuário, o servidor deixa
de ser a conta que importa. Num plano barato pesam mais a taxa do meio de pagamento, os
impostos e o tempo de suporte; por isso a cobrança anual ajuda, porque paga a taxa fixa
uma vez em vez de doze. A IA local não custa nada para o projeto, porque roda na
máquina do usuário.

### Custos fixos para distribuir o app

| Item | Por quê | Custo |
|---|---|---|
| Apple Developer Program | Assinar e notarizar o app para macOS | US$ 99 por ano (confirmar) |
| Microsoft Store (MSIX) | A loja reassina o pacote de graça e some o aviso do SmartScreen | grátis |
| Azure Artifact Signing | Assinar o `.exe` fora da loja | US$ 9,99 por mês, mas hoje só para empresas dos EUA, Canadá, UE e Reino Unido |
| Certificado OV tradicional | Alternativa para distribuir fora da loja a partir do Brasil | a cotar |

## Riscos e decisões em aberto

- **Estoque da Hetzner:** a linha barata aparece esgotada. Se continuar assim, a
  Hostinger vira o plano principal e a Hetzner, o reserva.
- **Velocidade real:** as faixas de tokens por segundo e o tempo de transcrição são de
  referência e precisam de medição antes de virar requisito oficial.
- **Português do Brasil no Whisper:** medir a taxa de erro do `small` e do
  `large-v3-turbo` com gravações reais (aula, consulta simulada, ditado rápido) antes de
  escolher o padrão.
- **Tamanho do download:** o sidecar CUDA passa de centenas de MB; fica como download
  opcional, com Vulkan como padrão.
- **Weblate e LibreTranslate na mesma VPS:** o LibreTranslate com vários idiomas pede
  alguns GB de RAM. Se a VPS ficar apertada, ele roda só quando houver tradução a fazer.
- **Pico de custo:** o maior risco do Sync não é o servidor, é alguém guardando 100 GB
  de vídeo. Um limite por plano resolve.
- **Ficha do artigo pela IA:** metadados e resumo errados enganam mais que nenhum.
  Por isso cada campo mostra a fonte, e o conjunto de teste da fase 9 precisa de artigos
  de várias áreas e idiomas antes de virar padrão.
- **Material Web em manutenção:** a fase 12 depende de uma biblioteca que o Google
  deixou à espera de novos mantenedores; o plano B é trazer para dentro do projeto os
  componentes que usarmos (Apache-2.0).
- **Dependências das fases acadêmicas:** a `hayagriva` (fase 15), o PDF.js e a `fsrs`
  (fase 16) e o que gerar o DOCX (fase 17) entram só com aprovação e licença conferida; até lá, a
  fase anda pelo que não depende delas. A `fsrs` 7.0.0 entrou na v0.9.91 (aprovada em
  13/12/2026) com dez dependências novas, todas MIT, Apache-2.0, Zlib ou BSD-3 e com
  mais de duas semanas de publicadas (a `wide` ficou na 1.7.1 porque a 1.8.0 saiu no
  mesmo dia).
- **Acesso de agentes de IA (fase 11):** um agente com token de escrita é uma porta a
  mais. Por isso as duas chaves vêm desligadas, cada token tem pastas e validade, e
  toda escrita pede confirmação no app.
- **MCP pela nuvem e BYOK (fase 11, entrega 11):** falta decidir como o TLS do agente
  remoto termina no aparelho passando pelo servidor do Sync sem que ele leia o conteúdo
  (repasse de bytes cifrados até o túnel aberto pelo app). Se não houver desenho que
  mantenha o servidor cego, o MCP remoto fica de fora. O BYOK não tem essa dúvida: o
  aparelho fala direto com o provedor escolhido, e o risco é o que a pessoa aceita ao
  ligar um provedor de nuvem.
- **Publicação na web (fase 19):** é a única saída de texto em claro por escolha sua, e
  traz obrigações legais de quem hospeda conteúdo público. Fica numa avaliação antes
  de qualquer código, e a parte hospedada só na versão paga.
- **IA multimodal e reuniões (fase 20):** o Gemma 4 E4B pesa perto do dobro do
  Qwen3-4B, gravar outras pessoas exige consentimento delas, e a conformidade com
  HIPAA, ISO 27001, SOC 2 Type II e GDPR só se declara depois de auditoria externa. A
  fase prepara os controles e as evidências; a medição decide o modelo padrão.
- **Licença:** abrir o projeto exige decidir a licença do app. Até lá, ele continua
  proprietário e só o motor `engine/` é GPL-3.0.

## Fontes

- Rig 0.47, fastembed 7, sqlite-vec e whisper-rs: documentação oficial e o teste local
  do sqlite-vec dentro do SQLCipher feito em 30/11/2026.
- whisper.cpp: tabela de memória do README em github.com/ggml-org/whisper.cpp e a lista
  de arquivos de modelo no Hugging Face (ggerganov/whisper.cpp).
- whisper-rs 0.16: crates.io/crates/whisper-rs.
- Weblate (planos e hospedagem própria): weblate.org/en/hosting.
- Argos Translate e LibreTranslate: github.com/argosopentech/argos-translate e
  docs.libretranslate.com.
- Hetzner Cloud após o reajuste de 15/06/2026: trackvps.com e aihostinglab.com (checados
  contra a API da Hetzner em 05/11/2026).
- Cloudflare R2: developers.cloudflare.com/r2/pricing.
- OWASP File Upload Cheat Sheet: cheatsheetseries.owasp.org/cheatsheets/File_Upload_Cheat_Sheet.html.
- Hostinger VPS: hostinger.com/pricing/vps-hosting.
- Azure Artifact Signing e assinatura no Windows: learn.microsoft.com.
- Fase 11: repositórios do Alexandrie, Trilium, AppFlowy e AFFiNE no GitHub (licenças
  lidas nos arquivos `LICENSE` em 30/11/2026); SDK `rmcp` em crates.io/crates/rmcp;
  servidor MCP do AFFiNE e do Trilium nas documentações de cada projeto.
- Fase 3: whisper-rs 0.16 (whisper.cpp 1.8.3), cpal 0.18 e symphonia 0.5 no crates.io;
  modelo de VAD em ggml-org/whisper-vad no Hugging Face.
- Fase 13: README e licença AGPL-3.0 do OpenTodo em github.com/OpenTodoApp/OpenTodo,
  lidos em 01/12/2026, usados só como referência de funções (sala limpa).
- Fases 15 a 17 (pesquisa de 02/12/2026): `hayagriva` em github.com/typst/hayagriva e
  crates.io/crates/hayagriva (licença MIT); estilos CSL em
  github.com/citation-style-language/styles e o estilo ABNT em
  zotero.org/styles/associacao-brasileira-de-normas-tecnicas; API local do Zotero 7 em
  zotero.org/support/dev/web_api/v3/local_api e o aviso de itens retratados em
  zotero.org/blog/retracted-item-notifications; a base do Retraction Watch no Crossref em
  crossref.org/documentation/retrieve-metadata/retraction-watch; `quati-abnt` em
  typst.app/universe/package/quati-abnt (AGPL); Typst 0.15.1 em crates.io/crates/typst
  (Apache-2.0) e o `NOTICE` do `typst-assets` 0.15.1 (lido em 13/12/2026); `fsrs` em crates.io/crates/fsrs; e,
  só como referência de funções, Scrivener, Overleaf (controle de alterações), Quarto
  (referências cruzadas e saída em Word), Elicit, Rayyan (triagem), ResearchRabbit e
  Readwise (revisão de destaques), nas páginas de documentação de cada um.
- Fases 18 e 19 (escritas em 04/12/2026, a conferir nas páginas de cada projeto no PR
  de cada fase): Logseq em github.com/logseq/logseq (AGPL-3.0); Heptabase em
  heptabase.com (proprietário), só como referência de funções; páginas publicadas com
  senha do Notesnook em help.notesnook.com, só como referência de funções.
- Fase 20 (escrita em 15/12/2026): cartões e lista de arquivos no Hugging Face de
  `google/gemma-4-E4B-it`, `google/gemma-4-E2B-it`, `google/embeddinggemma-2` e dos GGUF
  em `ggml-org` (licenças e tamanhos lidos em 14 e 15/12/2026); Meetily em
  github.com/Zackriya-Solutions/meetily e OpenWhispr em github.com/OpenWhispr/openwhispr
  (MIT), só como referência de funções. Os itens das normas na tabela de controles
  (HIPAA, 45 CFR Parte 164; ISO/IEC 27001:2022, Anexo A; Critérios de Serviço de
  Confiança do AICPA; GDPR, Regulamento (UE) 2016/679; LGPD, Lei 13.709/2018) ainda
  não foram conferidos no texto oficial de cada norma; a conferência faz parte do PR da
  entrega 9.
