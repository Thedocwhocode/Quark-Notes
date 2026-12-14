// Modelo ABNT do modo tese do Quark Notes, escrito do zero para o app.
// Segue as regras de apresentação de trabalhos acadêmicos como costumam ser
// aplicadas (A4, margens 3/3/2/2 cm, corpo 12 pt, espaço 1,5, recuo de
// 1,25 cm, numeração no alto à direita a partir da parte textual), sem
// copiar texto de norma alguma.
//
// O app escreve, depois deste modelo, as chamadas com os dados da pessoa:
// cada texto vem escapado, como conteúdo ou como string do Typst.

// Entrelinhas: simples (citações longas, notas, referências) e 1,5 (corpo).
#let qn-simples = 0.2em
#let qn-meio = 0.65em

// Número da página: só a partir da primeira página da parte textual (a
// marca `<qn:inicio-textual>`), no alto à direita, em 10 pt. A contagem
// começa na folha de rosto.
#let qn-numero-pagina = context {
  let inicio = query(<qn:inicio-textual>)
  if inicio.len() > 0 and here().page() >= inicio.first().location().page() {
    align(right, text(size: 10pt, counter(page).display()))
  }
}

// O documento inteiro: página, letra, parágrafo, títulos, legendas,
// equações. `fontes` é a lista de famílias, a primeira que houver vale.
#let qn-tese(fontes: (), body) = {
  set page(
    paper: "a4",
    margin: (top: 3cm, left: 3cm, bottom: 2cm, right: 2cm),
    header: qn-numero-pagina,
    header-ascent: 35%,
  )
  set text(
    font: fontes,
    size: 12pt,
    lang: "pt",
    region: "br",
    top-edge: "ascender",
    bottom-edge: "descender",
  )
  set par(
    justify: true,
    leading: qn-meio,
    spacing: qn-meio,
    first-line-indent: (amount: 1.25cm, all: true),
  )
  // Títulos: primário em negrito e maiúsculas, secundário em maiúsculas,
  // terciário em negrito, quaternário normal, quinário em itálico. Os sem
  // número (resumo, sumário, referências...) ficam centralizados.
  set heading(numbering: "1.1")
  show heading: it => {
    if it.level == 1 { pagebreak(weak: true) }
    let corpo = if it.level <= 2 { upper(it.body) } else { it.body }
    set text(
      size: 12pt,
      weight: if it.level == 1 or it.level == 3 { "bold" } else { "regular" },
      style: if it.level == 5 { "italic" } else { "normal" },
    )
    set par(first-line-indent: 0pt, justify: false)
    if it.numbering == none and it.level == 1 {
      block(width: 100%, above: 0pt, below: 2em, sticky: true, align(center, corpo))
    } else if it.numbering == none {
      block(above: 1.5em, below: 1.5em, sticky: true, corpo)
    } else {
      block(above: 1.5em, below: 1.5em, sticky: true, {
        context counter(heading).display(it.numbering)
        h(0.6em)
        corpo
      })
    }
  }
  // Ilustrações e tabelas: título em cima, "Figura 1 – Título", em 10 pt.
  set figure.caption(position: top, separator: [ – ])
  show figure.caption: set text(size: 10pt)
  show figure.caption: set par(justify: false, first-line-indent: 0pt)
  show figure.where(kind: table): set block(breakable: true)
  show raw.where(block: true): set text(size: 10pt)
  show raw.where(block: true): set par(justify: false, first-line-indent: 0pt)
  set math.equation(numbering: "(1)")
  show outline: set par(first-line-indent: 0pt)
  body
}

// Citação com mais de três linhas: recuo de 4 cm, 10 pt, espaço simples.
#let citacao-longa(corpo) = block(inset: (left: 4cm), above: 1.5em, below: 1.5em, {
  set text(size: 10pt)
  set par(leading: qn-simples, spacing: qn-simples, first-line-indent: 0pt)
  corpo
})

// Lugar de uma imagem que esta versão do PDF ainda não traz.
#let imagem-ausente(alt) = box(
  stroke: 0.5pt + luma(140),
  inset: 4pt,
  text(size: 10pt)[Imagem não incluída nesta versão do PDF#if alt != "" [: #alt]],
)

