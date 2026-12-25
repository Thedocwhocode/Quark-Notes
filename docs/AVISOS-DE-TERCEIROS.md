# Avisos de terceiros

Obras de terceiros que vão dentro do Quark Notes além das bibliotecas de código.
A lista completa das dependências, com versão e licença, está em
[`LICENCAS.md`](LICENCAS.md); este arquivo dá os créditos do que é conteúdo, como os
ícones, e diz onde o texto de cada licença acompanha o app.

## Ícones das pastas (fase 9, parte C)

Os ícones que se escolhem em "Ícone e cor…" vêm de quatro conjuntos abertos. Eles são
lidos dos pacotes npm na hora do build, conferidos (só formas simples de SVG passam) e
embutidos no app, que os usa sem internet. O texto inteiro da licença de cada conjunto,
com o aviso de copyright, vai junto com os ícones dentro do app (o campo `license` de
cada catálogo, gerado por `apps/desktop/scripts/folder-icons.mjs`), e a janela de escolha
mostra o nome e a licença de cada conjunto.

| Conjunto | Pacote | Licença | Copyright |
|---|---|---|---|
| [Tabler Icons](https://tabler.io/icons) | `@tabler/icons` | MIT | © 2020-2026 Paweł Kuna |
| [Phosphor](https://phosphoricons.com) | `@phosphor-icons/core` | MIT | © 2023 Phosphor Icons |
| [Lucide](https://lucide.dev) | `lucide-static` | ISC; os ícones derivados do Feather, MIT | © 2026 Lucide Icons and Contributors; © 2013-present Cole Bemis |
| [Healthicons](https://healthicons.org) | `healthicons` | CC0 1.0 (domínio público) | não exige atribuição; o crédito fica aqui por cortesia |

Os nomes dos ícones são os dos próprios conjuntos, em inglês. Alguns ícones do
Healthicons têm `_` no nome; no app eles aparecem com `-` (por exemplo,
`blister-pills-round-x16`), porque o cofre só guarda letras minúsculas, números e `-`.

## Marca e imagem da abertura

A cena do buraco negro com o livro (`apps/desktop/src/brand/scene.webp` e `symbols.webp`)
foi gerada por inteligência artificial, com o Nano Banana pela ElevenLabs, a pedido do
dono do projeto, e depois separada em camadas. O ícone (`icon.svg`) foi escrito
direto em SVG a partir dela.

## Ícones da interface

Os ícones dos botões do app são do [Material Symbols](https://fonts.google.com/icons)
(`@material-symbols/svg-400`, Apache-2.0), listados em [`LICENCAS.md`](LICENCAS.md).

## Diagramas Mermaid (fase 11, entrega 1e)

A nota de diagramas desenha o texto com o [Mermaid](https://mermaid.js.org)
(`mermaid`, MIT, © 2014-2022 Knut Sveidqvist), que roda dentro do
app, sem internet. O Mermaid traz junto o
[Eclipse Layout Kernel para JavaScript](https://github.com/kieler/elkjs) (`elkjs`),
que arruma a posição das caixas em alguns tipos de diagrama. O `elkjs` é distribuído
sob a escolha "EPL-2.0 ou GPL-3.0-ou-posterior"; o Quark Notes o usa sob a
**Eclipse Public License 2.0**, sem nenhuma alteração. O código-fonte do `elkjs` está em
<https://github.com/kieler/elkjs>, e o texto da EPL-2.0 vai junto do pacote
(`LICENSE.md`) e em <https://www.eclipse.org/legal/epl-2.0/>.

## Leitor de PDF (fase 16, entrega 1)

O leitor de PDF usa o [pdf.js](https://mozilla.github.io/pdf.js/) (`pdfjs-dist`,
Apache-2.0, © Mozilla Foundation), sem alteração, na versão "legacy" do pacote. Essa
versão traz embutidas partes do [core-js](https://github.com/zloirock/core-js) (MIT,
© Denis Pushkarev), que completam o JavaScript de webviews mais antigos. As regras de
estilo da camada de texto (`apps/desktop/src/pdf/reader.css`) foram copiadas do
`pdf_viewer.css` do próprio pdf.js e dizem isso no topo do arquivo.

Junto com o app vão estes arquivos de apoio do pdf.js, cada um com o texto da sua licença
na mesma pasta (`pdfjs/` dentro do app):

| Pasta | O que é | Licença |
|---|---|---|
| `cmaps` | Tabelas de caracteres da Adobe, para textos em chinês, japonês e coreano | BSD-3-Clause, © 1990-2009 Adobe Systems Incorporated |
| `iccs` | Perfil de cor CGATS001 | CC0 1.0 (domínio público) |
| `standard_fonts` | As fontes Foxit que substituem Times, Courier, Symbol e Dingbats quando o PDF não as traz | BSD-3-Clause, © 2014 PDFium Authors |
| `wasm` (JBIG2) | Decodificador de imagens JBIG2 | BSD-3-Clause (PDFium) e Apache-2.0 (Mozilla) |
| `wasm` (OpenJPEG) | Decodificador de imagens JPEG 2000 | BSD-2-Clause (OpenJPEG e Mozilla) |
| `wasm` (qcms) | Gerenciador de cores | MIT (© Mozilla Corporation, © Marti Maria) e MIT (Mozilla) |

Ficam de fora, de propósito: as fontes Liberation (GPL-2.0 com exceção de fontes) e o
QuickJS, que só serviria para rodar os scripts de um PDF, coisa que o leitor nunca faz.
As fontes Foxit cobrem Times, Courier, Symbol e Dingbats; um PDF que pede Helvetica ou
Arial sem trazer a fonte é desenhado com a fonte sem serifa genérica da janela, porque o
Foxit não tem uma. O texto pode sair um pouco mais largo ou mais estreito que o original,
mas a seleção e o destaque seguem a página.

## Tese em PDF (fase 17, entrega 2)

O PDF da tese é composto pelo [Typst](https://typst.app) 0.15.1 (Apache-2.0, © Typst
GmbH e colaboradores), que roda dentro do processo trancado do leitor (`qn-leitor`), sem
acesso a arquivos nem à rede. O modelo ABNT (`crates/qn-tese/src/abnt.typ`) foi escrito
para o Quark Notes e não copia texto das normas.

Quando a fonte pedida (Arial, Times New Roman ou as Liberation) não está no computador, o
Typst usa estas, que vão dentro do app, sem alteração, em `crates/qn-leitor/fontes/`:

| Fonte | Para quê | Licença |
|---|---|---|
| Libertinus Serif (regular, negrito, itálico, negrito itálico) | Texto | SIL Open Font License 1.1, © 2012-2024 The Libertinus Project Authors |
| New Computer Modern Math | Fórmulas | GUST Font License 1.0 |
| DejaVu Sans Mono | Código | Licença Bitstream Vera e Arev |

O Typst também compila dentro do app as fontes Foxit (BSD-3-Clause, © 2014 PDFium
Authors), que ele usa para as fontes padrão de imagens em PDF, perfis de cor ICC (CC0 1.0) e
tabelas de HTML e MathML derivadas das especificações do WHATWG e do W3C (CC-BY-4.0,
BSD-3-Clause e licença de documentos do W3C). O texto de todas essas licenças está em
`crates/qn-leitor/fontes/AVISOS-typst-assets.txt`, cópia sem alteração do `NOTICE` do
pacote `typst-assets`, e vai com o app instalado na pasta `licencas/fontes/`.

Fica de fora, de propósito, a fonte de texto New Computer Modern (`NewCM10-Regular`),
que é GPL-3.0 com uma exceção de distribuição que só vale para programas de licença
compatível com a GPL. Por isso a opção `fonts` do `typst-assets` fica desligada e o app
carrega só as fontes da tabela acima.

## Base de retratações (fase 15, entrega 5)

O alerta de retratação usa a base do [Retraction Watch](https://retractionwatch.com),
que o [Crossref](https://www.crossref.org) mantém e distribui de graça
(<https://gitlab.com/crossref/retraction-watch-data>). A base **não vai dentro do app**:
ela só é baixada quando a pessoa pede, direto do Crossref para o computador dela. Seguindo
o pedido do Crossref de citar a fonte, o app mostra o crédito "Retraction Watch, via
Crossref" na parte "Artigos retratados" do "Conferir referências". Os motivos de cada
aviso aparecem como a base os publica, em inglês.
