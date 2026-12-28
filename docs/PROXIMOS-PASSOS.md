# Próximos passos do Quark Notes

Voltar ao [README](../README.md)


O caminho completo está no [plano de maturidade](PLANO-DE-MATURIDADE.md), em vinte e uma
fases (de 0 a 20) que entregam, cada uma, algo que funciona sozinho. Esta página resume o que
já saiu do papel e o que ficou para depois. Como chegamos até aqui está na [história](HISTORIA.md).

![Fases do plano de maturidade](diagrams/plano-maturidade.png)

A regra da IA segue a mesma: **tudo roda no aparelho, e a nuvem só entra se você ligar**.

![Camada de IA](diagrams/camada-ia.png)

O agente é tratado como **mais um colaborador**. Assim como a Bia e o Caio editam a mesma
nota sem pisar um no outro, o que ele escreve entra pelo Loro, pode ser desfeito com Ctrl+Z e
sincroniza cifrado como qualquer outra edição.

### O que já está no app

| Ideia | Onde ficou |
|---|---|
| Perguntas às notas, com citações, e lembranças | v0.4.0 e v0.5.0 |
| Resumo, lista de tarefas, tradução, diagramas e ações no quadro | v0.6 e v0.7 |
| Busca por sentido em texto, em imagens anexadas e em figuras de PDF | v0.3.0, v0.10.8 a v0.10.11 |
| Referências na ABNT e importação pelo Zotero deste computador | v0.9.82 e v0.9.83 |
| Leitor de PDF com destaques e revisão espaçada | v0.9.87 a v0.9.92 |
| Matriz de extração, triagem às cegas e tese em PDF e Word | v0.9.86 a v0.9.96 |
| Comentários e sugestões presos às palavras | v0.9.97 e v0.9.98 |
| Links, referências de volta e grafo | v0.9.99 a v0.10.4 |
| Exportar as notas como site | v0.10.5 |
| Ditado de qualquer lugar e reuniões gravadas, transcritas e resumidas | v0.10.12 em diante |
| Instaladores e atualizações assinadas | v0.11.0 (primeira versão pública: v0.11.7) |

### Guardado para depois do teste

O app vai primeiro a um grupo pequeno de convidados. Nada desta lista está em andamento: o
que eles contarem decide o que entra e em que ordem.

**Para agentes e modelos de fora (fase 11)**

- Um servidor **MCP** e uma **CLI** (`qn`) para agentes usarem o cofre, com um painel que cria tokens por pasta e com validade. Tudo desligado de início.
- A **IA da sua escolha com a sua chave** (BYOK): OpenAI, Gemini ou qualquer endereço compatível. Hoje a nuvem opcional fala só com a Anthropic.
- O MCP pela nuvem só entra se houver um desenho em que o servidor continue sem ler nada.

**Para escrever e organizar (fase 11)**

- Visões de uma pasta em cartões, tabela, kanban e calendário; etiquetas e relações entre notas.
- Galeria de modelos, modo de leitura e central de comandos.
- IA para melhorar, encurtar ou continuar um texto, sempre como sugestão.

**Para a voz e a busca**

- Perguntar às notas falando, e lapidar um ditado com o modelo.
- "Pergunte às notas" ainda não lê imagens, só o texto.
- Uma tela para escolher outros estilos de citação além da ABNT, e a biblioteca do Zotero na nuvem.

**Para distribuir**

- A primeira versão publicada e os certificados pagos da Microsoft e da Apple.
- O modelo de linguagem no Windows e a tranca do leitor de PDF no Windows e no macOS.
- Em pausa desde 24/12/2026: o servidor de sincronização na VPS, o portão de abertura e o encurtador de link.
- Publicar uma nota por link, numa versão paga em nuvem (fase 19).

**Ideias sem fase marcada**

| Ideia | Por que importa |
|---|---|
| Linha do tempo de versões de qualquer nota | Recuperar o que se apagou; hoje só o manuscrito tem uma lista de versões para voltar |
| App de celular e captura pelo navegador | Guardar uma ideia longe do computador |
