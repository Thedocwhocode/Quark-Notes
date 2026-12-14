# Fontes que vão dentro do app

Fontes que o compositor da tese (Typst, `src/tipo.rs`) usa quando a fonte pedida
não está no computador: o texto cai na Libertinus Serif, as fórmulas na New Computer
Modern Math e o código na DejaVu Sans Mono. Os arquivos são cópias sem alteração dos
que vêm no pacote `typst-assets` 0.15.1.

`AVISOS-typst-assets.txt` é cópia sem alteração do `NOTICE` desse pacote. Ele traz o
texto de cada licença abaixo e também os avisos dos dados que o Typst compila dentro
do app (fontes Foxit, BSD-3-Clause; perfis de cor, CC0; dados de HTML e MathML,
CC-BY-4.0, BSD-3-Clause e licença de documentos do W3C). O app instalado leva este
arquivo e este LEIAME na pasta `licencas/fontes/`. O aviso também traz a GPL da
`NewCM10-Regular.otf`, que o app **não** leva (veja abaixo).

| Arquivo | Família | Licença | Seção do aviso |
|---|---|---|---|
| `LibertinusSerif-Regular.otf`, `-Bold`, `-Italic`, `-BoldItalic` | Libertinus Serif, © 2012-2024 The Libertinus Project Authors | SIL Open Font License 1.1 | "The SIL Open Font License" |
| `NewCMMath-Regular.otf` | New Computer Modern Math, de Antonis Tsolomitis | GUST Font License 1.0 | "The GUST Font License" |
| `DejaVuSansMono.ttf` | DejaVu Sans Mono, © Bitstream, Inc. e Tavmjong Bah (mudanças do DejaVu em domínio público) | Licença Bitstream Vera e Arev | "DejaVu fonts" |

Por que estas e não todas as do pacote: a `NewCM10-Regular.otf` (o texto da New
Computer Modern) é GPL-3.0 com uma exceção de distribuição que vale só para programas
de licença compatível com a GPL. O Quark Notes é proprietário, então essa fonte não
entra no app, e a opção `fonts` do `typst-assets` fica desligada.

SHA-256 dos arquivos, para conferir uma troca:

```
80ac46fb7d70f1c30bf0c14d3408e6a6f0f9cc9997a00b592aa0d2c8a5243a9d  AVISOS-typst-assets.txt
fcf06307a77367394fcb0ccb241e59eea70dba3d732be309647611224679c733  LibertinusSerif-Regular.otf
0264914210ed51b3231ebc92ce529e9f2e166ba9eebf0cd4a579558690a27b64  LibertinusSerif-Bold.otf
9a393d63d6e05f620d3dc0190dfd35a8ede58c0808cf0fc9de7fcb9c723e4c24  LibertinusSerif-Italic.otf
47a665259f09f554f5d133d7718cdad43ff462c6a6b2328f38023465e62d57ce  LibertinusSerif-BoldItalic.otf
d66ac1cc91c55c24d3636ae2df1238076debdff51841f9893fc5419cc2df3df7  NewCMMath-Regular.otf
b4a6c3e4faab8773f4ff761d56451646409f29abedd68f05d38c2df667d3c582  DejaVuSansMono.ttf
```
