# Próximos passos do Quark Notes

Voltar ao [README](../README.md)


O caminho completo até o app ficar maduro para ser aberto está no
[plano de maturidade](PLANO-DE-MATURIDADE.md), em vinte e uma fases (de 0 a 20) que entregam,
cada uma, algo que funciona sozinho. Uma delas, a fase 9, traz a aba **Científico**: uma
biblioteca de artigos em que a IA local preenche metadados e um resumo estruturado
(PICOT ou outro roteiro adequado), com pastas personalizadas por ícones e cores e
capas feitas no Quarkdown.

![Fases do plano de maturidade](diagrams/plano-maturidade.png)

A próxima fronteira é uma **camada de IA que respeita o conhecimento zero**: o
padrão é rodar tudo no aparelho, e a nuvem só entra se você ligar.

![Camada de IA planejada](diagrams/camada-ia.png)

A ideia central é tratar o agente como **mais um colaborador do CRDT**. Assim
como a Bia e o Caio editam a mesma nota sem pisar um no outro, o agente escreve
por meio do Loro: cada mudança entra no histórico, pode ser desfeita com Ctrl+Z e
sincroniza cifrada como qualquer outra edição.

### 1. Agentes com Rig

- **[`rig`](https://github.com/0xPlaygrounds/rig) 0.47** como orquestrador: agentes com ferramentas tipadas, streaming e mais de 20 provedores, entre eles **Ollama** e **llama.cpp** para modelos locais. A nuvem opcional (Anthropic, com a chave da própria pessoa) fala direto com a API, pelo mesmo cliente HTTP dos downloads.
- As ferramentas do agente são funções Rust do próprio núcleo (ler nota, inserir trecho, criar elemento no quadro, buscar), e não acesso livre ao disco.
- Um servidor **MCP** (`rig-rmcp`, sobre o `rmcp`) para que agentes externos usem o cofre, sempre com a permissão de quem está com o cofre aberto.
- No plano (fase 11): em Configurações, ligar a CLI local ou o MCP pela nuvem para agentes, e escolher a IA de preferência com a própria chave (BYOK): Anthropic, OpenAI, Gemini ou qualquer endpoint compatível com a OpenAI. Tudo desligado de início, e a chave fica guardada cifrada só no aparelho, indo apenas ao provedor escolhido.
- Cuidado registrado: o Rig ainda é pré-1.0 e quebra API entre versões, então ele fica atrás de uma trait nossa.
- Feito na v0.4.0: o provedor llama.cpp do Rig responde às perguntas às notas, atrás da trait `Llm` do crate `qn-ask`. Falta o agente com ferramentas.

### 2. Escrita inteligente por voz

O ditado e a transcrição de áudio locais já estão no app desde a v0.3.1. Falta ligar a voz às perguntas da fase 4 e ao passo de lapidar.

- Transcrição local com **[`whisper-rs`](https://github.com/tazz4843/whisper-rs)** (whisper.cpp). O modelo `small` ocupa cerca de 466 MiB e cobre bem o português do Brasil.
- Alternativa mais leve com **Parakeet TDT 0.6B v3** via `parakeet-rs` ou `transcribe-rs`. Ressalva: ele foi treinado em português europeu, então o sotaque brasileiro precisa ser medido antes de virar padrão.
- O fluxo é "ditar, transcrever, lapidar": o texto cru entra na nota e o agente propõe a versão revisada como uma sugestão que você aceita ou recusa.

### 3. Agente criador de gráficos no quadro

- O modelo não desenha pixels nem HTML. Ele emite **ações tipadas** (criar forma, conectar, alinhar, agrupar) que o `qn-canvas` valida antes de aplicar, no mesmo espírito do agent starter kit do tldraw.
- Para diagramas, o modelo pode emitir Mermaid, que é convertido em elementos editáveis, como no "texto para diagrama" do Excalidraw, com um laço de reparo quando a sintaxe falha.
- Um retrato da área visível entra só como contexto, e a fonte da verdade é o JSON das formas.

### 4. Busca semântica e citações

- Embeddings locais: feito na v0.3.0, com multilingual-e5-small rodando em Rust puro (candle) e o índice guardado dentro do cofre cifrado. Falta oferecer modelos maiores (bge-m3) como opção.
- Citações com **[`hayagriva`](https://github.com/typst/hayagriva)**: lista ABNT feita na v0.9.82; falta a tela para escolher outros estilos CSL. Importação do Zotero pela API local feita na v0.9.83; a Web API (biblioteca na nuvem do Zotero) fica para depois.

### Outras funcionalidades que a pesquisa sugere

| Funcionalidade | Por que importa | Encaixe na arquitetura |
|---|---|---|
| Backlinks e grafo | Base de quem organiza conhecimento | Índice local derivado do CRDT (fase 18) |
| Linha do tempo de versões | Recuperar o que se apagou | O Loro já guarda o histórico |
| Comentários em fio | Revisão entre editor e leitor | Comentários como outro documento CRDT da nota |
| Anexos cifrados e anotação de PDF | Leitura científica | Chave por arquivo, como as notas |
| Flashcards com repetição espaçada | Estudo (por exemplo, medicina) | Cartões gerados a partir das notas |
| Publicação na web | Mostrar uma nota a quem não usa o app | Exporta HTML do motor e publica por link (fase 19, avaliação primeiro) |
| Reuniões e IA que vê e ouve | Gravar, transcrever e resumir reuniões e buscar figuras e áudio | Gemma 4 e EmbeddingGemma 2 locais, Whisper com separação por falante e controles para HIPAA, ISO 27001, SOC 2 e GDPR (fase 20, inspirada no Meetily) |
| App mobile e web clipper | Capturar no celular e no navegador | Tauri 2 já suporta mobile |
| Espelho em Markdown e PDF paginado | Não prender ninguém num formato fechado | Exportação pelo motor |
