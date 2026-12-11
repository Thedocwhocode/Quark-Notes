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

## Base de retratações (fase 15, entrega 5)

O alerta de retratação usa a base do [Retraction Watch](https://retractionwatch.com),
que o [Crossref](https://www.crossref.org) mantém e distribui de graça
(<https://gitlab.com/crossref/retraction-watch-data>). A base **não vai dentro do app**:
ela só é baixada quando a pessoa pede, direto do Crossref para o computador dela. Seguindo
o pedido do Crossref de citar a fonte, o app mostra o crédito "Retraction Watch, via
Crossref" na parte "Artigos retratados" do "Conferir referências". Os motivos de cada
aviso aparecem como a base os publica, em inglês.