// Capa: instituição, autor, título, cidade e ano. Não é contada.
#let qn-capa(instituicao: none, unidade: none, autor: [], titulo: [], subtitulo: none, cidade: [], ano: []) = page(header: none, {
  set align(center)
  set par(first-line-indent: 0pt, justify: false)
  if instituicao != none { text(weight: "bold", upper(instituicao)) }
  if unidade != none { linebreak(); upper(unidade) }
  v(1fr)
  upper(autor)
  v(1fr)
  text(weight: "bold", upper(titulo))
  if subtitulo != none [: #subtitulo]
  v(1fr)
  cidade
  linebreak()
  ano
})

// Texto da natureza do trabalho, recuado do meio da página para a direita.
#let qn-natureza(natureza, orientador, coorientador) = align(right, block(width: 50%, align(left, {
  set text(size: 10pt)
  set par(leading: qn-simples, spacing: 1em, justify: true, first-line-indent: 0pt)
  natureza
  if orientador != none { parbreak(); [Orientador(a): #orientador] }
  if coorientador != none { linebreak(); [Coorientador(a): #coorientador] }
})))

// Folha de rosto: a contagem das páginas começa aqui.
#let qn-rosto(autor: [], titulo: [], subtitulo: none, natureza: [], orientador: none, coorientador: none, cidade: [], ano: []) = page(header: none, {
  counter(page).update(1)
  set align(center)
  set par(first-line-indent: 0pt, justify: false)
  upper(autor)
  v(1fr)
  text(weight: "bold", upper(titulo))
  if subtitulo != none [: #subtitulo]
  v(1fr)
  qn-natureza(natureza, orientador, coorientador)
  v(1fr)
  cidade
  linebreak()
  ano
})

// Ficha catalográfica (feita pela biblioteca): um quadro de 12,5 × 7,5 cm
// no pé da página. O texto sai em 10 pt e desce até 8 pt para caber; se
// nem assim couber, o PDF não é montado e o erro diz por quê (nada some
// em silêncio fora do quadro).
#let qn-ficha(texto) = page(header: none, {
  v(1fr)
  let corpo(tamanho) = {
    set text(size: tamanho)
    set par(leading: qn-simples, spacing: qn-simples, first-line-indent: 0pt, justify: false)
    texto
  }
  context {
    // O miolo do quadro: 12,5 × 7,5 cm menos 0,5 cm de margem de cada lado.
    let cabe = (10pt, 9pt, 8pt).find(t => measure(block(width: 11.5cm, corpo(t))).height <= 6.5cm)
    if cabe == none {
      panic("a ficha catalográfica não cabe no quadro de 12,5 × 7,5 cm, nem em letra 8: encurte o texto da ficha")
    }
    align(center, block(width: 12.5cm, height: 7.5cm, stroke: 0.5pt, inset: 0.5cm, align(left, corpo(cabe))))
  }
})

// Folha de aprovação: dados do trabalho, data e uma linha de assinatura
// para cada membro da banca.
#let qn-aprovacao(autor: [], titulo: [], subtitulo: none, natureza: [], data: none, banca: ()) = page(header: none, {
  set align(center)
  set par(first-line-indent: 0pt, justify: false)
  upper(autor)
  v(2em)
  text(weight: "bold", upper(titulo))
  if subtitulo != none [: #subtitulo]
  v(2em)
  qn-natureza(natureza, none, none)
  v(2em)
  if data != none [Aprovado(a) em: #data]
  v(1fr)
  text(weight: "bold")[BANCA EXAMINADORA]
  for membro in banca {
    v(1.5cm)
    line(length: 60%, stroke: 0.5pt)
    membro
  }
  v(1fr)
})

// Dedicatória e epígrafe: sem título, no pé da página, à direita.
#let qn-pe-direita(corpo) = page({
  v(1fr)
  align(right, block(width: 50%, align(left, {
    set par(first-line-indent: 0pt)
    corpo
  })))
})

// Lista de referências: alinhadas à esquerda, espaço simples, uma linha
// em branco entre elas.
#let qn-referencias(itens) = {
  set par(justify: false, first-line-indent: 0pt, leading: qn-simples, spacing: 1.2em)
  for item in itens { par(item) }
}
