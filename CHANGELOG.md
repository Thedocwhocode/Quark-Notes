# Changelog

Todas as mudanças relevantes do Quark Notes ficam registradas aqui, da mais nova
para a mais antiga. O formato segue o [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/).

Este arquivo é o índice. O detalhe de cada correção, em linguagem simples e com o
motivo, fica na seção [Bugs e ajustes das versões](README.md#bugs-e-ajustes-das-versões)
do README.

## [v0.9.16] - 2026-12-02

### Adicionado

- Capturas da fase 9 nos quatro READMEs, em "O app funcionando": `22-biblioteca.png`, `23-ficha-do-artigo.png`, `24-galeria-de-capas.png` e `25-editor-de-modelo.png`, feitas no app real com o cofre de demonstração.
- O cofre de demonstração (`examples/demo_vault.rs`) ganhou os dados da fase 9: ícones e cores nas pastas, uma pasta Cardiologia com seis artigos inventados em CSL-JSON (um de cada tipo de estudo, sem DOI real), dois PDFs gerados na hora e anexados, a capa `nota-cor` na nota de aula e um modelo de capa próprio ("Pôster").

### Mudado

- Biblioteca: o título não tem mais largura fixa e fica com o espaço que sobra; autores, periódico, tipo de estudo e pasta têm uma fração da largura. A tabela tem largura mínima (680 px, ou 760 px com a coluna da pasta) e rola para o lado abaixo disso, sempre com pelo menos 200 px para o título.
- Biblioteca: o filtro "Tipo de estudo" deixou de ser o seletor compacto e usa o rótulo flutuante, da mesma altura que os campos de texto e de ano ao lado.
- Galeria de capas: o modelo escolhido usa `--qn-selected` e `--qn-on-selected`, as cores de seleção do app, em vez de `secondary-container`, que no tema era um azul fora da paleta.

### Corrigido (revisão local antes do PR)

- `cientifica-faixa.qd` e `nota-cor.qd` cortavam um título comprido: o primeiro prendia o título numa faixa de altura fixa (45% da página), e o segundo gastava 248 px, mais de um terço da página, antes dele. A faixa agora cresce com o título, e o espaço antes dele caiu para 160 e 168 px. O teste novo `a_long_title_has_room_on_every_template_of_the_app` confere, em cada modelo embutido, que nenhum container acima do título tem altura fixa e que o espaço acima dele não passa de um terço da página.
- A ficha do artigo se repetia a cada troca de nota: o painel e o editor, irmãos no mesmo pai, tinham a mesma `key` (o id da nota), e o React guardava os painéis antigos. O painel agora usa `record:<id>`. O erro vinha da v0.9.7; o teste novo troca de nota quatro vezes e espera uma ficha só.

### Corrigido (revisão do CodeRabbit no PR #48)

- Um título muito comprido ainda empurrava autores, periódico, ano e DOI para fora da capa, porque a faixa que cresce com o título não tem limite. A miniatura agora mede a página depois de desenhar e, se algo sai por baixo, diminui os títulos (`h1`, `h2`, `h3`) de 10% em 10%, até a metade do tamanho, e para quando diminuir não ajuda mais (a sobra vem de outra coisa). Se a página ainda transborda, o texto é cortado nas linhas que cabem (de seis para uma), terminando em "…": primeiro o título e, se uma linha de título não basta, o que vem depois dele (subtítulo, autores, periódico), o mais alto primeiro, para que nada fique escondido sob a borda da página; quando tudo cabe, o título recupera as linhas para as quais sobrou espaço. Se cortar não ajuda em nada, o texto fica inteiro. Ao conferir isso, apareceu uma segunda causa: a margem do primeiro bloco atravessava o documento e o descia 15 px, de modo que toda capa parecia passar da página. `.qd-doc` agora usa `display: flow-root`. Os testes de `CoverDialog.test.tsx` conferem que o título encolhe até caber, que uma capa que já cabe fica como está, que a redução para na metade, que um título que não cabe nem assim é cortado nas linhas que cabem, que o subtítulo também é cortado quando uma linha de título não basta, que o título recupera as linhas (ou volta inteiro) quando sobra espaço e que uma sobra que não vem do título não mexe em nada.
- A capa de uma nota comum mostrava o título da lista, que para em 120 caracteres, muitas vezes no meio de uma palavra ("a qualidade de v"). A capa agora recebe a primeira linha inteira; acima de 400 caracteres, ela termina na última palavra inteira, com "…". O teste novo `a_long_title_reaches_the_cover_whole_or_cut_at_a_word` confere os dois casos.

## [v0.9.15] - 2026-12-02

### Adicionado

- Fase 9, item 6, primeira parte: capas de nota desenhadas pelo motor do Quarkdown. Quatro modelos embutidos (`cientifica`, `cientifica-faixa`, `nota`, `nota-cor`); um artigo importado ganha a capa científica sem precisar escolher, e uma nota comum fica sem capa até alguém escolher uma.
- `qn_core::cover`: `CoverTemplate`, `CoverChoice` (padrão, sem capa, um modelo), `NoteCover`, `CoverContext` e `CoverRequest`, e `Workspace::{cover_templates, save_cover_template, delete_cover_template, note_cover, set_note_cover, cover_request}`. Os modelos escritos aqui (até 50, com nome de até 60 caracteres e até 16 KB de texto) e a escolha de cada nota ficam no manifesto Loro cifrado e sincronizam; apagar um modelo faz as notas que o usavam voltarem ao padrão, e a escolha fica guardada caso ele volte.
- Os dados da nota (título, subtítulo, autores, revista, ano, tipo de estudo, DOI, data, pasta, cor e tinta da pasta) chegam ao motor como arquivos do pedido, lidos no modelo com `.read {campo}`. O motor escreve esses arquivos como texto puro, então um título com comandos do Quarkdown ou HTML aparece escrito e nunca é executado. Todo campo existe, mesmo vazio, para `.read` nunca falhar.
- Comandos `cover_templates`, `cover_save`, `cover_delete`, `note_cover`, `note_cover_set`, `covers` (até 200 notas por chamada) e `cover_preview`. Os problemas de um modelo vêm com a posição contada como o editor conta (UTF-16).
- A lista de notas mostra a miniatura da capa ao lado de cada nota que tem uma. Cada capa é guardada com a versão da nota de que foi desenhada, então só a nota que mudou é desenhada de novo; tudo é desenhado de novo quando mudam as cores das pastas, os modelos, as escolhas ou o idioma. A lixeira não mostra capas.
- Botão "Capa" na barra da nota: a galeria com Padrão, Sem capa e cada modelo desenhado com os dados da própria nota; o editor de modelo com nome, tipo, o texto em Quarkdown, os campos que dá para ler, a prévia ao vivo e os problemas por linha e coluna; editar e apagar (com confirmação) os modelos próprios. Numa nota só de leitura, a escolha fica travada.
- A miniatura fica numa *shadow root*, com o mesmo sanitizador e o mesmo filtro de CSS da prévia, e ainda tira todo endereço que leva para fora: uma imagem de fora some, um link fica só com o texto. Uma capa é desenhada só de olhar a lista, de um modelo que pode ter vindo de outro aparelho, então ela não carrega nada de fora mesmo onde a política de segurança da janela já bloquearia.

### Corrigido (revisão local antes do PR)

- O modelo de capa científica não desenhava: a faixa colorida do topo era um `.container` sem corpo, e o motor respondia "missing body". O teste novo, que desenha cada modelo embutido com os dados de um artigo, pegou o erro; agora a faixa tem um espaço como corpo.
- A miniatura mostrava uma imagem de um endereço de fora que um modelo trouxesse; a janela bloqueia o carregamento, mas a capa não dependia mais só disso. Agora o endereço sai antes de a capa aparecer.
- No editor de modelo, a linha e a coluna de um problema eram contadas no texto que estava na tela, e não no texto que tinha sido desenhado. Quem continuava digitando antes da prévia seguinte via a posição errada (por exemplo, "linha 3, coluna 9" quando o problema estava no começo da linha). Agora a prévia guarda o texto de que foi desenhada e conta nele.

## [v0.9.14] - 2026-12-02

### Adicionado

- Fases 15, 16 e 17 no plano de maturidade (`docs/PLANO-DE-MATURIDADE.md`), para mestrado, doutorado e artigos, depois da fase 14. Fase 15, referências e ABNT: motor de citações local em ABNT e estilos CSL (candidata `hayagriva`, MIT, sujeita a aprovação), conferido contra a NBR 6023:2018 e a NBR 10520:2023 porque o estilo ABNT do CSL descreve a norma de 2002; verificador de referências; ponte só de leitura com a API local do Zotero 7; citar por `@doi:` e `@pmid:` com permissão a cada busca; alerta de retratação pela base do Retraction Watch, comparada no aparelho. Fase 16, leitura e revisão de literatura: um leitor de PDF dentro do app (candidato PDF.js, Apache-2.0, sujeito a aprovação; PDFs de outras pessoas só depois do isolamento da fase 14) com destaques que viram notas citáveis, matriz de extração com o trecho de cada célula, triagem de revisão sistemática com diagrama PRISMA 2020 e revisão às cegas a dois, revisão espaçada (candidata `fsrs`, sujeita a aprovação). Fase 17, escrita: modo tese ABNT (NBR 14724) com saída em PDF e DOCX, manuscrito em capítulos com metas e versões, comentários e controle de alterações do orientador, cifrados ponta a ponta.
- Só documentação: nenhum código do app mudou nesta versão.

### Corrigido (revisão local antes do PR)

- A seção "Próximos passos" dos quatro READMEs ainda contava catorze fases (de 0 a 13), mesmo depois da fase 14. Agora conta dezoito (de 0 a 17).

### Corrigido (revisão do CodeRabbit no PR #46)

- A tabela do começo do plano não listava a fase 14 entre as dependências da fase 16, embora o leitor de PDF só possa abrir arquivos de outras pessoas depois do isolamento dela. Agora a tabela diz isso.

## [v0.9.13] - 2026-12-02

### Adicionado

- Fase 9, item 4, segunda parte: a busca dentro do texto dos PDFs, por palavras e por sentido. Com a busca por sentido ligada, o indexador em segundo plano lê cada PDF uma vez por modelo, depois das notas e um PDF por vez, e guarda no cofre os trechos com a página de cada um. A trava do cofre só fica presa para tirar o arquivo e para gravar; a leitura do PDF e os vetores são feitos sem ela.
- `qn_semantic::chunk::page_chunks`: trechos de 120 palavras, com 30 de sobreposição, que nunca atravessam uma página, então a página citada é exata. No máximo 300 trechos por PDF (`MAX_PDF_CHUNKS`). Uma palavra partida no fim da linha ("pós-\noperatório") é juntada só quando a linha seguinte começa em minúscula, para não juntar um hífen de verdade ("COVID-\n19").
- Migração 9 do cofre: `attachment_semantic` (qual modelo já leu cada PDF), `attachment_chunks` (trecho, página e vetor) e o índice de palavras `attachment_fts` (FTS5 sem acentos), mantido em dia por gatilhos. Apagar um PDF ou a nota dele apaga em cascata os trechos e as palavras. Um arquivo danificado ou que sumiu é gravado com zero trechos, para o indexador seguir em frente.
- `qn_core::{PdfHit, pdf_passages}` e `Workspace::{pdf_semantic_pending, pdf_for_index, pdf_semantic_save, pdf_semantic_progress, search_pdfs}`: o melhor trecho de cada nota por palavras e por sentido, unidos por *reciprocal rank fusion*. Um trecho que traz as palavras digitadas aparece no lugar de um que só tem o mesmo sentido. PDFs na lixeira ficam de fora, e os vetores de um PDF apagado (aqui ou em outro aparelho) saem da memória na busca seguinte.
- A barra de busca junta três listas (palavras das notas, sentido das notas e PDFs) e `SearchHit.page` diz a página quando o trecho mostrado veio de um PDF; a lista mostra "no PDF, p. 2".
- Comando `pdf_search` e, em `semantic_status`, `pdf_indexed` e `pdf_total`. A janela da busca por sentido mostra "Lendo os PDFs: 1 de 3" depois de preparar as notas, e quantos PDFs foram lidos.
- Na tabela da biblioteca, o filtro de palavras procura também nos PDFs (depois de uma pausa na digitação) e mostra o trecho e a página abaixo do título do artigo; um achado só pelo sentido diz "por sentido". Os filtros de tipo de estudo e de anos continuam valendo, e uma busca que falha deixa a tabela filtrada só pelas fichas.

### Corrigido (revisão local antes do PR)

- Um trecho que atravessava duas páginas citava a primeira, mesmo para palavras impressas na segunda. Agora nenhum trecho atravessa páginas.
- A junção de palavras partidas no fim da linha olhava só o começo da linha seguinte e deixava de juntar uma segunda palavra partida nela.
- O limite da busca por palavras nos PDFs contava trechos, não notas: alguns PDFs que repetem uma palavra comum em todos os trechos tiravam da lista os outros artigos que também a têm. Agora o melhor trecho de cada nota é escolhido antes do limite, que passa a contar notas.
- Na tabela da biblioteca, qualquer filtro mostrava também artigos sem relação, achados só pelo sentido (o mais parecido sempre entra), e a tabela nunca chegava a um resultado exato ou vazio. Agora o filtro continua exato; os artigos achados só pelo sentido aparecem apenas quando nenhum artigo tem as palavras, e a contagem avisa ("nenhum tem essas palavras; estes falam do assunto nos PDFs").
- Uma palavra com pontuação dentro ("COVID-19", "IL-6", "SARS-CoV-2") nunca era achada, nem nas notas nem nos PDFs: virava "COVID19", e o índice guardou "covid" e "19". Agora vira a sequência das partes, na ordem.
- Os colchetes do próprio texto (a citação "[12]" de um artigo, o link "[texto](url)" de uma nota) eram desenhados como destaque no trecho mostrado, e um colchete cortado pelas reticências destacava o pedaço errado. Agora viram parênteses, e só a palavra achada fica destacada.


### Corrigido (revisão do CodeRabbit no PR #45)

- Uma palavra quebrada com hífen no fim da linha de um PDF ("follow-" e "up") é guardada junta ("followup"), mas a busca por "follow-up" procurava só as partes em sequência e não a achava. Agora uma palavra com pontuação no meio procura as duas formas: as partes em sequência e as partes juntas.
- Um acento digitado como sinal separado (o "e" seguido do acento agudo combinante) cortava a palavra em duas na busca, enquanto o índice a guarda inteira. Agora a busca mantém na palavra os acentos que o índice remove, como ele faz, nas notas e nos PDFs.
- O teste da busca por sentido nos PDFs passava só pelas palavras, porque o índice ignora acentos. Agora ele usa uma consulta sem nenhuma palavra do PDF e confere que o trecho veio pelo sentido.
- O README dizia que a palavra aparece destacada em todo trecho; um trecho achado só pelo sentido não tem a palavra. Agora diz que o destaque vale para o que foi achado pela palavra.

## [v0.9.12] - 2026-12-02

### Adicionado

- Fase 9, item 4, primeira parte: a vista de biblioteca. Na lista de notas, o botão "Ver como biblioteca" troca o editor por uma tabela com os artigos do lugar escolhido (uma pasta com as pastas dentro dela, as notas sem pasta ou todas as notas): título, autores, ano, periódico, tipo de estudo e PDFs, mais a pasta quando os artigos estão em mais de uma. Não aparece na lixeira nem numa busca.
- Ordenação por qualquer coluna, inclusive a pasta e a quantidade de PDFs (um segundo clique inverte; o padrão é o ano, do mais novo ao mais antigo). O que falta numa coluna fica por último nos dois sentidos, e o empate segue a ordem do título.
- Filtros por palavras (todas precisam aparecer no título, nos autores, no periódico ou no DOI, sem diferença de acentos ou maiúsculas), por tipo de estudo (inclusive "sem tipo de estudo") e por intervalo de anos; um artigo sem ano fica de fora quando há limite de ano. A contagem diz quantos passam ("1 de 3 artigos").
- Clicar no título abre a nota do artigo, mesmo quando ela está numa subpasta e não aparece na lista ao lado.
- `qn_core::LibraryEntry` e `Workspace::library`: os artigos (notas de texto com ficha) de uma pasta e das pastas dentro dela, com a ficha e quantos PDFs cada um tem. A árvore de pastas é percorrida com proteção contra ciclos, a lixeira fica de fora, e uma pasta que não existe dá `not_found`.
- Comando `library_list`, que devolve a ficha no mesmo formato da ficha do artigo.
- A busca por sentido dentro do texto dos PDFs, a segunda parte do item 4, vem na próxima versão.

### Corrigido (revisão local antes do PR)

- Um artigo de uma subpasta, aberto pela tabela, não abria: o editor procurava a nota só na lista da pasta escolhida. Agora abre pelo próprio resumo da nota.
- Editar uma nota que a lista ao lado não mostra (aberta pela tabela, ou deixada aberta ao trocar de pasta) a colocava nessa lista até a próxima leitura. Agora a lista só atualiza as notas que já mostra.
- O erro de leitura de uma pasta continuava na tela enquanto a tabela de outra pasta carregava.
- Com a nova ordenação pela pasta (pedida na revisão do CodeRabbit), trocar para um lugar com uma pasta só deixava a tabela ordenada por uma coluna que some. Agora ela volta ao padrão, o ano do mais novo ao mais antigo.

### Corrigido (revisão do Kody no PR #44)

- Uma leitura da tabela que terminasse depois de a tabela fechar ainda tentava atualizá-la. Agora fechar a tabela, ou trocar de lugar, anula a leitura em andamento.

### Corrigido (revisão do CodeRabbit no PR #44)

- Um DOI inválido entrava nas palavras do filtro, embora a ficha o trate como vazio. Agora fica de fora.
- Um PDF que chegava por sincronização, sem outra mudança nas notas, ou que era adicionado a uma nota já existente, não atualizava a contagem de PDFs da tabela aberta. Agora a tabela lê de novo quando os anexos de uma nota mudam.
- As colunas da pasta e dos PDFs não tinham ordenação. Agora têm: a pasta pelo nome (as notas sem pasta formam um grupo) e os PDFs pela quantidade, começando pela maior.
- Abrir pelo assistente de perguntas a nota que já estava selecionada deixava a tabela na tela. O mesmo valia para as outras janelas que abrem uma nota. Agora todas fecham a tabela.
- O README dizia que a coluna da pasta aparece sempre que a vista abrange as notas sem pasta ou todas as notas. Agora diz a regra certa: ela aparece só quando os artigos vêm de mais de uma pasta.

## [v0.9.11] - 2026-12-02

### Adicionado

- Fase 9, item 3: o resumo estruturado do artigo, numa linha "Resumo estruturado" abaixo da ficha. "Resumir pelo PDF" faz o modelo do assistente ler o começo do PDF (até quatro páginas, cerca de 8 mil caracteres no total) e preencher os campos do roteiro que o tipo de estudo pede: PICOT (intervenção e revisão sistemática), PECO (observacional), PIRD (diagnóstico), SPIDER (qualitativo), PCC (revisão de escopo) ou objetivo, método, resultados e conclusão (os demais). A pessoa também pode escolher o roteiro.
- Sem tipo de estudo na ficha, o modelo classifica o desenho antes, a partir da lista fechada da ficha, e o tipo entra na ficha (só se o campo estava vazio).
- `qn_core::{Outline, Summary, SummaryField}` e `Workspace::{summary, keep_summary, correct_summary}`: o resumo fica na nota, ao lado do texto, sincronizado cifrado com ela, com um campo por item do roteiro, na ordem. Cada campo guarda a página e o trecho de onde veio; textos são cortados em 600 caracteres e trechos em 400. A leitura e a correção de cada campo são entradas separadas (`summary/<roteiro>/read/<campo>` e `summary/<roteiro>/mine/<campo>`), então uma correção feita em outro aparelho sobrevive a uma leitura feita aqui antes da sincronização. A correção guarda as quebras de linha.
- `qn_ask::summary`: cada campo é conferido nas páginas antes de ficar. O trecho citado precisa estar impresso numa delas (a página informada pelo modelo é trocada pela primeira que o traz, se ele errou). Ao redor do trecho (600 caracteres de cada lado), todo número do campo precisa aparecer com o mesmo valor (31,5 e 31.5 batem; 3,15 não; "1,000" vale mil ou um), pelo menos metade das palavras também, e o campo precisa negar o que o trecho nega ("não", "sem", "not", "never", "sin", "不"…; "no" só conta fora do português). Um campo que falha fica vazio, como "não encontrado", e a janela diz quais foram deixados de fora. Uma resposta ilegível é pedida de novo uma vez, com o motivo; na segunda, nada é gravado.
- Correções da pessoa: cada campo tem "Corrigir", e o texto dela fica marcado "(corrigido por você)". Uma nova leitura no mesmo roteiro mantém o que foi corrigido; trocar de roteiro recomeça, e o painel pergunta antes de descartar ("Resumir e descartar", "Manter como está").
- Comandos `summary_get`, `summary_make` e `summary_correct`. A leitura divide o modelo com as outras ferramentas, uma de cada vez (`model_busy_summarizing`), para com "Parar" sem gravar, e não começa em nota na lixeira, só de leitura, sem ficha, sem PDF ou com PDF sem texto (`summary_no_text`).
- `qn_cite::first_pages_texts`: o texto das primeiras páginas separado por página, para cada campo dizer de qual veio.
- `qn_cite::fold_with_offsets`: a mesma dobra de `fold` (sem acentos, pontuação nem maiúsculas), com a posição de cada letra no texto original, para achar o trecho na página e ler o que está ao redor dele.

### Corrigido (revisão local antes do PR)

- Um número com a vírgula deslocada passava (3,15 contra 31,5 impresso), porque a conferência comparava só os dígitos. Agora compara o valor, e um "1,000" ambíguo vale mil ou um.
- Um campo que dizia o contrário do trecho passava ("reduziu a mortalidade" contra "não reduziu a mortalidade"), e números e palavras podiam vir de qualquer parte das páginas. Agora são conferidos ao redor do trecho, e a negação precisa ser a mesma.
- "Resumir pelo PDF" sem roteiro escolhido, com um resumo de outro roteiro já na nota, trocava de roteiro pela classificação e apagava as correções sem perguntar. Agora segue o roteiro que já está lá.
- O painel anunciava que o tipo de estudo entrou na ficha mesmo quando ele já estava lá.
- O resumo inteiro era uma entrada só: uma leitura feita aqui antes de sincronizar apagava a correção feita em outro aparelho. Agora cada campo tem a sua leitura e a sua correção.
- Uma sincronização da nota no meio da leitura fazia o painel jogar fora o resumo que acabara de chegar; e as quebras de linha da correção sumiam. Os dois foram corrigidos.

## [v0.9.10] - 2026-12-02

### Adicionado

- Fase 14 no plano de maturidade (`docs/PLANO-DE-MATURIDADE.md`): defesa dos arquivos enviados a uma versão em nuvem. A regra central é que o servidor nunca interpreta o conteúdo de um arquivo (os anexos chegam cifrados ponta a ponta), a ser conferida por um teste no CI que ainda não existe; entram cotas por conta e limpeza de pedaços órfãos, fuzzing do leitor do protocolo, isolamento do contêiner com a saída de rede bloqueada e um papel mínimo no Postgres, testes de autorização com identificadores forjados, manifesto assinado com contador guardado em cada aparelho contra versões antigas e arquivos omitidos, limites contra extração por aparelho roubado, a inspeção no aparelho (leitura do PDF em processo separado e isolado, sem rede nem acesso aos arquivos da pessoa, cópia limpa, nome de arquivo limpo, antivírus local opcional), a caixa de areia caso a nuvem um dia processe arquivos, e detecção e resposta com backup imutável.
- Só documentação: nenhum código do app mudou nesta versão.

## [v0.9.9] - 2026-12-02

### Adicionado

- Fase 9, parte H: o GROBID como terceira camada da ficha do artigo, opcional. Quem roda o próprio servidor GROBID (Apache-2.0) informa o endereço em "Servidor GROBID (opcional)", ao abrir a ficha; com ele, "Ler com o GROBID" envia uma cópia das duas primeiras páginas do PDF e preenche só os campos vazios. Um servidor neste computador é usado na hora; um em outra máquina é nomeado numa pergunta antes de cada leitura ("Enviar para grobid.exemplo.org", "Agora não").
- `qn_core::parse_grobid_url` e `Workspace::{grobid_server, set_grobid_server}`: o endereço só aceita http para este computador (`localhost`, `127.x.x.x`, `[::1]`); em outra máquina exige https. Usuário, senha, consulta (`?`), fragmento (`#`) e partes "." ou ".." no caminho são recusados, para o que foi digitado ser o lugar para onde as páginas vão. O endereço fica na tabela `meta` do cofre, cifrado e só neste aparelho, sem sincronizar.
- `qn_cite::first_pages_pdf`: a cópia enviada tem só as primeiras páginas, sem anotações, ações, formulários, anexos embutidos, XMP, dicionário Info, sumário nem árvore de estrutura. Um PDF cifrado não gera cópia, e nada é enviado.
- `qn_ask::grobid` (recurso `consulta`, que reaproveita o `ureq`; nenhuma dependência nova): um POST para `/api/processHeaderDocument` pedindo BibTeX, com `consolidateHeader=0` para o GROBID não consultar o Crossref por conta própria. Sem redirecionamentos, sem proxy para o servidor deste computador, resposta lida até 1 MiB e 90 segundos de limite.
- `qn_ask::metadata::ground`: o que o GROBID devolve passa pelas mesmas regras do modelo. Só fica o que as páginas imprimem, um autor que elas não trazem cai, e o DOI só é oferecido ("Acrescentar à ficha"), nunca gravado direto.
- Comandos `grobid_get`, `grobid_set` e `reference_grobid`. O último recebe o servidor que a pergunta nomeou e não envia nada se o configurado agora é outro (`grobid_server_changed`), se não há servidor, se a nota está na lixeira ou é só de leitura, se não tem PDF ou texto, ou se a ficha já tem título, autores, periódico, ano e DOI. Cada falha nomeia o servidor e não muda a ficha.

### Corrigido (revisão local antes do PR)

- A cópia das páginas levava o identificador do arquivo (`ID`, no trailer), que diria ao servidor de que arquivo ela veio, e ainda o XMP próprio de cada página e os dados privados do programa que fez o PDF (`PieceInfo`). Agora saem os três, com a miniatura e as contas de artigo das páginas, e o `Collection` de um portfólio.
- Trocar ou esquecer o servidor enquanto a pergunta sobre o anterior estava aberta escondia o botão "Ler com o GROBID" até reabrir a nota. A pergunta agora some quando o servidor muda.

### Corrigido (revisão do Kody no PR #41)

- Fechar a ficha enquanto o cofre ainda guardava o endereço do GROBID deixava os campos do painel serem atualizados depois de ele sair da tela. Agora só a ficha, que continua aberta, fica sabendo do servidor guardado (e o botão "Ler com o GROBID" aparece); o painel fechado não é mais tocado.

### Corrigido (revisão do CodeRabbit no PR #41)

- A cópia das primeiras páginas ainda podia levar arquivos anexados ao documento ou a uma página pela chave `AF` (arquivos associados), que não passa por `Names`. Agora `AF` sai do catálogo e de cada página mantida.
- Quando as páginas compartilham um mesmo dicionário de recursos (herdado da árvore de páginas, como muitos programas fazem), um formulário ou uma imagem desenhados só na página três continuavam na cópia, porque ainda eram citados nesse dicionário. Agora cada página mantida, e cada formulário, padrão, máscara ou fonte Type 3 com que ela desenha, fica só com os recursos que o seu conteúdo usa. Uma página cujo desenho não se lê não leva recurso nenhum, e um formulário que não se lê impede a cópia: nada é enviado.
- A poda de recursos tratava qualquer `XObject` como formulário e tentava ler seu conteúdo. Uma imagem JPEG (`DCTDecode`) numa página mantida, que o leitor de PDF não descompacta, impedia a cópia e a leitura pelo GROBID não acontecia. Agora só formulários e padrões de ladrilho são lidos como desenho; imagens, padrões de sombreado e fontes comuns ficam como estão, e uma chave `Resources` avulsa num deles sai, para não manter alcançável o dicionário compartilhado.
- Os espaços de cor `DefaultGray`, `DefaultRGB` e `DefaultCMYK` valem sem ser citados pelo conteúdo: recolorem uma imagem em `DeviceGray` ou o que é pintado com `g`, `rg` ou `k`. A poda os tirava, e a página mantida podia aparecer com outras cores. Agora cada um fica só quando o que é mantido pinta naquele espaço. A leitura acompanha a cor de preenchimento e a de contorno de cada fluxo (com `q`/`Q` e o modo de texto `Tr`) e anota o espaço padrão só quando algo é pintado: o preto inicial conta como cinza, mas uma página que troca para RGB ou CMYK antes de pintar não leva o `DefaultGray`. Um formulário começa nas cores em que foi desenhado, preenchimento e contorno em separado, e só o que ele de fato pinta conta (nos recursos dele, quando tem os seus); um glifo Type 3 pinta nas cores do texto; um padrão ou uma máscara começa no cinza inicial. Uma máscara de imagem pinta na cor de preenchimento; uma imagem comum, um sombreado e um espaço de cor em uso contam só pelo espaço em que pintam, não pelas cores atuais. Um perfil de cor usado só numa página descartada não vai na cópia.
- Uma fonte Type 3 desenha cada glifo com um conteúdo próprio (`CharProcs`), que pode desenhar formulários. A cópia levava todos os glifos, e um glifo mostrado só na página três levava junto o que ele desenha. Agora a leitura anota os códigos que o texto das páginas mantidas mostra com cada fonte e traduz pela codificação da fonte (`Differences`): só esses glifos ficam, e só os recursos deles são seguidos. Quando não dá para saber quais glifos aparecem (texto mostrado antes de o conteúdo escolher uma fonte, ou uma codificação que depende de outra), nenhuma cópia é feita e nada é enviado.
- A tradução dos códigos pela `Differences` levava os dois glifos quando a codificação dava dois nomes ao mesmo código, e ignorava um código mostrado que ela não cita. Os leitores resolvem esses dois casos de jeitos diferentes (para um código sem nome, uns mostram o glifo `.notdef`, outros o da codificação padrão), então agora qualquer um deles impede a cópia e nada é enviado.
- Os glifos de uma fonte Type 3 eram lidos emendados, e um glifo herdava as cores que o anterior trocou; um glifo pintado na cor do texto podia perder o `DefaultGray`. Agora cada glifo é lido do zero, a partir do estado do texto, e um glifo pinta nas cores de preenchimento e de contorno do texto, qualquer que seja o modo `Tr`.
- Uma fonte escolhida por um estado gráfico (`gs` com a entrada `Font` do `ExtGState`) não era seguida, e uma fonte Type 3 escolhida só assim ia com os recursos sem poda. Agora ela é tratada como a escolhida por `Tf`.
- Arquivos associados (`AF`), XMP próprio (`Metadata`) e dados privados do programa (`PieceInfo`) saíam só do catálogo e das páginas, mas também podem estar num formulário, numa imagem, numa fonte ou na lista de propriedades de um conteúdo marcado. Agora saem de todo dicionário da cópia, assim como a referência de um formulário à página de outro arquivo (`Ref`), cujo arquivo pode vir embutido. O desenho fica igual.

## [v0.9.8] - 2026-12-02

### Adicionado

- Fase 9, parte G: consultar o DOI no Crossref ou no OpenAlex, só com permissão a cada busca. Com um DOI na ficha, "Buscar na internet" mostra antes a pergunta, com o DOI que vai sair, o aviso de que o serviço fica sabendo qual artigo a pessoa está lendo e a escolha do serviço ("Buscar no Crossref", "Buscar no OpenAlex", "Agora não"). Nada é lembrado: a pergunta volta a cada busca. A resposta preenche só os campos vazios da ficha, como o modelo.
- `qn_ask::doi_lookup` (recurso `consulta`, que reaproveita o cliente `ureq` já usado para baixar os modelos; nenhuma dependência nova): envia só o DOI, num GET por HTTPS, com um user agent que diz só "QuarkNotes/versão". Sem e-mail (o Crossref pede um para a fila "educada"; o app não dá), sem cookie, sem outro campo da ficha. Redirecionamentos só são seguidos dentro do mesmo serviço, a resposta é lida até 4 MiB e a busca toda tem 20 segundos. Partes "." ou ".." no DOI são recusadas e o resto é codificado no caminho, para nada no DOI mudar o que é pedido.
- `qn_cite::from_crossref` e `qn_cite::from_openalex` traduzem as respostas para a ficha (CSL-JSON): título sem as marcas do XML do editor ("<i>", "&amp;"), autores (pessoas e organizações), periódico, data com ano plausível, volume, número, páginas e editora. Uma resposta sobre outro DOI é descartada inteira, para nada cair na ficha errada.
- `Workspace::fill_reference` também preenche volume, número, páginas e editora, só quando vazios. O painel mostra esses campos quando existem, sem mudar a contagem "x de 6".
- Comando `reference_lookup`: recebe o DOI que a janela mostrou na pergunta e não envia nada se o DOI da ficha já é outro (`reference_doi_changed`), se a nota está na lixeira ou é só de leitura. Cada falha diz o que houve (sem conexão, DOI desconhecido, serviço pedindo pausa, resposta que não serve) e não muda nada.

### Corrigido (revisão do PR)

- O DOI da ficha é conferido de novo na mesma trava que grava: se mudou enquanto o serviço respondia (sincronização, edição), nada do outro artigo é gravado.
- Fechar o painel durante a consulta, a confirmação do DOI ou a leitura pelo modelo não deixa mais a lista e o editor com a versão antiga da nota.
- Os redirecionamentos dividem um só limite de 20 segundos para a busca inteira, corpo da resposta incluído.
- Títulos: referências numéricas como "&#x03B2;" viram "β" (lidas uma vez só, "&amp;lt;" continua "&lt;"), e comparações como "x<y and z>w" não são mais tomadas por marcação; só tags inteiras de HTML ou com prefixo (jats:, mml:) são retiradas.
- A mensagem de resposta ilegível passa a dizer também que a resposta pode não ter sido lida, nos 4 idiomas.

## [v0.9.7] - 2026-12-02

### Adicionado

- Fase 9, parte F: a segunda camada da ficha do artigo. Uma nota de referência com PDF ganhou, acima do texto, a linha "Ficha do artigo" (`ReferencePanel`): quantos campos estão preenchidos, os campos (título, autores, periódico, ano, DOI e tipo de estudo) quando a pessoa abre a linha, e "Preencher pelo PDF". O modelo do assistente lê as duas primeiras páginas do PDF (`qn_cite::first_pages_text`, até 6 mil caracteres) e devolve um objeto JSON de chaves fixas (`qn_ask::metadata`); a resposta passa por `clean()`, é conferida e, se não serve, é pedida de novo uma vez, com o motivo.
- Nada do que o modelo diz entra sem estar impresso nas páginas: título, periódico e sobrenome de cada autor só ficam se aparecem no texto (comparados sem acentos, maiúsculas nem pontuação, `qn_cite::fold`, e como palavras inteiras quando têm menos de 5 letras); um prenome que as páginas não trazem cai e o sobrenome fica; o ano precisa ser um ano de quatro dígitos impresso; o DOI precisa ser um dos que as páginas imprimem e, mesmo assim, só é oferecido ("Acrescentar à ficha"), porque as primeiras páginas também imprimem os DOIs dos artigos citados. O tipo de estudo é uma escolha de uma lista fixa (intervenção, observacional, acurácia diagnóstica, qualitativo, revisão de escopo, revisão sistemática, outro) e fica guardado na ficha (`quark-study-type`), para o resumo estruturado da parte 3 escolher o roteiro. A janela diz o que foi preenchido e o que ficou de fora por não estar impresso.
- `Workspace::fill_reference`: preenche só os campos vazios da ficha, nunca troca o que ela já tem, seja de quem for. Um título que era só o nome do arquivo do PDF fica marcado (`quark-title-from-file`, que não sai nas exportações) e pode ser trocado pelo título real. O texto da nota é escrito de novo a partir da ficha só enquanto é exatamente o texto gerado da ficha; depois que a pessoa o mudou, ele é dela. A chave de citação não muda, porque a pessoa pode já estar citando o artigo por ela.
- Comandos `reference_get`, `reference_read` (um trabalho do modelo por vez, como as ferramentas de texto, que "Parar" interrompe sem escrever nada) e `reference_use_doi`. A ficha já completa não chama o modelo; uma nota na lixeira, só de leitura, sem ficha, sem PDF ou com um PDF sem texto (imagem escaneada) é avisada antes de o modelo carregar. Com a nuvem ligada, a dica do botão avisa que as duas páginas vão para o modelo da nuvem.
- "Acrescentar à ficha" no diálogo "Adicionar PDF": o DOI que as primeiras páginas imprimem, mostrado desde a v0.9.5 para a pessoa conferir, vai para a ficha quando ela confirma, se a ficha ainda não tem DOI.

### Corrigido (revisão local antes do PR)

- Uma nota mandada para a lixeira enquanto o modelo lia o PDF ainda recebia o que ele achou: o preenchimento agora confere a lixeira de novo, sob a mesma trava da escrita, e não grava nada (`tools_in_trash`).
- Um campo DOI com algo que não é DOI ("pendente") fazia a ficha parecer completa e o botão sumia, embora o núcleo o trate como vazio: a ficha agora diz "não parece um DOI" (`doi_invalid`), o conta como faltando e oferece o preenchimento.
- (Kody) A ficha e o texto da nota eram gravados em duas mudanças: se a segunda falhasse, ficava a ficha nova sob o texto antigo. Agora vão numa mudança só (`Workspace::canvas_put_with_text`): ou ficam as duas, ou nenhuma.
- (CodeRabbit) O DOI escolhido pelo modelo ia direto para a ficha, embora pudesse ser o de um artigo citado. Agora ele fica só oferecido (`doi_to_check`), com o aviso para conferir, e entra quando a pessoa aperta "Acrescentar à ficha".
- (CodeRabbit) Nomes chineses, japoneses e coreanos impressos sem espaço ("李明") eram descartados, porque o sobrenome "李" não aparecia como palavra inteira. Nesses alfabetos o nome é procurado dentro do texto; um sobrenome latino curto ("Li") continua precisando ser palavra inteira, e não acha "Lima".
- (CodeRabbit) Um tipo de estudo `null` ou vazio, vindo de um arquivo importado, impedia o modelo de preencher o tipo. Agora só um valor de verdade conta como preenchido.
- (CodeRabbit) Escolher um modelo na janela do assistente não liberava o botão "Preencher pelo PDF" até trocar de nota. O painel lê de novo se há modelo sempre que essa janela fecha.
- (CodeRabbit) Um sobrenome coreano de uma sílaba ("김") ainda caía: ao comparar, cada sílaba Hangul é decomposta nas suas letras (jamo), que não contavam como escrita sem espaço. Agora contam.
- (Kody) Uma confirmação de DOI ou um preenchimento que terminasse depois de a ficha ser lida de novo (por exemplo, por uma sincronização) trocava a ficha nova pela antiga. Cada resposta agora é numerada e a atrasada é descartada; a lista e o editor ainda são avisados de que a ficha mudou.
- (CI) O teste `a_reply_that_ran_out_of_room_says_so` falhava às vezes: o servidor de mentira tratava como erro o "broken pipe" quando o app desligava logo depois de receber o fim da resposta, antes dos últimos pedaços. Agora essas escritas finais não derrubam o teste; o que o app recebeu continua conferido do lado dele. Sob carga, a falha aparecia em 72 de 960 execuções antes e em nenhuma depois.

## [v0.9.6] - 2026-12-02

### Adicionado

- Fase 9, parte E: os PDFs anexados vão para os outros aparelhos da conta. Cada anexo é um documento próprio no servidor de sincronização, de nome aleatório (`asset_salt` do id do anexo), com os pedaços cifrados como itens; cada pedaço sobe com o seu lugar e o total (`piece_blob`), e os dados associados do pedaço já ligam anexo, versão da chave, lugar e total. O id de cada pedaço é um HMAC com chave derivada da Master Key (`AssetIndex::piece_id`), e reenviar um pedaço depois de uma queda é a mesma atualização para o servidor. No máximo 4 pedaços (de até 1 MiB) ficam a caminho ao mesmo tempo. Como o aparelho que envia tem o arquivo inteiro, a confirmação de cada pedaço avança o cursor daquele documento, e uma conexão seguinte não baixa de volta o que ele mesmo enviou. Os PDFs de uma nota compartilhada ainda não chegam a quem recebeu o compartilhamento: a chave do anexo vai só no manifesto de quem anexou.
- O manifesto ganhou a raiz `attachments`: nota, nome, tipo, tamanho, DOI, a chave embrulhada e uma impressão digital com chave (`AssetIndex::fingerprint`, HMAC do SHA-256). O SHA-256 puro nunca sai do cofre, nem dentro do manifesto cifrado; o servidor só vê nomes aleatórios, ids de HMAC e texto cifrado, além do número de pedaços, o tamanho de cada um e a hora em que sobem (um PDF de tamanho muito particular pode ser reconhecido por isso). Guardar, remover e apagar a nota atualizam o manifesto; um cofre de antes desta versão lista seus anexos uma vez ao abrir.
- Ao chegar, os pedaços esperam numa caixa de entrada (`attachment_inbox`, migração 8). Quando todos estão lá e a nota existe, o arquivo é aberto e conferido (chave embrulhada para aquele anexo, cada pedaço no seu lugar, tamanho, impressão digital com chave e PDF de fato) antes de ser guardado; um arquivo que não confere é descartado e o erro aparece. O mesmo arquivo guardado com outro id não é baixado de novo; o cursor desse anexo volta ao início antes de os pedaços saírem da caixa de entrada (se voltar o cursor falhar, os pedaços ficam e a próxima sessão tenta de novo), e se a cópia guardada aqui for removida enquanto ele continua listado, os pedaços dele vêm de novo. Um anexo removido em outro aparelho some aqui. Um arquivo cujos pedaços já chegaram todos é guardado também no começo de cada sessão de sincronização, para o caso de o passo ter parado entre o último pedaço e a gravação. Uma nota apagada em outro aparelho entra em `SyncChanges.attachments`, para a janela não mostrar anexos que já sumiram.
- `SyncChanges.attachments`: as notas cujos anexos mudaram, para a janela ler a lista de novo.

### Corrigido

- Servidor de sincronização: a página de recuperação ia num quadro só, com até 500 itens; itens grandes passavam do limite de 16 MiB, o quadro não podia ser codificado e a conexão caía sempre no mesmo ponto. Agora cada página é dividida em quadros que cabem no limite (`in_frames`). O teto de uma base compactada (`MAX_BASE`) passou ao protocolo, abaixo do limite do quadro; antes era 32 MiB, maior do que um quadro pode levar.

## [v0.9.5] - 2026-12-02

### Corrigido

- PDF dos artigos (fase 9, parte D): um DOI que as primeiras páginas imprimem não é mais tomado como o DOI do artigo, porque pode ser de um artigo citado. Antes, um PDF cujas primeiras páginas traziam só o DOI de um artigo citado era recusado como repetido (se o cofre já tinha o PDF do citado), ou guardava o DOI errado e passava a barrar os PDFs do citado. Agora só o DOI dos metadados do PDF serve para reconhecer o artigo e fica guardado; o impresso volta à parte (`PdfDetails::printed_doi`, `printed_doi` no resultado) só quando os metadados do PDF não têm DOI e as primeiras páginas trazem exatamente um DOI distinto, e a janela o mostra para a pessoa conferir e acrescentar à ficha quando o PDF foi guardado; num resultado de "já está no cofre" ele não aparece.
- Leitor de PDF: o `lopdf` abre sozinho um fluxo de objetos quando o `/Length` de um fluxo está guardado nele, antes do filtro que desconta o orçamento, e o guarda até o fim da leitura. Antes de ler, o arquivo é medido: cada fluxo que o `lopdf` poderia abrir assim (todo `obj` seguido de um fluxo com `/First`, em qualquer ponto do arquivo, com o dicionário lido como o `lopdf` lê) é inflado como o `lopdf` faria, e um que não dá para medir conta o máximo de um fluxo (16 MiB). Se juntos cabem num segundo teto de 64 MiB, o limite de cada fluxo fica o de sempre; só se passam, o teto é dividido entre quantos o `lopdf` pode abrir (no máximo o número de objetos distintos usados como `/Length`, e no máximo o número desses fluxos). Assim um PDF comum com muitos `/Length` guardados à parte não perde mais os seus fluxos de objetos nem as tabelas de referência maiores que a fatia, o que fazia a leitura inteira falhar. As passadas sobre o arquivo antes do `lopdf` são lineares: um comentário cheio de `/Length` é lido uma vez só, não uma vez por nome, mesmo quando a busca por uma referência segue por outros comentários depois dele (o leitor lembra as últimas sequências de comentários que leu, não só a última linha); e a contagem ou a medição que passar de algumas passadas pelo arquivo para e fica com o limite mais estrito (sem a contagem, o teto é dividido por todos os fluxos que o arquivo pode ter). Um arquivo sem `/Length` guardado à parte lê como antes.
- `find_dois` guarda os DOIs já vistos num conjunto, e a busca no texto das primeiras páginas termina a página em que acha o segundo DOI distinto e não lê outra.

## [v0.9.4] - 2026-12-02

### Alterado

- Ícones das pastas (fase 9, parte C): os catálogos agora levam só uma lista escolhida a dedo (`scripts/folder-icons-list.mjs`), não os conjuntos inteiros. São 664 ícones, cerca de 0,6 MB, no lugar de cerca de 10 mil ícones e 5,5 MB: Tabler 195, Phosphor 156, Lucide 160 e Healthicons 153 (a lista comum mais uma lista própria de saúde). Uma pasta cujo ícone saiu da lista continua mostrando o ícone de pasta de sempre, com a sua cor.
- Teste novo, `folderIcons.test.ts`: as listas não repetem nomes, cada nome existe em algum conjunto (um erro de digitação falha o teste), cada conjunto leva só nomes escolhidos e fica entre 100 e 300 ícones. `folderStyle.test.ts` passou a conferir esses limites no lugar das contagens dos conjuntos inteiros.

## [v0.9.3] - 2026-12-02

### Adicionado

- Fase 9, parte D: "Adicionar PDF…" no menu de cada pasta (`PdfDialog`) e "Anexar PDF" na barra da nota (`AttachPdfButton`). O PDF vai para a nota de referência que o cofre já tem para o artigo (mesmo DOI, ou mesmo título, ano e primeiro autor) ou para uma nota nova, feita com os dados lidos do arquivo; sem título dentro, a nota leva o nome do arquivo. A nota mostra seus PDFs numa linha acima do texto (`AttachmentsBar`), cada um com "Salvar cópia em Downloads" e "Remover" (com confirmação).
- `qn-crypto`: `AssetKey` e `WrappedAssetKey`. Cada anexo tem chave própria, embrulhada pela Master Key com uma chave derivada só para anexos (`wrap/assets`); o arquivo é cifrado em pedaços de 1 MiB (`ASSET_CHUNK`), e os dados associados de cada pedaço levam o anexo, a versão da chave, o lugar do pedaço e o total, para um pedaço não ser trocado de lugar, cortado ou levado a outro arquivo. `file_fingerprint` (SHA-256).
- `qn-store`: tabelas `attachments` e `attachment_pieces` (migração 7); o SHA-256 é único, e apagar a nota apaga seus anexos.
- `qn-cite`: `read_pdf` e `looks_like_pdf`. Lê o DOI e a ficha do XMP (`prism:doi`, `dc:title`, `dc:creator` e outros), do dicionário Info e, por último, do texto das duas primeiras páginas, e diz de onde o DOI veio. Um PDF hostil não derruba o app: a descompressão tem limite (16 MiB por fluxo, 4 MiB de texto por página), cada campo tem no máximo 1000 caracteres e qualquer pânico do leitor vira "sem dados".
- `qn-core`: `Workspace::add_pdf`, `attach_pdf`, `attachments`, `attachment_file` e `remove_attachment`; `AttachmentError` e o limite `MAX_ATTACHMENT_BYTES` (100 MiB). Ao abrir, o arquivo é conferido contra o SHA-256 e o tamanho guardados; um anexo que não confere é recusado, nunca entregue.
- Comandos `pdf_add` (o arquivo vai como bytes crus, não como JSON; o nome e a pasta vão em cabeçalhos codificados), `attachments_list`, `attachment_save` e `attachment_remove`.

### Corrigido (antes de abrir, na revisão local)

- `save_pdf`: a cópia salva sempre termina em ".pdf" minúsculo, mesmo que o nome original fosse "leia-me.exe"; um nome sem letras nem números vira "artigo.pdf" em vez de "referencias.txt" ou "pdf".
- `header_text`: um `%` seguido de algo que não é hexadecimal ("%+1") é recusado, em vez de lido como número pelo `from_str_radix`.
- `attach_pdf` e `remove_attachment` recusam uma nota compartilhada só para leitura, e `add_pdf` não põe o PDF numa referência assim: faz uma nota própria.
- Quando o arquivo ou o artigo já está numa nota que foi para a lixeira, o aviso diz isso e "Abrir nota" leva à lixeira; antes, o app dizia que o PDF já estava numa nota que nenhuma lista mostrava.
- O nome guardado perde as marcas que viram a direção do texto (como U+202E, que faz "leia" + marca + "fdp.exe" aparecer como "leiaexe.pdf"); o título feito do nome tira ".pdf" em qualquer caixa (".Pdf").
- Teste da barra lateral: a espera pelo ícone da pasta vai até 4 s, porque abrir o conjunto de ícones pela primeira vez passava de 1 s quando todos os testes rodavam juntos.

### Corrigido (revisão do PR)

- `read_pdf`: os fluxos de objetos (ObjStm) de um arquivo dividem um orçamento só, de 64 MiB; antes, o limite de 16 MiB valia para cada fluxo, e um arquivo com milhares de fluxos pequenos que se expandem muito podia usar memória sem fim. Cada fluxo é expandido uma vez, no filtro de leitura do `lopdf`, e o que passa do orçamento fica de fora, como num arquivo danificado. Num arquivo cifrado, que o `lopdf` lê sem o filtro, o orçamento é dividido pelo número de fluxos que o arquivo pode ter; abaixo de 64 KiB para cada um, o arquivo é guardado mas não lido. O nome `/Encrypt` é achado também escrito com `#xx`, como o `lopdf` lê nomes.
- `read_pdf`: um DOI achado no texto das primeiras páginas só é usado quando é o único DOI ali; um segundo é, muito provavelmente, de um artigo citado. `find_dois` (novo) lista todos, cada um uma vez, e segue depois do fim de cada DOI achado, então uma sequência longa de DOIs sem espaço é lida uma vez só.
- XMP: atributos com aspas simples (`prism:doi='…'`) são lidos; a marcação é recusada antes de as entidades serem lidas, então um `&lt;` no título fica como "<"; a busca do ";" de uma entidade olha no máximo 11 bytes, e uma sequência longa de "&" deixa de custar tempo quadrático.
- `split_authors`: "Smith, John and Doe, Jane" vira dois autores; a regra da vírgula vale dentro de cada parte separada por " and ".
- `AttachmentsBar`: enquanto um PDF é salvo ou removido, os botões de todas as linhas ficam travados; antes, uma ação começada em outra linha podia soltar a trava da primeira. Uma resposta que chega depois de a barra (ou o botão "Anexar PDF") sair da tela não avisa nada.
- `PdfDialog`: quando a referência foi criada, o arquivo não pôde ser guardado e a nota não foi para a lixeira (`import_left_notes`), a janela diz qual nota sobrou, com "Abrir nota", e a lista da pasta é lida de novo; antes, aparecia a frase de uma importação de referências.
- Textos: "Adicionar PDF" diz que nada é guardado quando a nota do artigo já tem um PDF dele; "PDF danificado" diz para removê-lo antes de anexá-lo de novo (o mesmo arquivo é recusado enquanto a cópia danificada está no cofre). Nos quatro idiomas.

### Alterado

- Dependência nova, aprovada: `lopdf` 0.47.0 (MIT), sem os recursos padrão; `docs/LICENCAS.md` regenerado.
- `docs/PLANO-DE-MATURIDADE.md`: item 1 da fase 9 e a primeira camada do item 2 feitos.

## [v0.9.2] - 2026-12-02

### Adicionado

- Fase 9, parte C: "Ícone e cor…" no menu de cada pasta (`FolderStyleDialog`). Ícones de quatro conjuntos abertos (Tabler, Phosphor, Lucide e Healthicons, 10.137 ao todo), achados pelo nome ou por 12 temas, com filtro por conjunto; 11 cores de paleta, cada uma com um tom para o tema claro e outro para o escuro, e uma cor livre (`input type=color`), com aviso quando ela quase some na barra lateral. A barra lateral desenha o ícone e a cor de cada pasta (`FolderIcon`).
- Build: `scripts/folder-icons.mjs`, um plugin do Vite que lê os SVG dos pacotes e serve cada conjunto como um módulo virtual (`virtual:folder-icons/<conjunto>`), carregado só quando a janela pede. Só passam formas simples (`path`, `circle`, `rect`, `line`, `polyline`, `polygon`, `ellipse`, `g`) com atributos de desenho; um ícone com qualquer outra coisa fica de fora. Os ícones viram dados e são desenhados como elementos SVG do React, sem HTML em texto. O texto da licença de cada conjunto vai junto com os ícones.
- `qn-store`: colunas `icon` e `color` na tabela `folders` (migração 6). `qn-core`: `folder_style` (`valid_icon`, `valid_color`, a paleta), `Workspace::set_folder_style`, e o ícone e a cor no manifesto sincronizado; uma versão antiga do app que regrava a pasta não apaga o ícone nem a cor, e um valor que esta versão não aceita, vindo de outro aparelho, é ignorado. Comando `folder_set_style`.
- `docs/AVISOS-DE-TERCEIROS.md`, com os créditos dos conjuntos de ícones.

### Corrigido (antes de abrir, na revisão local)

- `folderColor`: um nome que todo objeto tem (`constructor`, `toString`) não é mais tomado por cor da paleta (`isPaletteName`, com `Object.hasOwn`).
- `FolderStyleDialog`: quando um conjunto de ícones falha, a janela continua dizendo "Abrindo os ícones…" enquanto os outros ainda carregam, em vez de anunciar a busca como terminada.
- Migração 6: o teste de um cofre da versão 1 agora tem a tabela `folders`, e confere que a pasta antiga ganha ícone e cor vazios.

### Corrigido (na revisão do PR)

- `Workspace::create_folder`, `rename_folder`, `move_folder` e `set_folder_style`: quando o manifesto não grava a mudança, o store volta a como estava (a pasta nova sai), em vez de ficar com uma pasta, um nome, um lugar ou um estilo que os outros aparelhos não recebem (`save_folder`).
- `FolderStyleDialog`: enquanto o salvamento está a caminho, as cores, a cor livre e os ícones ficam desativados, para o que é salvo ser o que a janela mostra; voltam se o salvamento falhar.
- `FolderIcon`: uma pasta cujo conjunto de ícones falhou ao abrir passa a mostrar o ícone assim que outra tentativa do mesmo conjunto dá certo, sem precisar remontar a linha (`onSetLoaded`).

### Alterado

- Dependências novas, aprovadas: `@tabler/icons` 3.52.0 (MIT), `@phosphor-icons/core` 2.1.1 (MIT), `lucide-static` 1.73.0 (ISC) e `healthicons` 3.1.0 (CC0-1.0); `docs/LICENCAS.md` regenerado.
- `docs/PLANO-DE-MATURIDADE.md`: item 7 da fase 9 concluído.

## [v0.9.1] - 2026-12-02

### Adicionado

- Fase 9, parte B: "Importar referências…" e "Exportar referências…" no menu de cada pasta (`ReferencesDialog`). A importação lê BibTeX, RIS ou CSL-JSON (`qn_cite::detect`/`read`), faz uma nota de texto por referência, com a ficha em CSL-JSON no elemento `csl` da nota, pula o que o cofre já tem (`fingerprint`) e dá a cada nova uma chave de citação que nenhuma outra referência tem. A exportação junta as fichas da pasta no formato escolhido; "Copiar" leva o texto para a área de transferência e "Salvar em Downloads" grava um arquivo novo (`references_save`), com " (2)", " (3)" quando o nome já existe.
- `qn-core`: `Workspace::import_references`, `export_references`, `reference`, `ImportReport`, `ImportError` e os limites `MAX_IMPORT_BYTES` (20 MiB) e `MAX_IMPORT_REFS` (2000); `qn-cite`: `Format`, `detect`, `read`, `write` e `to_csl_item`.

### Corrigido (antes de abrir, na revisão local)

- Uma quebra de linha num título, autor, revista ou resumo não começa mais um bloco novo na nota (título falso, lista numerada), e um ponto no meio do título (".csv", ".box") não vira chamada do Quarkdown; os campos vão para uma linha só e os caracteres especiais do motor são escapados.
- Uma importação que falha no meio desfaz as notas que já tinha feito; uma chave de citação nova não repete a de uma referência que está na lixeira; ler as fichas de uma pasta grande não deixa todas as notas carregadas na memória (`peek_doc`).
- `csl`: arquivo CSL-JSON com BOM (Bloco de Notas do Windows) é lido.
- `save_export`: nome comprido demais é cortado (150 bytes no máximo, sem partir uma letra), nome que o Windows reserva para um aparelho (CON, NUL, COM1, LPT1) ganha `_` na frente, e uma gravação que falha não deixa arquivo pela metade.
- Na janela: arquivo acima de 20 MiB é recusado antes de ser lido, e arquivo que não está em UTF-8 é recusado com uma mensagem que pede para exportar de novo em UTF-8, em vez de entrar com os acentos trocados.

### Corrigido (na revisão do PR)

- `ReferencesDialog`: "Copiar" confere se a janela ainda é a mesma abertura antes de mostrar "Copiado" ou o erro da área de transferência (antes, fechar e abrir de novo enquanto a cópia esperava mostrava o resultado da abertura anterior).
- `ReferencesDialog`: "Copiar" segura o diálogo ocupado até o texto chegar à área de transferência, e o formato fica travado enquanto há exportação em andamento (antes, "Salvar" ou outro formato podiam começar no meio).
- `qn-core::library`: a `citation-key` de um CSL-JSON vira o id da referência antes da escolha de chaves, e o registro guardado leva a chave final; as chaves reservadas incluem a `citation-key` das referências existentes e das que estão na lixeira (antes, duas importações podiam exportar a mesma chave BibTeX).
- `qn-core::library`: quando a importação falha e alguma nota não vai para a lixeira, o erro novo `ImportLeftNotes` diz quantas ficaram (antes a falha do desfazer era engolida); a janela mostra `errors:import_left_notes`.
- `qn-cite::detect`: o RIS é reconhecido pela primeira etiqueta, em qualquer linha, e uma linha "TY  -" dentro de um BibTeX não o torna RIS (antes só as primeiras linhas eram olhadas).
- `qn-core::workspace`: o ponto de chamada sai antes de ler os escapes, então `\.csv` aparece como ".csv" no trecho.
- `backend::windows_device`: COM e LPT com 0 ou com ¹ ² ³, e CONIN$ e CONOUT$, também são nomes reservados.
- `qn-cite::detect`: usa a mesma leitura de etiquetas de `from_ris` (`ris::tagged`, `ris::strict`, `ris::clean`), então um cabeçalho como "UK - based database" antes do TY não impede o reconhecimento (antes, `detect` recusava um arquivo que `from_ris` lia).
- `qn-core::library`: um id que o BibTeX não lê ("a 1") é descartado na importação e ganha uma chave nova, única no cofre (antes, dois desses ids em pastas diferentes exportavam a mesma chave gerada); `qn_cite::unreadable_key` passa a ser público.
- `ImportLeftNotes` leva título e id de cada nota que ficou (`LeftNote`, com o título que a nota tem de fato: vazio se o texto nunca foi gravado). `Msg` ganhou `notes` (`NoteRef`), e o diálogo de importação lista todas essas notas, cada uma com "Abrir"; a lista da pasta é recarregada. A lista fica guardada na área de trabalho, por pasta: abrir uma nota fecha o diálogo, um aviso diz onde estão as outras, e ao reabrir Importar referências elas continuam lá; cada nota sai da lista quando vai para a lixeira. O preenchimento da nota importada passou para `fill_or_trash`.

### Alterado

- `docs/PLANO-DE-MATURIDADE.md`: item 5 da fase 9 concluído.

## [v0.9.0] - 2026-12-02

### Adicionado

- Fase 9, parte A: crate `qn-cite` (sem dependência nova). `Reference` guardada em CSL-JSON, com os campos desconhecidos preservados em `extra`; `from_csl_json`/`to_csl_json`, `from_bibtex`/`to_bibtex` (chaves, aspas, `#`, `@string`, macros de mês, `@comment`/`@preamble`, acentos e escapes do LaTeX) e `from_ris`/`to_ris` (CRLF, SP/EP, SN como ISBN ou ISSN conforme o tipo); `normalize_doi`/`find_doi`; `Name::parse` (forma com vírgula, partículas, nomes institucionais); `fingerprint` (DOI, ou título + ano + primeiro autor; `None` sem título nem DOI, e aí `dedupe` não junta), `dedupe`, `make_key`/`assign_keys` com sufixos `a`, `b`, `c` (as chaves existentes são reservadas antes de gerar as novas).
- Ida e volta (o CSL-JSON guarda tudo; BibTeX e RIS guardam o que têm campo para guardar, e um tipo sem equivalente sai como o mais próximo, sem voltar como subtipo: `article-magazine` vira `@article`): `Kind::from_csl` guarda subtipos do CSL em `Other` e `Kind::base` dá o tipo mais próximo para BibTeX e RIS; `Name` ganhou `particle`, `dropping` e `suffix` (lidos e escritos no CSL; `Name::parse` reconhece partículas e Jr./III nas ordens do BibTeX e do RIS; `sortable` escreve `Família,` para quem só tem sobrenome); palavras-chave com vírgula são unidas com `;`; a data `issued` original volta como foi lida enquanto não muda; BibTeX guarda note, edition, series, chapter, howpublished, urldate, pmid, pmcid, eprint e type em `extra` com os nomes do CSL, distingue `@mastersthesis`, protege palavras com maiúscula no meio, escreve `--` literal como `-{}-`, chaves literais como `\textbraceleft{}`/`\textbraceright{}` e mantém os parágrafos do resumo; RIS guarda N1, ST, AN e ET, classifica SN pelo formato (ISSN ou ISBN, um por linha) e mantém ED como editor em qualquer tipo.

### Corrigido (antes de abrir, na revisão local)

- `bibtex`: acentos aninhados limitados a 16 níveis (antes um arquivo hostil estourava a pilha); mês 0 ou 13 não derruba mais `to_bibtex` (`Date::valid_month`/`valid_day`, também no `iso()` e no DA do RIS); autores separados por `and` entre quebras de linha ou tabulações; chaves contadas como no BibTeX (`{C:\temp\}`); `url` e `doi` sem os escapes do LaTeX, e chaves em URL escritas como `%7B`/`%7D`.
- `ris`: texto fora de um registro e BOM no meio do arquivo são ignorados; `ER -` com um espaço é aceito; uma linha quebrada que começa como "UK - based" continua o campo de cima; AU sem vírgula é uma instituição.
- Segunda revisão local: `bibtex` só pula `\{`/`\}` quando o campo termina num lugar válido (um `\{` solto num resumo não quebra o arquivo, e `{C:\temp\}` continua lido); `year` que não é data ("in press") e o `day`/`date` da BibLaTeX voltam na ida e volta; `keywords` uma por linha; URL quebrada em duas linhas.
- `name`: iniciais sem ponto ("Silva, J R") não são sufixo; "JR"/"SR" só com ponto e romanos só depois do nome.
- `ris`: num arquivo no formato padrão, só TY e ER podem vir soltos (uma linha "CT - guiada" num resumo é texto); tipos PAT, COMP, CASE, STAT, BILL, HEAR, MAP, ART, VIDEO, MPCT, SOUND, MUSIC, PCOMM, ICOMM, SLIDE e STAND; espaços repetidos nos valores; vários N1 juntos, um por linha; "J. Smith" sem vírgula é pessoa.
- `csl`: listas (`"ISSN": [...]`) lidas inteiras; data sem número ("no prelo") guardada e devolvida; `date-parts` vazio cai no `raw`/`literal`.

### Corrigido (na revisão do PR, antes de mesclar)

- `bibtex` limita a expansão de `@string` (1 MiB por valor, 64 MiB por arquivo); `\{`/`\}` não contam ao separar autores; `day` completa a data que já tem mês; `@mastersthesis`/`@phdthesis` com `type` que diria o contrário guardam o tipo em `custom.bibtex-entry` do CSL; `citation-key` do CSL vira a chave do BibTeX; entrada sem nenhum campo sai com `title = {}`; `urldate` também de `accessed.raw`/`literal`; palavras-chave entre chaves quando têm `;`, `,` ou chaves (`split_grouped`/`join_grouped`). `lib`: `fingerprint` só usa DOI válido. `doi`: `find_doi` decodifica `%2F`. `csl`: chave sem par numa palavra-chave ("alpha{; beta") sai escapada (`\{`) dentro das chaves que agrupam a palavra e não divide a lista na volta; fora dessas chaves nada é desescapado, então barras de outro programa (`\\servidor\pasta`) voltam iguais; `Name.extra` guarda `static-ordering`, `comma-suffix` e outras chaves do nome; ano grande demais em `date-parts` cai no `raw`. `ris`: `XX-` sem espaço fora do formato padrão, erro quando não há registro, `EP` sozinho vira a página, `DA` completa o dia de `PY` com o mesmo mês, só N1 vira várias linhas, `PY` com data literal ("in press") na ida e na volta, instituição com vírgula escrita com vírgula no fim.

### Alterado

- `docs/PLANO-DE-MATURIDADE.md`: item 5 da fase 9 passa a usar o `qn-cite` em Rust no lugar do citation-js, com o que já está feito e o que falta.

## [v0.8.0] - 2026-12-02

### Adicionado

- Fase 8 do plano, o portão de abertura: `docs/PORTAO-DE-ABERTURA.md` diz, para cada um dos sete critérios, se já é verdade, qual é a prova e o que falta (4 de 7 cumpridos; faltam os 30 dias de sync na VPS, a medição em três máquinas e a decisão sobre a licença do app).
- `scripts/licencas.py` (só biblioteca padrão do Python) e `scripts/licencas_test.py`: leem as dependências dos dois workspaces Rust (`cargo metadata`), as do frontend que vão para o app (`pnpm licenses list --prod`) e os modelos dos `model.rs`, e geram `docs/LICENCAS.md`. Política: permissivas liberadas, MPL-2.0 marcada, GPL/LGPL/AGPL só no motor, sem licença ou desconhecida recusada. `--check` falha com licença recusada, modelo novo sem revisão ou arquivo desatualizado.
- `scripts/check.sh`: passo "Licenças" depois do frontend, com os testes da política e o `--check`.
- `CONTRIBUTING.md`: seção "IA local em modo de desenvolvimento" (compilar o llama-server, onde ficam os modelos num cofre de teste, variáveis dos testes com modelos reais, nuvem só com servidor falso).

### Alterado

- `docs/PLANO-DE-MATURIDADE.md`: itens 2, 3, 4 e 6 da fase 8 marcados como cumpridos.

## [v0.7.5] - 2026-12-02

### Adicionado

- Capturas da fase 7 em `docs/screenshots/` (18 a 21: colar Mermaid, diagrama no quadro, Organizar, Assistente), feitas no app real e inseridas nos quatro READMEs.

### Corrigido

- `qn-core::workspace`: o título e a prévia de um quadro vêm dos textos ordenados por posição (y, depois x, depois id), sem textos apagados nem vazios; o mais alto dá o nome. Antes valia a ordem do mapa de elementos, e colar um diagrama renomeava o quadro com o rótulo de uma seta.
- `qn-canvas::editor`: `insert_mermaid` procura um lugar livre (`free_spot_for`): se o diagrama no centro da vista encostar em algo, ele entra abaixo de tudo, alinhado à esquerda, a 80 unidades de distância.
- `qn-canvas::mermaid`: uma seta entre fileiras vizinhas cujas caixas são as de fora na sua fileira sai pela lateral e corre numa faixa por fora; os laços de uma caixa para ela mesma abrem espaço para o rótulo; o rótulo de cada seta vai ao lado do seu trecho mais longo (`beside`), do lado de fora das faixas. O teste de legibilidade passa a exigir que nenhum trecho de seta cruze um rótulo. A seta com rótulo criada pelo Organizar (`actions`) usa o mesmo posicionamento.
- `qn-canvas::mermaid`: os rótulos das setas são postos depois de todas as setas (`place_label`): se uma linha qualquer, uma caixa ou outro rótulo estiver no caminho, o rótulo desliza pelo trecho, troca de lado ou vai para outro trecho; se nada couber, é quebrado em duas ou três linhas (`fold`). Cada faixa nova fica por fora das faixas das mesmas fileiras e dos rótulos delas (achado da revisão: o rótulo de uma seta de volta era cruzado pela faixa da seguinte).
- `qn-core::workspace`: `backfill_board_titles` refaz uma vez, ao abrir o cofre, o título e o texto de busca dos quadros salvos com a regra antiga, sem mudar `updated_at`; um quadro que não puder ser lido naquela hora fica numa lista de pendentes e é tentado de novo na próxima abertura (achados da revisão).
- `ui/Segmented`: o anel de foco (`md-focus-ring inward`) fica por dentro do botão, com os cantos externos arredondados, em vez de ser cortado pela borda do grupo.

## [v0.7.4] - 2026-12-02

### Adicionado

- Fase 7 do plano, parte final: a nuvem por escolha explícita, com a chave do próprio usuário. `qn-core::cloud`: a chave da Anthropic e a escolha de usá-la ficam na tabela `meta` do cofre (SQLCipher, sob a Master Key, por aparelho e fora da sincronização). `Workspace::cloud_key` só devolve a chave com a nuvem ligada, em `Zeroizing`; `set_cloud_key` confere o formato (`sk-ant-`, só ASCII visível, de 20 a 256 bytes) e não liga nada; `set_cloud_on(true)` exige chave; `forget_cloud_key` apaga a chave e a escolha.
- `qn-ask::cloud` (recurso `nuvem`): `CloudLlm`, que implementa `Llm` falando HTTP direto com a API de Mensagens da Anthropic, pelo `ureq` que já baixava os modelos (nenhuma dependência nova). Modelo `claude-opus-5-5`, `stream: true`, recurso de reserva (`fallbacks: "default"`, beta `server-side-fallback-2026-07-01`), só HTTPS, `Debug` que esconde a chave. O corpo é lido numa thread à parte e o Parar é conferido a cada 200 ms; largar o receptor fecha a conexão. Só `text_delta` chega à resposta (o raciocínio fica de fora); `max_tokens` e `model_context_window_exceeded` viram `Ended::Cut`; `refusal` é erro mesmo depois de texto; corpo que termina sem `message_stop` é `Unreachable`. `complete_long` soma 16 000 tokens ao limite pedido, porque o raciocínio conta no `max_tokens`. `AskError::Cloud(CloudProblem)` com `KeyRejected`, `NoCredit`, `NotAllowed`, `RateLimited`, `Busy`, `Refused`, `Unreachable` e `Unexpected`, a partir do status HTTP ou do evento `error` do stream.
- Desktop: `Backend::engine` usa a nuvem antes de qualquer modelo local quando ela está ligada, então as cinco funções do modelo a seguem sem mudar. Comandos `cloud_status` (nunca devolve a chave), `cloud_set_key`, `cloud_forget_key` e `cloud_use`; códigos `cloud_key_invalid`, `cloud_key_missing` e os oito de `CloudProblem`. `AskStatus.cloud`. `Backend::use_cloud_maker` para os testes trocarem a Anthropic por um substituto.
- Janela: `CloudPanel` na tela de modelos de **Pergunte às notas** (o que sai do computador, onde fica a chave, campo de senha que se limpa ao guardar, interruptor e **Esquecer a chave**); aviso na conversa com a nuvem ligada; `canAsk` em `lib/jobs.ts` substitui a mesma conta repetida em Traduzir, Assistente, Diagrama e Organizar, que passam a funcionar com a nuvem e sem modelo local. Espaço de frases `cloud`, dez erros novos e os avisos de "sem modelo" mencionando a nuvem, nos quatro idiomas.
- Testes: `qn-core/tests/cloud.rs` (a chave nunca aparece em claro em nenhum arquivo do cofre, nem depois de trancar), sete testes do cliente contra um servidor falso local (texto em pedaços, cabeçalhos e corpo, corte, recusa, status e evento de erro, stream interrompido, Parar antes e durante, só HTTPS), `src-tauri/tests/cloud.rs` (cada função segue a escolha, a chave só sai com a nuvem ligada, a janela nunca lê a chave, cofre trancado, esquecer a chave, cada problema vira o seu código), `CloudPanel.test.tsx` e casos novos em `AskDialog.test.tsx` e `ArrangeDialog.test.tsx`.

### Corrigido

- Plano, fase 13: a promessa de privacidade do link curto cifrado agora vem com a premissa (o servidor entrega a página de abertura sem alteração), no texto da função, no critério de pronto e num risco novo com a defesa em aberto. Achado da revisão do PR #28.
- `CloudPanel`: uma leitura do estado que volta atrasada, depois de uma mudança mais nova, é descartada (cada leitura leva um número, como no `MemoryPanel`), e nada é atualizado depois que o painel fecha. Achados do Kody, com um teste para cada.
- READMEs: a seção do plano contava onze fases; agora conta catorze (0 a 13) e diz que a aba Científico é a fase 9.

## [v0.7.3] - 2026-12-02

### Adicionado

- Fase 13 no plano de maturidade (`docs/PLANO-DE-MATURIDADE.md`): planejador do dia, tarefas, pomodoro, gerador de QR code e encurtador de link (público ou cifrado, com a chave depois do `#`). A inspiração é o OpenTodo, que é AGPL-3.0; a fase segue sala limpa: só as funções e o jeito de usar, descritos com palavras nossas, sem copiar código, texto, ícone, tela ou esquema. Núcleo `qn-planner` em Rust, dados no cofre e no Sync cifrado, sete PRs em ordem, riscos de licença, abuso do encurtador, escopo e dependências novas.
- Só documentação: nenhum código do app mudou nesta versão.

## [v0.7.2] - 2026-12-01

### Adicionado

- Fase 7 do plano, parte C. `qn-canvas::actions` (`parse`, `Action`, `Problem` com `code()`/`line()`): uma linguagem curta de ações soltas para o quadro, uma por linha, sobre uma lista numerada de formas. `connect A B ["rótulo"]` (também com `->`, `→` ou `to`), `align left|center|right|top|middle|bottom A B…` (duas formas ou mais), `distribute horizontal|vertical A B C…` (três ou mais) e `add box|ellipse|diamond "rótulo"` (a forma nova ganha o próximo número, que só as linhas seguintes podem citar). Marcas de lista e aspas curvas são aceitas. Limites: 4 000 caracteres, 20 ações, 40 formas, rótulos de até 120 caracteres. Uma linha que não é ação, um número fora da lista, uma seta de uma forma para ela mesma e um alinhamento com formas de menos são recusados com o número da linha.
- `Editor::shapes` e `Editor::apply_actions` (e `CanvasApp.shapes`/`apply_actions` no wasm): a lista sai em ordem de leitura (de cima para baixo, depois da esquerda para a direita), com as formas selecionadas ou, sem seleção, todas; um grupo conta uma vez (caixa e rótulo são uma forma) e setas, linhas, traços livres e formas travadas ficam de fora. As ações entram numa transação só do histórico: primeiro as formas novas (numa coluna à direita das formas listadas, ou no centro da vista com o quadro vazio), depois alinhar e espaçar na ordem escrita, por último as setas, que ligam as formas onde elas terminaram. Nada muda se uma linha é recusada, se há um arrasto ou um texto sendo editado (`actions_busy`), ou se uma forma da lista sumiu, foi travada ou entrou em outro grupo enquanto o modelo pensava (`actions_gone`).
- `qn-ask::board` (`arrange`, `prompt`, `extract`, `Arranging`): o modelo local recebe só a lista numerada (o tipo de cada forma e as palavras nela, até 60 caracteres por forma) e o pedido da pessoa (até 500 caracteres), na última linha, e devolve as ações. `extract` tira `<think>`, pega o primeiro bloco cercado ou corta a prosa antes e depois das linhas de ação. O leitor do quadro confere; uma resposta recusada volta uma vez com o motivo; a segunda recusa vira `Failed`. Resposta limitada a 512 tokens e 4 000 bytes.
- `Backend::board_arrange(_as)` e o comando `board_arrange(shapes, request, job)`: divide o modelo com a pergunta, a tradução, o diagrama e o assistente (`Job::Arranging`, código `model_busy_arranging`), recusa formas demais (`board_too_many_shapes`), pedido longo (`board_request_too_long`) e pedido sem palavras (`board_nothing`) antes de carregar o modelo, devolve só as ações (`BoardOutcome`) e não grava nada; é o quadro que as aplica, pelo próprio histórico. `board_failed` quando as duas respostas são recusadas. Marcado pela janela, como os outros trabalhos do modelo.
- `ArrangeDialog` (botão **Organizar** na barra do quadro, ícone `auto_awesome_mosaic`): diz a que formas o pedido vale, pede as ações ao modelo, toma a lista de novo na hora de pedir (os números da resposta apontam para essa lista) e as aplica nas mesmas formas, na mesma ordem. Espaço de frases `arrange` e frases novas em `canvas` e `errors` nos quatro idiomas, `api.boardArrange`.
- Testes: `tests/board.rs` (ações conferidas sem gravar nada, duas recusas, recusas antes do modelo, ocupado nos dois sentidos, Parar), testes de `actions.rs`, `editor.rs` e `board.rs`, `ArrangeDialog.test.tsx` e o caminho inteiro em `CanvasEditor.test.tsx`.

### Corrigido (revisão local antes do envio)

- As chaves de frase `too_many`, `actions_too_many` e `actions_too_few` terminavam como formas de plural (`_many`, `_few`) e o i18next as leria como plural; viraram `too_many_shapes`, `actions_too_many_lines` e `actions_too_few_shapes`, e a janela traduz os dois códigos do núcleo para elas.
- A janela lê se há seleção do próprio quadro na hora de listar, não do último desenho da tela; e quando a seleção só tem setas, linhas ou formas travadas, diz que nada do que está selecionado pode ser organizado, em vez de "vale para as 0 formas selecionadas".

### Corrigido (revisão do PR)

- `qn-ask::board`: uma resposta cortada (`Ended::Cut` ou passada do limite de bytes) não é mais usada até onde chegou; vira motivo para pedir de novo, e um segundo corte é falha. Antes, o pedaço válido do começo passava como se fosse a resposta inteira.
- `extract`: só uma seção `<think>` no começo da resposta sai; a mesma marca dentro de um rótulo fica como está. E uma linha de cara de ação que o leitor não conhece (`move 2`, `MOVE 2`, `group 1 3`), sem ponto final de frase, antes ou depois das ações fica para o leitor recusar, em vez de sumir e deixar o resto passar.
- `actions::parse`: `connect` só aceita `A B` ou `A -> B` (ou `→`, `to`), com rótulo opcional no fim; `connect to 1 2` é recusado.
- `actions::plan`: elipse ou losango sem largura ou altura não dá mais coordenada inválida (`boundary_gap` trata a forma achatada como a linha que ela é); `distribute` com formas largas demais para o espaço as põe lado a lado, sem folga e na mesma ordem, em vez de sobrepor ou inverter; só formas que terminam fora do lugar onde começaram são gravadas de novo (a seleção ainda inclui as que foram citadas); e a folga da seta encolhe entre formas próximas, para a seta não sair ao contrário (formas encostadas ou sobrepostas ganham seta de centro a centro).
- `Editor`: o texto escrito com duplo clique numa forma fica no grupo dela, então os dois andam juntos e contam como uma forma só; um texto solto continua sozinho. `shapes()` monta o índice de grupos e o conjunto da seleção uma vez, em vez de uma busca por elemento. Cada forma da lista leva os elementos que tinha (`members`), e `apply_actions` recusa (`actions_gone`) se algum entrou ou saiu do grupo enquanto o modelo pensava, por exemplo um rótulo vindo da sincronização.
- `Backend::board_arrange_as`: a conferência de cofre trancado e de Parar acontece na mesma trava que libera o modelo, sem janela entre as duas.
- Os READMEs prometiam o número da linha quando a segunda resposta também falha; a janela diz que o modelo não conseguiu, sem linha, e o texto agora diz isso.
- `extract`, de novo: uma linha de ação digitada errado com pontuação no fim (`MOVE 2.`, `algn left 1 2!`) também fica para o leitor recusar, assim como uma linha curta de jeito de comando com um número de forma (`move 2 right`); a regra agora olha se, depois da primeira palavra, a maioria dos termos são números de forma, ou se a linha tem até cinco palavras, um número e a primeira palavra toda em minúsculas ou maiúsculas, e não se a linha termina em ponto. Na dúvida, a linha fica: uma recusa custa uma tentativa a mais. Um título que termina em `:` e uma frase que é quase toda palavra continuam saindo.
- `ArrangeDialog`: uma resposta que chega depois de um pedido para trancar o cofre não entra mais no quadro, mesmo antes de a tela sair. `lib/session.ts` conta os pedidos de trancar (`vaultLocks`), `api.vaultLock` marca o pedido antes de chamar o Rust, e a janela compara a contagem de quando pediu com a de quando a resposta chegou.

## [v0.7.1] - 2026-12-01

### Adicionado

- Fase 7 do plano, parte B. `qn-ask::tools` (`Tool`, `write`, `Writing`, `request_line`, `footer`): três ferramentas de texto do modelo local sobre a nota aberta. `summary` resume em poucos pontos, `tasks` lista as ações que a nota pede e `passage` escreve um trecho a partir de um pedido da pessoa (até 400 caracteres, espaços juntados). A nota vai como material, nunca como instrução, e é cortada em 6 000 caracteres como no diagrama. A resposta tem até 1 024 tokens e 6 000 bytes; `<think>` e uma cerca que embrulha a resposta inteira saem; a lista de tarefas aceita só linhas de lista (`-`, `*`, `+`, `1.`, `1)`, com ou sem caixa) e as normaliza para `- [ ] `/`- [x] `, sem repetidas e com no máximo 20; `NONE` vira "nenhuma tarefa"; um bloco de código ou de fórmula aberto é fechado. Uma resposta recusada volta uma vez com o motivo; a segunda recusa vira `Failed`.
- `Backend::note_tool(_as)` e o comando `note_tool(id, tool, request, job)`: divide o modelo com a pergunta, a tradução e o diagrama (`Job::Writing`, código `model_busy_writing`), recusa quadro (`tools_only_text`), nota sem palavras (`tools_nothing`) e pedido ausente ou longo (`tools_request_missing`, `tools_request_too_long`) antes de carregar o modelo, devolve só o rascunho e se a nota foi cortada (`ToolOutcome`) e não grava nada. `tools_no_tasks` e `tools_failed` quando não há o que entregar. Marcado pela janela, como a tradução e o diagrama, e `ask_cancel_job` para só aquele rascunho.
- `Backend::note_tool_save` e o comando `note_tool_save(id, tool, text, locale)`: guarda o rascunho como nota nova na pasta da original, com título que diz de onde veio (`Resumo: …`, `Tarefas: …`, `Trecho: …` nos quatro idiomas) e uma última linha que nomeia a nota de origem e o modelo local. Confere a ferramenta, o idioma, o texto vazio e o tamanho (20 000 bytes), fecha um bloco aberto e desfaz a nota criada se a escrita falhar.
- `ToolsDialog` (botão **Assistente** na barra do editor de texto, ícone `wand_stars`): escolhe a ferramenta, mostra o rascunho, e só então **Inserir na nota** ou **Nota nova**. `editor/insert.ts` (`placeBlock`) põe o rascunho depois da linha do cursor, com linhas em branco, nunca dentro de cerca de código ou bloco `$$`; a inserção é uma transação do CodeMirror (`userEvent: "input.assistant"`) que segue pela fila de edições até o Loro, então um Ctrl+Z a desfaz. Numa nota só de leitura, só **Nota nova**. Espaço de frases `tools` e erros novos nos quatro idiomas, `api.noteTool`, `api.noteToolSave`.
- Testes: `tests/tools.rs` (rascunho sem gravar nada e guardado como nota nova com corpo exato, bloco aberto fechado, entradas conferidas, recusas antes do modelo, pedido levado ao modelo, `NONE` e duas recusas, Parar antes do começo), testes de `qn-ask::tools`, `insert.test.ts`, `ToolsDialog.test.tsx` e a inserção com Ctrl+Z em `DocEditor.test.tsx`.

### Corrigido (revisão local antes do envio)

- `Llm::complete_long` devolve `Ended` (`Whole` ou `Cut`); `RigLlm` lê o `finish_reason` do servidor (`stream.finish()`), e uma resposta parada por `max_tokens` (`length`) vira `Cut`. As ferramentas de texto tratam `Cut` como corte: a última linha, que pode estar pela metade, sai. Antes, só o limite de 6 000 bytes do app marcava o corte, e uma tarefa cortada no meio entrava na lista como se estivesse inteira.
- `qn-ask::tools`: a nota vai entre `<note>` e `</note>`, com qualquer `<note`/`</note` escrito dentro dela neutralizado (`&lt;`), e os três prompts dizem que só o `Request:` depois de `</note>` vem da pessoa. Antes, uma nota com uma linha `Request: …` podia se passar por pedido. Uma resposta cortada que abriu uma cerca em volta de si (```` ``` ````, `markdown`, `md`, `text`) e não chegou a fechá-la perde essa primeira linha, em vez de virar um bloco de código inteiro. Saiu um fechamento de bloco na lista de tarefas que nunca rodava, e o teste de corte no meio de um caractere passou a cortar de fato dentro de um.
- `editor/insert.ts` segue os blocos como a tradução (`Blocks`): cerca aberta dentro de citação acaba com a citação, cerca aberta logo depois da marca de um item de lista acaba com o item, `$$$` fecha na linha que começa com `$$$` (com id), e ```` ```npm i``` ```` no começo da linha é código em linha, não cerca. O rascunho também não entra entre as linhas de uma tabela, de uma citação, de um item de lista ou do corpo indentado de uma chamada.
- `note_tool_save` recusa quadro (`tools_only_text`) e nota na lixeira (`tools_in_trash`, frase nova nos quatro idiomas), como a janela já fazia; `note_tool` também recusa nota na lixeira antes de carregar o modelo.

### Corrigido (revisão do PR)

- `DocEditor`: os botões **Assistente** e **Traduzir nota** esperam a última edição chegar ao cofre antes de agir; se outra nota abrir (ou o editor fechar) nesse meio-tempo, o clique é descartado. Antes, a janela do assistente podia abrir, ou a tradução começar, sobre a nota recém-aberta.

## [v0.7.0] - 2026-12-01

### Adicionado

- Fase 7 do plano, parte A. `qn-canvas::mermaid` (`parse`, `layout`, `Problem` com `code()`/`line()`): lê fluxogramas Mermaid (`flowchart`/`graph`, direções TD/TB/BT/LR/RL, formas de caixa, losango, círculo e outras, setas com rótulo, linhas pontilhadas e grossas), ignora estilos, classes e molduras de subgrafo, recusa outros tipos de diagrama e qualquer linha que não entende com o número da linha, e limita o texto a 20 000 bytes, 60 caixas, 120 setas e rótulos de 120 caracteres. O resultado é arrumado em camadas e vira retângulos, losangos, elipses, textos e setas presas às caixas.
- `Editor::insert_mermaid` e `CanvasApp.insert_mermaid` (wasm): insere o diagrama selecionado, numa transação só do histórico, e as mudanças seguem pelo `take_changes`/`canvas_apply` até o Loro, como qualquer edição; um Ctrl+Z desfaz tudo.
- `qn-ask::diagram` (`draw`, `Drawing`, `note_text`, `drawable`, `extract`): o modelo local recebe a nota (até 6 000 caracteres, cortada em fim de linha) e devolve um bloco Mermaid; `extract` tira `<think>` e acha o bloco; o leitor do quadro confere; uma resposta recusada volta uma vez com o motivo e o texto anterior; a segunda recusa vira `Failed`. Resposta limitada a 8 000 bytes.
- `Backend::note_diagram` e o comando `note_diagram(id)`: admitido sob o lock do cofre, divide o modelo com a pergunta e a tradução (`Job::Drawing`, código `model_busy_drawing`), recusa quadro (`diagram_only_text`) e nota sem palavras (`diagram_nothing`) antes de carregar o modelo, e devolve só o Mermaid e se a nota foi cortada (`DiagramOutcome`); nada é gravado no cofre por ele. Como a tradução da v0.6.3, leva a marca da janela (`note_diagram_as`, `job` no comando), e `ask_cancel_job` só para aquele esboço; a marca vem de um contador único para as duas janelas (`lib/jobs.ts`). Erro `diagram_failed` quando as duas respostas são recusadas.
- `DiagramDialog` (botão **Diagrama** na barra do quadro), espaço de frases `diagram` e frases novas em `canvas` e `errors` nos quatro idiomas, `api.noteDiagram`, ícone `account_tree`.
- Testes: `tests/diagram.rs` (nota vira fluxograma sem gravar nada, duas recusas, recusas antes do modelo, ocupado nos dois sentidos, Parar), testes de `mermaid.rs`, `editor.rs` e `diagram.rs`, `DiagramDialog.test.tsx` e o caminho colado em `CanvasEditor.test.tsx`.

### Corrigido (revisão local antes do envio)

- `mermaid::layout`: `place` devolve também as faixas de cada camada (`Frame`, `Row`), e `Router::route` traça as setas. Só a seta para a camada seguinte é reta (e só a primeira entre um par de caixas); seta para trás, que pula camadas ou repete um par sai pela faixa vazia ao lado da caixa, corre por uma pista além da caixa mais larga das camadas do meio (pistas reaproveitadas quando os trechos não se cruzam) e entra pela faixa ao lado do alvo. Antes, `A→B` e `B→A` ficavam uma sobre a outra e uma volta `C→A` cruzava `B` e seu rótulo, inclusive no exemplo dado ao modelo. O rótulo da seta fica no meio do trecho mais longo (`arrow_mid`). Teste de propriedade: nenhuma seta cruza uma caixa que não é ponta sua, nenhuma fica sobre outra, nenhum rótulo cai dentro de caixa, em TD, LR, BT e RL.
- `mermaid::parse`: `--texto-->` e `==texto==>` sem espaços viram rótulo (`label_run`), em vez de criar uma caixa `opcional` ou recusar `A--sim-->B`; uma cerca ```` ```mermaid ```` e um bloco `---` de configurações no começo são pulados com os números de linha mantidos; rótulo vazio (`A[""]`) volta a ser o id; um `end` sem subgrafo aberto é erro de sintaxe; `split_statements` não deixa a profundidade ficar negativa no `]` da forma `>`, então `A>flag] --> B[a;b]` é lido.
- `Editor::insert_mermaid` devolve `Problem::Busy` (`diagram_busy`, frase nova nos quatro idiomas) no meio de um gesto ou de um texto sendo digitado, em vez de `Ok(0)`, que fechava a janela e jogava fora o Mermaid do modelo.
- **Parar**: `DiagramDialog` guarda que foi apertado e não põe no quadro um diagrama que chega depois; `AskState::early_stop` guarda por 5 s um `ask_cancel_job` que chegou antes de a tradução ou o diagrama com aquela marca tomar o modelo, e o trabalho termina como cancelado sem chamar o modelo.
- `Llm::complete_long(max_tokens, …)` (`RigLlm` manda o limite ao servidor) e `diagram::REPLY_TOKENS = 1024`: o esboço tinha os 512 tokens de uma resposta, e um fluxograma maior era cortado no meio e recusado duas vezes.

### Corrigido (revisão do CodeRabbit no PR #25)

- `Engine` (desktop) não repassava `complete_long`, então o esboço do app usava os 512 tokens de uma resposta e o `REPLY_TOKENS` só valia nos testes. `Llm::complete_long` deixou de ter implementação padrão: todo `Llm`, embrulho ou dublê de teste, diz o que faz com o limite, e o compilador barra um embrulho que esqueça. O teste do `RigLlm` lê a requisição inteira pelo `Content-Length` e compara `max_tokens` como número.
- `AskState::stopped_before_start`: uma parada antecipada para outra marca fica guardada (dentro dos 5 s) em vez de ser gasta pelo trabalho que passou antes.
- `diagram::extract` e `mermaid::parse`: a cerca fecha só numa linha com a mesma marca (`` ` `` ou `~`), pelo menos do mesmo tamanho e nada mais (`fence_open`, `fence_closes`); três crases num rótulo não cortam mais o bloco, e um ```` ``` ```` dentro de uma cerca de quatro é erro, não o fim do texto.
- `mermaid::parse`: subgrafo sem `end` é `Problem::Unclosed { line }` (`diagram_unclosed`, frase nova nos quatro idiomas); seta para o nome de um subgrafo, antes ou depois de declarado, é recusada em vez de virar caixa solta (`subgraph_id`); `split_statements` trata o `>` logo após um id como abertura de bandeira, então `A>sim; não]` mantém o `;`; o rótulo final de cada caixa, inclusive o id que fica no lugar de um rótulo ausente ou vazio, respeita `MAX_LABEL`, com a linha que o deu. Limites documentados em bytes (`MAX_INPUT` de 20 000 e resposta de 8 000, `REPLY_BYTES`).
- `Router::route`: a segunda seta entre caixas de camadas vizinhas cruza a faixa em dois pontos afastados em vez de ir e voltar pelo mesmo traço; voltas repetidas na mesma caixa ficam uma por fora da outra (`loops`). O teste de legibilidade passou a recusar seta que passa duas vezes pelo mesmo ponto.
- `Editor`: Esc ou troca de ferramenta no meio de um gesto desfaz o que ele tinha mudado (`abandon_gesture`), e `insert_mermaid` recusa com `Busy` enquanto houver mudança fora de um passo do histórico; antes, o retângulo largado com Esc entrava no passo do diagrama e o Ctrl+Z levava os dois. Diagrama que não cabe nem no zoom mínimo abre no começo do fluxo (`show_start`).
- `DiagramDialog`: o aviso de nota cortada acompanha o texto do modelo quando o quadro o recusa e ele entra na segunda tentativa; some se o campo for esvaziado para outro texto.
- READMEs: depois de duas respostas recusadas a janela não põe nada no quadro (não mostrava o texto, como diziam).

## [v0.6.3] - 2026-12-01

### Corrigido

- Revisão do CodeRabbit depois do PR #22. `Blocks` reconhece uma cerca de código ou fórmula logo depois da marca de um item de lista (`- ~~~rust`, `1. $$`) e a prende ao item: ela fecha no item e acaba quando uma linha volta para a esquerda das palavras do item (`list_item`, `Step::ItemOpen`); `closing_line` fecha uma cerca dessas recuada até o item. Antes, o código ia para o modelo, o fechamento era lido como abertura e o texto depois ficava sem tradução.
- `marks` aceita só a marca escrita do jeito canônico: `⟦01⟧` ou `⟦+1⟧` liam como 1 na contagem, mas não onde o par do link é procurado pelo texto, e a restauração podia virar o link do avesso (`See ](u)the site[`).
- `fits` recusa uma resposta só de marcas para uma linha que tinha palavras (o texto sumia com `kept = 0`); a resposta cai na nova tentativa e, se preciso, a linha fica no original e é contada.
- `fits` compara as marcas de cada célula de tabela (`cell_marks`), não só o total da linha: código levado para outra célula muda de coluna e a resposta é recusada; espaços e palavras dentro da célula podem mudar. A conferência recebe o `Protected` inteiro (`ask`, `one`), que sabe quais marcas são barras (`Protected::is_bar`).
- `Brackets` (índice de parênteses feito uma vez e varreduras de colchetes guardadas) substitui `link_close` e `paren_end`: uma linha com 50 000 `[` sem `]`, ou com `[a](` repetido, era relida a cada colchete (16 s no teste); agora é lida poucas vezes, com escapes e código em linha tratados como antes.
- O teste de junção em chinês devolvia cada pedaço igual, então a tradução caía no original e o teste passava mesmo se a junção pusesse espaço; agora cada pedaço volta com um texto chinês diferente e o teste confere a junção exata e `kept == 0`.
- Janela: `loadNotes` numera cada leitura da lista e só mostra o resultado se o lugar ainda é o mesmo (`placeRef`, atualizado na hora por `go`) e nenhuma leitura mais nova já foi mostrada; devolve se a lista na tela é a dela. Uma lista recarregada depois da tradução não cobre mais a pasta escolhida no meio. Vindo de uma busca, o aviso só diz que abriu a nota nova depois que a lista de todas as notas carregou; se falhar, diz que ela está na lista.
- **Parar** na janela de tradução para só aquela tradução: o diálogo marca cada uma com um número (`job`), `note_translate` o recebe (`Backend::note_translate_as`) e `ask_cancel` com esse número (`Backend::ask_cancel_job`) só para o trabalho que ainda tem essa marca. Um **Parar** que chega depois de a tradução acabar não cancela mais uma pergunta que tomou o modelo nesse meio-tempo. Sem número, `ask_cancel` continua parando o que estiver rodando (o botão de **Pergunte às notas**).

## [v0.6.2] - 2026-12-01

### Adicionado

- Capturas `15-escolher-idioma.png`, `16-app-em-chines.png` e `17-traduzir-nota.png` em `docs/screenshots/`, na seção "O app funcionando" dos quatro READMEs, fechando a fase 6.

## [v0.6.1] - 2026-12-01

### Adicionado

- Fase 6 do plano, tradução de notas no aparelho. `qn-ask::translate` (`translate`, `Target`, `Translated`): a nota é dividida em linhas; marcas de bloco (`#`, `- `, `- [ ] `, `> `, `1. `, recuo) ficam fora do texto enviado; blocos cercados, `$$`, chamadas de bloco (`.nome`), regras de tabela, links de referência e código recuado fora de corpo de chamada ou de lista ficam como estão; código em linha, `$…$` (regra do Pandoc, sem pegar dinheiro), chamadas em linha com argumentos, endereços de links, URLs, tags HTML, escapes e barras de tabela viram marcas `⟦n⟧`. Até 24 linhas e 600 caracteres por chamada (cabem nos 512 tokens de resposta), e linhas em branco, código e fórmulas não cortam o grupo, para o modelo ver o título junto do texto; linha maior é cortada em fim de frase e juntada com espaço (sem espaço no chinês). Cada resposta é conferida (mesmo número de linhas, cada marca exatamente uma vez, nenhuma inventada, cerca de código tirada); falhou, mais uma tentativa, depois linha por linha; uma linha que volta igual é pedida de novo sozinha, com uma instrução que diz que ela não foi traduzida; o que ainda falha fica no original e é contado (`kept`). Erro do modelo para a tradução inteira.
- `Backend::note_translate` e o comando `note_translate(id, target)`: admitido sob o lock do cofre como a pergunta, divide o `asking` com "Pergunte às notas" (um trabalho por vez; `ask_cancel` para qualquer um), lê a nota, usa o mesmo `engine()`, avisa o andamento por `AskEvent::Traduzindo { feito, total }` só enquanto dura a sessão, e cria a nota nova na pasta da original com a linha `Target::footer` no fim. Devolve só o id e `kept` (`TranslateOutcome`).
- Códigos `model_busy_translating`, `model_busy_answering`, `translate_only_text`, `translate_nothing` e `translate_failed`, com frases nos quatro idiomas.
- `TranslateDialog` e `TranslateButton` (barra do editor de texto), espaço de frases `translate`, `api.noteTranslate`. O diálogo para a tradução quando sai da tela e não atualiza estado depois disso; `useStamp` (`lib/stamp.ts`) impede que a seleção da nota nova, feita depois de recarregar a lista, desfaça uma escolha mais recente.
- `crates/qn-ask/tests/traducao.rs` e o passo da CI que traduz uma nota de teste com o Qwen3 1.7B real para inglês, espanhol e chinês e confere linhas, marcas, partes protegidas e o idioma de chegada (palavras em inglês e em espanhol; pelo menos 10 caracteres chineses).

### Corrigido

- Revisão do CodeRabbit no PR #22. `Blocks` acompanha blocos cercados, `$$$` (fecha na próxima linha que começa com `$$$`, com ou sem id, como no motor) e `$$` também dentro de citações: a cerca pertence à profundidade de citação em que abriu, fecha só nela e acaba com a citação. Um bloco aberto na margem (recuo < 2, fora de citação) encerra o corpo de item de lista.
- `protect`: `$ x $` com espaço nas duas pontas, como `inline.rs` do motor; os lugares de fechamento de `$` são achados uma vez (`Dollars`), sem reler o resto da linha a cada preço; chamada entre chaves (`{.text {2} script:{sub}}`) vira uma marca só; o `[` ou `![` de um link e o `](endereço)` com o `]` viram marcas próprias, e o par (`Pair`) exige na resposta a abertura antes do fechamento e texto entre eles quando havia.
- A conferência compara as marcas linha a linha (não só o total do grupo) e recusa linha cujo número de `|` sem escape mudou. `hard_split` corta antes de uma marca que passaria do limite. Linha de prosa com ⟦ ou ⟧ literal conta em `lines` e `kept` (`Item::Stuck`/`Seg::Stuck`).
- `translate::translatable` deixa `note_translate` devolver `translate_nothing` sem carregar nem exigir modelo; `translate::closing_line` fecha uma cerca ou fórmula aberta no fim antes do `---` e do rodapé; o ponto sem volta do salvamento confere o pedido de parar sob o mesmo lock de `ask_cancel` e troca a bandeira, então um **Parar** antes dele não cria nota e um depois não deixa nota pela metade.
- `start_engine` anuncia `Carregando` por `publish` (preso à sessão) e não segue se a sessão acabou. O botão de traduzir espera a fila de edições (`EditQueue::flush`) antes de abrir a tradução. Os testes com o modelo que espera usam `recv_timeout` e dizem qual sinal não chegou.
- README: um pedido feito com o modelo ocupado é recusado, não entra em fila.
- CI com o modelo real: pedido em inglês para escrever em chinês, o Qwen3 1.7B devolvia a nota em português (7 de 9 linhas mantidas). `translate::system` e a instrução de insistir agora vão em chinês para `Target::ZhCn`; os outros idiomas mantêm a instrução em inglês. O teste real passa a traduzir também para espanhol e mostra cada chamada (o que foi enviado e o que voltou).
- `Protected::pad_cells`: cada célula de tabela volta com os espaços que tinha ao lado das barras, mesmo quando o modelo os tira ou acrescenta. O aviso de linhas mantidas (`done_kept`) diz "iguais ao original" nos quatro idiomas, porque uma palavra igual nas duas línguas também volta igual.
- Revisão local antes da CI (CodeRabbit sem cota no mês). `fence_of`: uma sequência de crases com outra crase depois na linha é código em linha, não cerca (CommonMark 4.5). O endereço solto em `protect` só termina num `)` sem `(` aberto dentro dele. `split_mark` reconhece `+ [X] `. `is_tag`: entre `<` e `>` sem espaço é tag ou autolink; com espaço, só um nome de tag seguido de atributos com `=` ou de `/`, então `a<b e c>d` é texto. `is_block_call` exige nome em minúscula e nada depois da chamada (`call_end`), então `.NET é uma plataforma` é traduzida. `is_reference` exige um só endereço e, no máximo, um título entre aspas ou parênteses. `Target::footer` usa "sem título"/"Untitled"/"Sin título"/"无标题" quando a nota não tem título.
- Janela: o andamento mostra a parte em curso (`feito + 1`, no máximo o total), não "parte 0 de N". `doneNotice`: o aviso diz que abriu a nota nova só quando abriu; se outra nota ou lugar foi escolhido no meio, diz que ela está na lista (`saved`, `saved_kept`, nos quatro idiomas). `note_translate` avisa a sincronização (`poke`) também quando salvar o texto falha e a nota é removida.
- Segunda revisão local. `is_tag` aceita, depois do nome, só atributos `nome=valor`, `nome="…"` ou da lista dos que o HTML escreve sem valor (`open`, `controls`, `disabled`…), então `<details open>` fica protegida e `x<y e z=0 então w>1` é texto. `call_end` segue chamadas encadeadas (`::multiply {3}`), e `is_block_call` aceita um argumento cuja chave fecha numa linha seguinte. Nota de rodapé: `[^nota]` vira marca em `protect` e `[^nota]: ` faz parte da marca da linha (`split_mark`). `is_reference` exige um endereço com `/`, `:`, `.`, `#` ou entre `<>` e aceita aspas escapadas no título. `loadNotes` diz se a lista foi lida; se falhou, o aviso não diz que abriu a nota nova.

## [v0.6.0] - 2026-12-01

### Adicionado

- Fase 6 do plano, interface em quatro idiomas (pt-BR, en, es, zh-CN). Módulo próprio `apps/desktop/src/i18n` (`useT`, `t`, `tr`, `fmt`, `setLocale`), sem dependência nova: frases em JSON no formato i18next v4 (`locales/<idioma>/<espaço>.json`), `{{variável}}`, plurais por `Intl.PluralRules`, datas, números e listas por `Intl`. A escolha fica no Rust, em `idioma.json` na pasta do cofre (fora do banco cifrado) (comandos `locale_get` e `locale_set`, módulo `locale.rs`), porque o web view não guarda nada; sem ela, o idioma do sistema, ou inglês.
- `LanguageMenu` (botão **Idioma**) na barra lateral e na tela do cofre; trocar re-renderiza a interface sem reiniciar e muda `document.documentElement.lang`.
- `msg::Msg` no desktop (`code`, `params`, `cause`): erros e avisos do Rust saem como códigos estáveis, e `messageText` os traduz pelo espaço `errors`. Código sem frase vira `errors:unknown` com o detalhe.
- `scripts/i18n-check.mjs` (`pnpm lint`, roda no `check.sh`): frase solta em JSX ou em atributo, chaves iguais nos quatro idiomas, mesmos `{{…}}`, chave sem uso e código do Rust sem frase.

### Mudado

- `user_error`, `PasswordCheckDto` (`problem`, `hint`), `SyncInfo.error`, os erros de voz, microfone, modelos de sentido e Pergunte às notas passam a ser `Msg` em vez de frases em português. `qn-core::password` devolve a dica como código.
- Nomes e notas dos modelos de voz e de pergunta vêm das frases pelo id do modelo, com o texto do Rust como reserva.
- A resposta de "Lembre que …" volta só com o fato (`remembered`); a janela monta a frase.

### Corrigido (revisão do PR #21)

- O idioma não fica mais no `localStorage` (barrado pela regra `qn-webview-guarda-dados` do Semgrep): `keepLocaleWith` entrega a escolha ao Rust (`locale.rs`, `locale_get`/`locale_set`), e `restoreLocale` a aplica antes do primeiro quadro.
- `Msg::number`: `count` vai como número JSON (`Value::Number`), então `too_many_attempts_*` escolhe a forma plural em vez de mostrar a chave.
- `Vault.tsx` guarda o erro e o traduz ao desenhar, acompanhando a troca de idioma na mesma tela.
- Evento `AskEvent::Lembrado { fato }` no lugar de `Texto` para "Lembre que …": a janela mostra "Vou lembrar disso:" desde o início.
- `download_cause` (voz, sentido, pergunta): soma de verificação vira `model_checksum`; o resto, `download_interrupted` com o detalhe, em vez de `internal`. `share_role_unknown` mostra `{{role}}`.
- `i18n-check.mjs`: ramos de `?:`/`&&` em atributos de texto, `label:`/`title:` em objetos, mais atributos (`confirm`, `body`, `message`, `tooltip`…); chaves do quadro como `canvas:tool_*`, para a checagem de chave sem uso valer no espaço `canvas`.
- Chave sem uso: uma chave montada vira um padrão com todas as partes fixas (`templateKeyPattern` em `scripts/i18n-keys.mjs`), não só o começo; `ask:model_${slug}_note` não cobre mais `ask:model_qualquer_coisa` (Kody).
- `formatWhen` (lista de notas) reaproveita dois `Intl.DateTimeFormat` por idioma em vez de criar um por nota a cada desenho (Kody).
- `restoreSavedLocale`: a janela abre mesmo se `locale_get` não responder (espera de no máximo 300 ms); um idioma salvo que chega depois só vale se ninguém escolheu outro nesse meio-tempo (Kody).
- Gravação do idioma com um só ponto de ordem, no Rust: cada página da janela recebe do Rust um número próprio (`locale_epoch`, sempre maior que o das páginas anteriores na mesma execução, sem depender do relógio) e cada escolha leva também a sua posição na página (`seq`); `set_locale` segura um único lock sobre a conferência e a gravação inteira e só aceita uma escolha que fique acima da última gravada, então uma gravação antiga e lenta que chega depois de uma nova é descartada, e atrasar o relógio não faz o app descartar escolhas novas. O arquivo novo vai para `idioma.json.novo` e substitui o antigo num `rename`; se algum passo falhar, o arquivo lateral é apagado. Sai a fila com prazo de 3 s e a regravação de `newest`, que deixavam duas gravações se sobreporem (Kody).
- `AskDialog`: os eventos `fontes`/`texto`/`lembrado` só valem para a pergunta da vez (`streaming`), não para uma anterior ao fechar e reabrir ou trocar de conversa (Kody).

## [v0.5.0] - 2026-12-01

### Adicionado

- Fase 5 do plano, memória do assistente. `NoteKind::Chat` e `NoteKind::Memory` em `qn-store`, fora de `notes()`, `trashed()`, da busca FTS, dos trechos e do índice de sentido (`unindex`). Versões antigas leem um tipo desconhecido como `doc`.
- `qn-core::memory`: `remember`, `facts`, `edit_fact` (apaga a nota e cria outra), `forget_fact`, `start_chat`, `chat`, `chats`, `add_chat_message` (uma chave `NNNNNN-uuid` por mensagem no mapa CRDT) e `delete_chat`. `Workspace::erase_note` apaga sem passar pela lixeira, e `purge_note` passa a usá-lo.
- `qn-ask::prompt::Context` e `answer_with`: lembranças (até 20) e as três últimas perguntas (respostas sem `[n]`, cortadas em 600 caracteres) vão antes dos trechos, com as regras 6 e 7 no `SYSTEM`. Sem trecho, o modelo continua sem ser chamado.
- Desktop: `ask_question` recebe a conversa e devolve o id; comandos `ask_conversations`, `ask_conversation`, `ask_delete_conversation`, `memory_list`, `memory_add`, `memory_edit` e `memory_delete`. "Lembre que …" (e em inglês e espanhol) guarda sem chamar o modelo.
- `AskDialog` mostra a conversa, retoma a última ao abrir e ganha **Nova conversa**, **Conversas** e **Lembranças** (`MemoryPanel`, com confirmação antes de esquecer).

### Mudado

- `share_note` recusa conversas e lembranças.

### Corrigido (revisão do PR #20)

- `edit_fact` grava a lembrança nova antes de apagar a antiga, e funciona com a lista cheia.
- `erase_note` grava a remoção no manifesto antes de apagar a linha local, então uma falha deixa a nota para tentar de novo.
- `project_manifest` corrige o tipo de uma linha guardada como `doc` por versão antiga quando o manifesto diz `chat` ou `memory`, e tira ela do FTS e dos vetores.
- `add_chat_messages` grava pergunta e resposta juntas (tudo ou nada); a resposta é cortada em `MAX_MESSAGE_CHARS` antes de salvar.
- "Lembre que …" confere a sessão e grava sob a mesma trava do cofre.
- `AskDialog`: Conversas e Lembranças sem modelo; cargas de conversa antigas descartadas por geração; lista vazia ao reabrir limpa a tela.
- `MemoryPanel`: leituras antigas da lista descartadas; falha ao esquecer mantém a confirmação.
- `AskDialog`: histórico de uma conversa visível sem modelo; apagar o modelo escolhido sai da tela de modelos; excluir uma conversa ainda carregando descarta a carga, em qualquer ordem de conclusão.
- `add_chat_messages` grava todas as mensagens numa só atualização e descarta a cópia em memória se a gravação falhar; `write_manifest` relê o manifesto do armazenamento quando não consegue gravar, para a nova tentativa refazer a mudança; ao abrir o cofre, `retype_from_manifest` corrige o tipo de conversas e lembranças guardadas como nota.
- Se gravar o manifesto e relê-lo falharem juntos, `write_manifest` não faz nova mudança até conseguir reler (`manifest_stale`).
- A compactação depois de uma mudança já gravada (no manifesto e nas notas) virou arrumação: se falhar, a mudança não é dada como perdida e a próxima tenta de novo. `add_chat_messages` dá as mensagens como guardadas assim que a atualização é gravada, mesmo se refazer o título falhar.
- `edit_fact` troca a antiga pela nova numa única mudança do manifesto (`write_fact(text, Some(id))`): antes dela, uma falha tira a nova sem nova escrita no manifesto (`drop_unlisted`); depois dela, apagar a linha antiga é arrumação, e a edição retorna Ok mesmo se essa limpeza falhar (antes devolvia erro, e tentar de novo duplicava a lembrança). `facts()` e o limite contam só lembranças listadas no manifesto, e ao abrir o cofre `drop_unlisted_memories` apaga linhas de lembrança que ele não lista.
- `create_note` desfaz a linha, a chave e o documento quando o manifesto não aceita a nota nova (`make_note` + `mirror_note`).
- Chaves de mensagens de conversa: `{contagem}-{lote}-{posição}` (`message_keys`), então dois aparelhos que respondem no mesmo ponto antes de sincronizar guardam as duas trocas, cada pergunta junto da sua resposta.
- `ask_in`: gravar na conversa é à parte da resposta (`keep_exchange`); se falhar, a resposta e a lembrança salva voltam com `conversation` vazio, e uma conversa recém-criada vazia é apagada. A janela avisa que a resposta não foi guardada na conversa.
- `AskDialog`: a lista de conversas descarta leituras antigas (gerações próprias); a resposta de uma pergunta feita antes de trocar de conversa ou reabrir a janela é ignorada; quando a resposta abre uma conversa nova (a mostrada foi apagada em outro aparelho), as trocas antigas saem da tela.
- `MemoryPanel`: uma mudança que falha relê a lista mantendo o erro; depois de fechado, nada mais é lido nem mostrado, e quem pediu a mudança não mexe mais na tela.
- Conversa nova: `start_chat_with` grava as primeiras mensagens antes de listar a conversa no manifesto; uma falha a tira sem escrita no manifesto (`drop_unlisted`). `chats()` e `chat()` só mostram conversas listadas, e ao abrir o cofre linhas de conversa fora do manifesto são apagadas como as de lembrança. `keep_exchange` usa `start_chat_with` e não precisa mais apagar uma conversa vazia. O resumo devolvido é montado das mensagens guardadas (`chat_title_and_excerpt`, o mesmo cálculo do resumo da lista), sem reler a lista, então uma leitura que falha depois não dá como perdida uma conversa que existe.
- `remember_request` devolve `None` para texto que termina em `?` ou `？`: "Lembra que dia é a consulta?" vai ao modelo. Na janela de perguntas, uma resposta não guardada leva `unsaved` ao subir para o histórico e mostra o aviso ali.
- `write_manifest`: se gravar a mudança e reler o manifesto falharem juntos, a cópia em memória volta ao estado de antes da mudança (`Manifest::at`), o mesmo que o armazenamento guarda; `write_fact` só tira a lembrança nova se o manifesto não a lista.
- `qn-store` ganha o recurso `test-faults` (só para testes) para simular falhas de gravação.

## [v0.4.3] - 2026-12-01

### Mudado

- `docs/screenshots/01` a `14` refeitas com a interface em Material Web.
- `ui.css`: linhas, segmentos e abas escolhidos usam `--qn-selected` (14% de `primary` sobre `surface`) e `--qn-on-selected` (`on-surface`) no lugar de `secondary-container`.
- `Sidebar`: as ferramentas saem da linha do título para um grupo próprio (`role="group"`, "Ferramentas").

### Corrigido

- `Workspace`: a grade ganha `gridTemplateRows: minmax(0, 1fr)`, para a linha não crescer com a nota e empurrar o rodapé da barra lateral para fora da janela.
- `Tabs`: o `change` do `md-tabs` é cancelado e o índice ativo é ressincronizado com o valor do pai num microtask, porque o `md-tabs` marca a aba nova antes de avisar.
- `.qn-alert-info` passa a usar `secondary` (índigo) em vez de `primary`, que no esquema da marca fica perto do vermelho de erro.
- `md-tabs` com `--md-primary-tab-container-color: transparent`, para herdar a cor do diálogo ou painel.
- `vite.config.ts`: `test.css.include` processa só `src/ui/ui.css`, lido em `selection.test.ts` para checar contraste.

## [v0.4.2] - 2026-12-01

### Adicionado

- `src/ui/Feedback.tsx`: Tooltip, Snackbar, Alert e Badge próprios sobre os tokens `--md-sys-*`, com `DarkContext` e `useDark` no lugar do tema do MUI. O Tooltip abre também pelo foco do teclado e fecha com Esc; o Snackbar pausa o tempo enquanto o mouse ou o foco está sobre ele.
- Classes utilitárias em `ui.css` para texto (`qn-text`, `qn-small`, `qn-caption`, `qn-muted`) e layout (`qn-stack`, `qn-row-flex`, `qn-paper`, `qn-outline`).

### Mudado

- Fase 12 do plano, parte 2: Box, Stack, Typography, Paper e as props `sx` viram elementos HTML com `style` e classes sobre os tokens do Material 3. `App` deixa o `ThemeProvider` e o `CssBaseline`; o `styles.css` já tinha a base.
- Bundle de produção (gzip, JS + CSS): 517,9 kB na main, 510,4 kB agora. O CSS cresce 3 kB e o JS cai 10,6 kB.

### Removido

- `@mui/material`, `@emotion/react`, `@emotion/styled` e `src/theme.ts`.

### Corrigido

- Os mocks de `render` em `Sync.test.tsx` e `DocEditor.test.tsx` passam a trazer o campo `css`, como o tipo `Rendered` exige; sem ele, `safeEngineCss` quebrava quando a resposta chegava antes do fim do teste.
- `ContactName` (em `TrustDialog`) acompanha o nome salvo durante a renderização, não num `useEffect`: o efeito também rodava na montagem e podia apagar o que foi digitado antes dele, o que deixava instável o teste "names a contact in the contacts screen".
- `Snackbar` acompanha o ponteiro e o foco separadamente, e esse estado vive numa superfície montada só enquanto a mensagem está aberta: o aviso não fecha mais com o foco dentro dele, e uma nova abertura recomeça a contagem.
- `Tooltip` liga o texto da dica ao controle que recebe o foco como descrição acessível (`aria-describedby` em controle nativo; referência de elemento no controle interno dos botões do Material Web), mantendo o nome e as descrições que já existiam, e pula a descrição quando ela só repete o nome.

## [v0.4.1] - 2026-12-01

### Adicionado

- Fase 12 do plano, parte 1: `src/ui`, uma camada fina de componentes React sobre o Material Web 2.5.0 (Button, IconButton, TextField, Dialog, Menu, List, Switch, Checkbox, Slider, Divider, Progress, Chip, Tabs, Segmented, Select e Popover), com os tokens do Material 3 (cores claro e escuro geradas pela material-color-utilities, tipo e forma) e os ícones Material Symbols embutidos como SVG, sem fonte de ícones e sem rede.
- `shadow-dom-testing-library` nos testes, para achar os controles dentro do shadow DOM pelo papel e pelo nome acessível; `src/test/dialog.ts` devolve o diálogo aberto inteiro (conteúdo e moldura).

### Mudado

- Botões, campos, diálogos, menus, listas, chaves, barras de progresso, chips, abas, botões segmentados e seletores das 23 telas passam a ser os do Material Web. Tooltip, Snackbar, Alert e o layout (Box, Stack, Typography, Paper) continuam no MUI até a parte 2.
- `@mui/icons-material` sai do projeto: nenhum arquivo o importa mais.
- O painel **Funções** abre num Popover próprio, fora da barra, e o botão **Funções** abre e fecha o painel.

### Corrigido

- Acessibilidade (axe, sem a checagem de contraste, que o jsdom não faz): as abas ganharam o papel `tablist` no contêiner, as linhas de lista ficam em `listitem`, o quadro de desenho tem papel `application` e o editor de texto ganhou o nome "Texto da nota".
- Um botão de alternância (o microfone, as ferramentas do quadro) não troca mais de estado sozinho quando a ação é recusada; quem manda é o estado do React.
- Enter num `TextField` de uma linha envia o formulário dele (o do diálogo, cujo botão fica fora do form, ou o mais próximo), a menos que todos os botões de envio estejam desligados ou a composição de IME esteja ativa. Só vale para o Enter digitado no próprio campo: um botão no slot `trailing` (como "Mostrar a senha") continua com o próprio Enter. O input do Material Web fica no shadow DOM e o navegador não fazia o envio implícito.
- `Switch`, `Select`, `Tabs` e o `Chip` de filtro passam a ser controlados de verdade: o valor que o Material Web troca sozinho antes do evento volta ao valor do pai, e só muda quando o pai muda.
- `Popover`: o foco entra no campo marcado (`data-autofocus` num input nativo, já que o React 19 não deixa o atributo `autofocus` no DOM; `autofocus` nos componentes Material) uma vez por abertura, depois de o painel ficar visível; ao fechar, só volta ao botão se o fechamento não pôs o foco em outro lugar (escolher uma função deixa o foco no editor).
- `ListItem` aceita `onKeyDown` e `aria-expanded`; na barra lateral, pastas com subpastas abrem com seta para a direita e fecham com seta para a esquerda, e a linha anuncia se está aberta.
- `TextField` passa o elemento para um `ref` que muda depois da montagem, sem repetir o foco inicial.

## [v0.4.0] - 2026-12-01

### Adicionado

- Pergunte às notas (fase 4 do plano): crate `qn-ask` com o llama-server do llama.cpp (MIT, commit fixado) como sidecar num socket Unix dentro de uma pasta 0700 criada a cada execução, com token novo por execução; cliente pelo provedor llama.cpp do Rig 0.47.1 ligado só a esse socket, sem proxy nem redirecionamento; resposta em streaming com citações [n] que abrem a nota; três modelos Qwen3 (Apache-2.0) recomendados pela memória do computador, baixados sob demanda e conferidos por SHA-256.
- `Workspace::ask_passages` no núcleo: até seis trechos por pergunta (cerca de 3 mil tokens), por palavra e por sentido unidos com reciprocal rank fusion, no máximo três por nota e nunca da lixeira.
- Janela **Pergunte às notas** com o assistente de primeiro uso, a resposta ao vivo, o botão Parar e a lista dos trechos lidos.
- Job de CI `perguntas`: compila o llama-server, confere o token do servidor e faz 50 perguntas sobre 25 notas com o modelo de verdade, sem rede (namespace só com loopback), exigindo a nota certa em 80% delas.
- `scripts/stage-llama.sh` e `tauri.completo.conf.json`, para montar o pacote completo com o llama-server.
- Fase 12 no plano de maturidade: migração do MUI para o Material Web, depois da fase 4.

### Mudado

- O servidor do modelo sai depois de 10 minutos sem perguntas e na hora em que o cofre é trancado, para não deixar trechos das notas na memória.
- `scripts/stage-llama.sh` lista as instruções x86_64 uma a uma (SSE4.2, AVX, AVX2, FMA, F16C, BMI2; sem AVX-512) e o app confere o processador antes de subir o servidor.
- Os três modelos Qwen3 ficam fixados em commit e SHA-256; o job `perguntas` confere o arquivo baixado. Avaliação de 2026-12-01: 47 de 50 (94%).

### Corrigido

- Sidecar sem porta de rede: o llama-server atende num socket Unix numa pasta 0700 nova (criada por `mkdir`, que falha se o nome já existe) e é apagada quando ele para; em cada conexão que leva o token ou um trecho, antes de escrever qualquer byte, o app confere pelo sistema operacional (`SO_PEERCRED` no Linux, `LOCAL_PEERPID` no macOS) que o processo do outro lado é o filho que ele iniciou e que ainda roda; antes da primeira pergunta confere também o nome aleatório (`LLAMA_ARG_ALIAS`) e o token. Só a sondagem de partida (`GET /health`, fixa e sem nada secreto) vai sem essa conferência. Trocar o arquivo do socket depois que o servidor subiu não entrega nada ao impostor. O servidor nasce com o ambiente vazio, recebendo só o nome; o token chega pela entrada padrão (`--api-key-file /dev/stdin`), lida uma vez, e não aparece em `/proc/<pid>/environ`. Antes da primeira pergunta o app confere também que o servidor recusa um token errado (um servidor que não leu a chave aceitaria qualquer um). No Linux o app chama `prctl(PR_SET_DUMPABLE, 0)` ao iniciar: outros programas do mesmo usuário não leem a memória nem o ambiente dele, e uma falha não deixa core dump com a chave do cofre. No Windows o servidor ainda não sobe, por falta desse canal. Respostas HTTP incompletas ou grandes demais são rejeitadas.
- Trancar o cofre encerra a sessão de perguntas sob o mesmo trinco do workspace: a resposta em curso para e nada mais é publicado.
- O cliente Rig fala só pelo socket do servidor (nenhum endereço de rede é discado), por um transporte HTTP/1 próprio (hyper) que confere o processo do outro lado em cada conexão antes de enviar o token ou os trechos, e para o streaming assim que a pergunta é cancelada.
- Download: sem dados por 60 segundos, desiste; a leitura roda numa thread à parte para o cancelamento valer na hora. Cada leitura do socket também tem esse limite (`timeout_per_read`), então a thread termina sozinha depois de um Cancelar, e um Cancelar apertado junto com um erro ou com o fim do arquivo vale como cancelamento, sem renomear nada.
- O ranking por sentido ignora notas editadas desde a indexação (`semantic_stale`).
- `[n](url)` e `[n][m]` não viram citação; faixas de citação respeitam o limite de tamanho.
- Remover o modelo escolhido para o servidor antes de apagar o arquivo e só limpa a escolha se o arquivo saiu do disco; a escolha é gravada por arquivo temporário e renomeação.
- `scripts/stage-llama.sh` baixa o llama.cpp de novo quando o cache traz a pasta com um `.git` quebrado, em vez de conferir o commit do repositório em volta.
- Duas escolhas de modelo feitas ao mesmo tempo terminam no mesmo modelo no disco e na memória; gravar a escolha e descartar o carregamento do modelo antigo acontecem num só passo.
- Fechar a janela cancela a pergunta; o arquivo do modelo é conferido por SHA-256 antes de toda partida do servidor, sem atalho por tamanho ou data (um arquivo alterado dentro do mesmo tique do relógio de arquivos passaria). A leitura também aquece o cache de onde o servidor carrega o modelo.
- Trancar o cofre (ou trocar, remover ou largar o modelo) mata o processo do llama-server na hora, mesmo que uma resposta em curso ainda segure o motor; o processo de uma partida é criado e registrado sob a mesma trava que o trancamento usa, então ou o trancamento vem antes e nada é criado, ou encontra o processo ainda carregando e o mata. Uma partida que falha mata o processo que criou, mesmo que alguém ainda o guarde.
- Download: o Cancelar e o último passo (pôr o arquivo conferido no lugar) passam pela mesma trava; um Cancelar que chega durante o `sync_all` vence e nada é renomeado.
- Uma pergunta só entra na fila sob o trinco do cofre, o mesmo que trancar usa: ela nunca pega o número da sessão seguinte e roda depois de destrancar.
- Terceira rodada da revisão: uma marca de citação com qualquer parte inválida (`[0-3]`, `[1,3-2]`, faixa maior que 10) fica como texto na janela, como o backend já fazia; remover um modelo e escolher outro ao mesmo tempo não apaga mais a escolha nova; o erro de uma partida descartada (cofre trancado, modelo trocado) não fica preso no status; `scripts/stage-llama.sh` não apaga mais uma pasta indicada por `LLAMA_SRC` fora de `target/`, nem por um link ou barra final; números acima de 2^53 numa marca de citação não travam mais a janela (o laço conta pela largura da faixa); a janela lê os números como BigInt, igual ao `usize` do backend: um número que cabe em `usize` mas passa da última fonte cai sozinho, e só um acima de 2^64−1 descarta a marca inteira.
- Quarta rodada da revisão: `ask_remove` põe o arquivo de lado (`.apagando`), grava a escolha vazia e só então apaga; se gravar falhar, o arquivo volta e a escolha fica, e uma remoção interrompida (app fechado no meio) é desfeita na primeira leitura da escolha: o `.apagando` volta ao lugar, ou é apagado se o modelo foi baixado de novo, e se isso falhar (inclusive quando a pasta não pode ser lida: só "não encontrado" conta como lugar vazio) a janela recebe o erro e cada leitura seguinte tenta de novo; `Pronto` é emitido sob o mesmo lock que instala o engine; a regex de citação da janela aceita espaços por dentro dos colchetes e conta o limite de 40 em bytes UTF-8, como `parse_inner`; o backend recusa `[+1]` (só dígitos), como a janela; o cliente Rig guarda as tarefas de conexão e, ao fim de cada `complete` (Parar incluído), aborta e espera cada uma dentro do `block_on`, então o socket fecha na hora; o teste do socket trocado exige `NOT_OURS` e tem prazo no `accept`.
- O comando `ask_question` devolve à janela só os números citados; o texto e os trechos chegam apenas pelos eventos, que o trancamento corta.

## [v0.3.1] - 2026-11-30

### Adicionado

- Voz local (fase 3 do plano): crate `qn-voice` com whisper-rs 0.16 e detecção de voz Silero; ditado pelo microfone (cpal) com o texto entrando no cursor a cada pausa; transcrição de arquivo de áudio em memória (symphonia) com marcas de tempo; três modelos baixados sob demanda e conferidos por SHA-256; janela **Voz** e botões na barra da nota.
- Job de CI `voz`, que transcreve uma amostra de domínio público com o modelo de verdade, confere que um minuto de fala é transcrito em menos de um minuto sem placa de vídeo e imprime os checksums fixados no código.
- Fase 11 no plano de maturidade: modelos de página, novos tipos de nota, IA na escrita, servidor MCP e CLI para agentes.
- Preparação pós-quântica na fase 10 do plano, pelos princípios da declaração 1 do CIRG: envelopes híbridos X25519 + ML-KEM-1024, assinaturas Ed25519 + ML-DSA-87, identificador de algoritmo e reserva SLH-DSA.
- Skill Material 3 Expressive em `.claude/skills/material-expressive-skill/` (MIT, cópia do commit ed134a1 de asimawdah/material-expressive-skill), como guia de design da interface.

### Mudado

- O plano previa transcrever áudios anexados à nota; como o app ainda não tem anexos, a transcrição lê um arquivo escolhido pelo usuário e guarda só o texto.

### Corrigido

- O Whisper escrevia notas de som como "[Som de fundo]" quando só ouvia ruído; agora esses tokens são suprimidos e uma nota de som sozinha é descartada.
- Correções da revisão do PR 15: ditado no fim de um bloco vira parágrafo próprio; nota só de leitura não recebe o texto e o app avisa; fechar a nota para o ditado; falha no último trecho não descarta o que já foi transcrito; a troca rápida de modelo não deixa um carregamento velho vencer; download interrompido apaga o arquivo `.part`; "música" e "risos" sem colchetes ficam no texto; áudio sem nenhum trecho acima do limiar de silêncio não chega ao Whisper, que inventava "E aí" num zumbido.
- O whisper.cpp era compilado com `-march=native`, e um binário feito numa máquina com AVX-512/AMX morria com SIGILL em outra (aconteceu na CI, com o cache de outro runner); `.cargo/config.toml` agora define `GGML_NATIVE=OFF` (base AVX2), e a chave do cache da CI mudou para descartar os objetos antigos.

## [v0.3.0] - 2026-11-30

### Adicionado

- Busca por sentido (fase 2 do plano): modelo multilingual-e5-small baixado sob demanda, conferido por SHA-256 e rodado em Rust puro; trechos e vetores guardados cifrados no cofre (migração 5); indexação em segundo plano só do que mudou; busca híbrida por palavra e por sentido com reciprocal rank fusion; botão "Busca por sentido" e selo "por sentido" nos resultados.
- Job de CI que testa a busca por sinônimo com o modelo de verdade, na revisão fixada do modelo (commit 614241f no Hugging Face).
- Fase 10 no plano de maturidade: auditoria da criptografia ponta a ponta depois da aba Científico.

### Corrigido

- Lista por sentido: notas na lixeira saem antes da ordenação, e cada nota entra com o seu melhor trecho, sem teto de trechos que expulse notas vivas.
- Apagar uma nota de vez (ou pelo manifesto do Sync) tira os vetores dela do cache em memória.
- Um carregamento do modelo que termina depois de "Apagar o modelo" é descartado.
- Falha ao gravar a preferência da busca por sentido é informada ao usuário.
- A janela da busca por sentido limpa o erro de uma ação quando a tentativa seguinte funciona.
- Clippy do Rust 1.100: `as_chunks` no lugar de `chunks_exact`.

### Mudado

- O plano previa fastembed com ONNX e sqlite-vec; a implementação usa candle e uma tabela comum com comparação exata em Rust, porque o projeto proíbe `unsafe` e extensões em C no SQLite.

## [v0.2.9] - 2026-11-30

### Adicionado

- Ambiente de teste do servidor de sincronização em `deploy/`: Dockerfile, compose com Postgres e guia para o Dokploy (fase 0 do plano).
- README em inglês, espanhol e chinês, com barra de idiomas (fase 1 do plano).
- Fase 9 no plano de maturidade: aba Científico, com ficha e resumo estruturado de artigos pela IA local, ícones abertos e cores nas pastas e capas em Quarkdown.
- CI que monta a imagem do servidor e sobe o compose, e aviso de tradução atrasada quando o README em português muda.

## [v0.2.8] - 2026-11-30

### Adicionado

- Plano de maturidade em `docs/PLANO-DE-MATURIDADE.md`: ambiente de teste na VPS, README em quatro idiomas, IA local, voz com Whisper, internacionalização do app e portão de abertura.
- Diagramas da arquitetura da IA local e das fases do plano.

## [v0.2.7] - 2026-11-30

### Adicionado

- Documentos padrão do repositório: `CONTRIBUTING.md`, `SECURITY.md`, `SUPPORT.md`, `CODE_OF_CONDUCT.md` e este `CHANGELOG.md`.
- Modelos de issue (bug e melhoria), modelo de pull request e `CODEOWNERS`.
- Badges no topo do README e seções de contribuição, segurança e suporte.

## [v0.2.6] - 2026-11-30

### Corrigido

- Gerar uma frase de recuperação nova não faz mais a senha parar de abrir o cofre. ([#9](https://github.com/Thedocwhocode/Quark-Notes/pull/9))

## [v0.2.5] - 2026-11-30

### Corrigido

- O build de produção só usa o motor do Quarkdown instalado ao lado do app.
- Atrás de um proxy, o servidor lê só o último campo do cabeçalho de endereço.
- Uma janela aberta antes não aceita mais a senha antiga depois de uma troca de senha.
- O portão local cai quando o `cargo tree` falha. ([#8](https://github.com/Thedocwhocode/Quark-Notes/pull/8))

## [v0.2.4] - 2026-11-30

### Adicionado

- Teste de penetração local da criptografia e do servidor: 32 ataques, todos barrados.
- TruffleHog, Semgrep e Trivy rodando no GitHub em todo pull request. ([#7](https://github.com/Thedocwhocode/Quark-Notes/pull/7))

## [v0.2.3] - 2026-11-30

### Adicionado

- Plugin de segurança com TruffleHog, Semgrep e Trivy em contêineres de versão fixa. ([#5](https://github.com/Thedocwhocode/Quark-Notes/pull/5))
- Capturas reais das telas de entrada no README. ([#6](https://github.com/Thedocwhocode/Quark-Notes/pull/6))

### Corrigido

- Senha fraca com letras de largura total, tentativas simultâneas e relógio que volta durante a espera. ([#6](https://github.com/Thedocwhocode/Quark-Notes/pull/6))

## [v0.2.2] - 2026-11-30

### Adicionado

- Senha nova com força mínima, espera crescente depois de erros e troca de senha. ([#4](https://github.com/Thedocwhocode/Quark-Notes/pull/4))
- Limites por endereço no servidor de sincronização.

## [v0.2.1] - 2026-11-30

### Corrigido

- Correções da revisão automática do PR #2, no aparelho e no servidor. ([#3](https://github.com/Thedocwhocode/Quark-Notes/pull/3))

## [v0.2] - 2026-11-30

### Adicionado

- Protocolo 2: troca de chave ao descompartilhar, papéis de leitor e editor, revogação de aparelhos e nomes de contatos. ([#2](https://github.com/Thedocwhocode/Quark-Notes/pull/2))

## [v0.1] - 2026-11-30

### Adicionado

- Cofre cifrado, motor Quarkdown em Rust, quadro infinito e sincronização com conhecimento zero. ([#1](https://github.com/Thedocwhocode/Quark-Notes/pull/1))

[v0.3.0]: https://github.com/Thedocwhocode/Quark-Notes/compare/268bac3...main
[v0.2.9]: https://github.com/Thedocwhocode/Quark-Notes/compare/30cb4ac...268bac3
[v0.2.8]: https://github.com/Thedocwhocode/Quark-Notes/compare/5963743...30cb4ac
[v0.2.7]: https://github.com/Thedocwhocode/Quark-Notes/compare/d9d03cb...5963743
[v0.2.6]: https://github.com/Thedocwhocode/Quark-Notes/pull/9
[v0.2.5]: https://github.com/Thedocwhocode/Quark-Notes/pull/8
[v0.2.4]: https://github.com/Thedocwhocode/Quark-Notes/pull/7
[v0.2.3]: https://github.com/Thedocwhocode/Quark-Notes/pull/6
[v0.2.2]: https://github.com/Thedocwhocode/Quark-Notes/pull/4
[v0.2.1]: https://github.com/Thedocwhocode/Quark-Notes/pull/3
[v0.2]: https://github.com/Thedocwhocode/Quark-Notes/pull/2
[v0.1]: https://github.com/Thedocwhocode/Quark-Notes/pull/1
