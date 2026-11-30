// The engine owns the list of functions (name, signature, snippet). This
// file adds what a person needs to use them without knowing the syntax:
// a Portuguese label, a one-line explanation, an icon group and a
// conversion of the engine's snippet into CodeMirror's snippet grammar.
import type { FunctionInfo } from "./types";

export interface CatalogText {
  label: string;
  summary: string;
}

export const CATEGORY_LABELS: Record<string, string> = {
  document: "Documento",
  layout: "Layout",
  slides: "Slides",
  text: "Texto",
  references: "Referências",
  logic: "Lógica",
  math: "Matemática",
};

export const CATEGORY_ORDER = ["text", "layout", "document", "references", "slides", "logic", "math"];

/** pt-BR copy for every engine function. A test keeps it in sync with the engine. */
export const PT: Record<string, CatalogText> = {
  docname: { label: "Título do documento", summary: "Define o nome que aparece na capa e na aba." },
  docauthor: { label: "Autor", summary: "Define quem escreveu o documento." },
  docauthors: { label: "Vários autores", summary: "Lista mais de um autor, um por linha." },
  doclang: { label: "Idioma", summary: "Idioma do texto (afeta hifenização e aspas)." },
  doctype: { label: "Tipo de documento", summary: "Escolhe entre página corrida, paginado, slides ou docs." },
  theme: { label: "Tema", summary: "Aplica um tema de cores e um layout tipográfico." },
  pageformat: { label: "Formato da página", summary: "Tamanho do papel (A4, Carta) e margens." },
  pagemargin: { label: "Conteúdo na margem", summary: "Coloca algo fixo em uma margem de todas as páginas." },
  footer: { label: "Rodapé", summary: "Texto repetido no rodapé de cada página." },
  currentpage: { label: "Página atual", summary: "Número da página onde aparece." },
  totalpages: { label: "Total de páginas", summary: "Quantidade de páginas do documento." },
  pagebreak: { label: "Quebra de página", summary: "Força o conteúdo seguinte para a próxima página." },
  autopagebreak: { label: "Quebra automática", summary: "Começa nova página a cada título até esse nível." },
  noautopagebreak: { label: "Sem quebra automática", summary: "Desliga a quebra de página automática nos títulos." },
  numbering: { label: "Numeração", summary: "Define como títulos, figuras e equações são numerados." },
  nonumbering: { label: "Sem numeração", summary: "Remove toda a numeração automática." },
  container: { label: "Contêiner", summary: "Caixa com espaçamento e cor de fundo em volta do conteúdo." },
  align: { label: "Alinhar", summary: "Alinha o conteúdo à esquerda, centro ou direita." },
  center: { label: "Centralizar", summary: "Centraliza o conteúdo na página." },
  row: { label: "Linha (lado a lado)", summary: "Coloca blocos lado a lado, com espaço entre eles." },
  column: { label: "Coluna (empilhado)", summary: "Empilha blocos verticalmente, com espaço entre eles." },
  grid: { label: "Grade", summary: "Distribui blocos em uma grade de N colunas." },
  box: { label: "Caixa de destaque", summary: "Quadro com título para dicas, avisos ou erros." },
  collapse: { label: "Recolhível", summary: "Seção que abre e fecha ao clicar no título." },
  clip: { label: "Recorte", summary: "Recorta o conteúdo em um formato, como círculo." },
  float: { label: "Flutuar", summary: "Faz o conteúdo flutuar ao lado do texto." },
  figure: { label: "Figura", summary: "Conteúdo numerado com legenda." },
  image: { label: "Imagem com tamanho", summary: "Insere uma imagem com largura definida." },
  whitespace: { label: "Espaço em branco", summary: "Insere um espaço vertical do tamanho escolhido." },
  fragment: { label: "Revelar depois", summary: "Em slides, mostra o conteúdo só no próximo clique." },
  speakernote: { label: "Nota do apresentador", summary: "Anotação visível só para quem apresenta." },
  text: { label: "Estilo de texto", summary: "Muda tamanho, peso ou estilo de um trecho." },
  uppercase: { label: "MAIÚSCULAS", summary: "Converte o trecho para letras maiúsculas." },
  lowercase: { label: "minúsculas", summary: "Converte o trecho para letras minúsculas." },
  capitalize: { label: "Primeira Maiúscula", summary: "Coloca a primeira letra em maiúscula." },
  concatenate: { label: "Juntar textos", summary: "Une dois textos em um só." },
  highlight: { label: "Marca-texto", summary: "Realça o trecho como um marca-texto." },
  sup: { label: "Sobrescrito", summary: "Texto pequeno acima da linha, como em x²." },
  sub: { label: "Subscrito", summary: "Texto pequeno abaixo da linha, como em H₂O." },
  kbd: { label: "Tecla", summary: "Mostra um atalho de teclado, como Ctrl+S." },
  code: { label: "Bloco de código", summary: "Código com destaque de sintaxe na linguagem escolhida." },
  mermaid: { label: "Diagrama Mermaid", summary: "Desenha um fluxograma ou diagrama a partir de texto." },
  loremipsum: { label: "Texto de exemplo", summary: "Insere um parágrafo de lorem ipsum." },
  ref: { label: "Referência cruzada", summary: "Aponta para um título, figura ou equação pelo id." },
  tableofcontents: { label: "Sumário", summary: "Gera o sumário a partir dos títulos." },
  bibliography: { label: "Bibliografia", summary: "Lista as referências de um arquivo .bib." },
  cite: { label: "Citação", summary: "Cita uma obra da bibliografia pela chave." },
  var: { label: "Variável", summary: "Guarda um valor com nome para reutilizar." },
  function: { label: "Criar função", summary: "Cria sua própria função reutilizável." },
  let: { label: "Valor local", summary: "Dá um nome a um valor dentro de um bloco." },
  if: { label: "Se", summary: "Mostra o conteúdo só se a condição for verdadeira." },
  ifnot: { label: "Se não", summary: "Mostra o conteúdo só se a condição for falsa." },
  foreach: { label: "Para cada", summary: "Repete o conteúdo para cada item de uma lista." },
  repeat: { label: "Repetir", summary: "Repete o conteúdo N vezes." },
  range: { label: "Intervalo", summary: "Lista de números de um início até um fim." },
  include: { label: "Incluir arquivo", summary: "Insere outro documento .qd neste ponto." },
  read: { label: "Ler arquivo", summary: "Insere o texto de um arquivo." },
  string: { label: "Texto literal", summary: "Trata o valor como texto puro." },
  number: { label: "Número", summary: "Trata o valor como número." },
  isnone: { label: "Está vazio?", summary: "Verdadeiro se o valor não existe." },
  sum: { label: "Somar", summary: "Soma dois números." },
  subtract: { label: "Subtrair", summary: "Subtrai o segundo número do primeiro." },
  multiply: { label: "Multiplicar", summary: "Multiplica dois números." },
  divide: { label: "Dividir", summary: "Divide o primeiro número pelo segundo." },
  rem: { label: "Resto", summary: "Resto da divisão inteira." },
  pow: { label: "Potência", summary: "Eleva o primeiro número ao segundo." },
  sqrt: { label: "Raiz quadrada", summary: "Raiz quadrada de um número." },
  abs: { label: "Valor absoluto", summary: "Número sem o sinal." },
  round: { label: "Arredondar", summary: "Arredonda para o inteiro mais próximo." },
  floor: { label: "Arredondar para baixo", summary: "Maior inteiro menor ou igual." },
  ceil: { label: "Arredondar para cima", summary: "Menor inteiro maior ou igual." },
  truncate: { label: "Casas decimais", summary: "Corta o número em N casas decimais." },
  pi: { label: "Pi (π)", summary: "A constante 3,14159…" },
  sin: { label: "Seno", summary: "Seno de um ângulo em radianos." },
  cos: { label: "Cosseno", summary: "Cosseno de um ângulo em radianos." },
  tan: { label: "Tangente", summary: "Tangente de um ângulo em radianos." },
  logn: { label: "Logaritmo natural", summary: "Logaritmo na base e." },
  log: { label: "Logaritmo base 10", summary: "Logaritmo na base 10." },
  min: { label: "Mínimo", summary: "O menor de dois números." },
  max: { label: "Máximo", summary: "O maior de dois números." },
  iseven: { label: "É par?", summary: "Verdadeiro se o número for par." },
  isodd: { label: "É ímpar?", summary: "Verdadeiro se o número for ímpar." },
  equals: { label: "É igual?", summary: "Verdadeiro se os dois valores forem iguais." },
  isgreater: { label: "É maior?", summary: "Verdadeiro se o primeiro for maior." },
  islower: { label: "É menor?", summary: "Verdadeiro se o primeiro for menor." },
  not: { label: "Não", summary: "Inverte verdadeiro e falso." },
  and: { label: "E", summary: "Verdadeiro se os dois forem verdadeiros." },
  or: { label: "Ou", summary: "Verdadeiro se pelo menos um for verdadeiro." },
};

export interface CatalogEntry extends FunctionInfo {
  label: string;
  summaryPt: string;
  cmSnippet: string;
}

export function buildCatalog(fns: FunctionInfo[]): CatalogEntry[] {
  return fns.map((f) => {
    const pt = PT[f.name];
    return {
      ...f,
      label: pt?.label ?? f.name,
      summaryPt: pt?.summary ?? f.summary,
      cmSnippet: toCmSnippet(f.snippet),
    };
  });
}

export function groupByCategory(entries: CatalogEntry[]): [string, CatalogEntry[]][] {
  const map = new Map<string, CatalogEntry[]>();
  for (const e of entries) {
    const list = map.get(e.category) ?? [];
    list.push(e);
    map.set(e.category, list);
  }
  const known = CATEGORY_ORDER.filter((c) => map.has(c));
  const extra = [...map.keys()].filter((c) => !CATEGORY_ORDER.includes(c));
  return [...known, ...extra].map((c) => [c, map.get(c)!]);
}

type Token = { kind: "text"; text: string } | { kind: "field"; n: string; text: string };

/** Splits `${n:placeholder}` fields out of an engine snippet. Placeholders may hold balanced braces. */
export function tokenize(snippet: string): Token[] {
  const out: Token[] = [];
  let buf = "";
  let i = 0;
  while (i < snippet.length) {
    const m = /^\$\{(\d+):/.exec(snippet.slice(i));
    if (m) {
      let depth = 1;
      let j = i + m[0].length;
      const start = j;
      while (j < snippet.length && depth > 0) {
        if (snippet[j] === "{") depth++;
        else if (snippet[j] === "}") depth--;
        if (depth > 0) j++;
      }
      if (depth === 0) {
        if (buf) out.push({ kind: "text", text: buf });
        buf = "";
        out.push({ kind: "field", n: m[1], text: snippet.slice(start, j) });
        i = j + 1;
        continue;
      }
    }
    buf += snippet[i];
    i++;
  }
  if (buf) out.push({ kind: "text", text: buf });
  return out;
}

// Only `\{` and `\}` are escapes in CodeMirror snippets; a backslash alone stays literal.
const escapeLiteral = (s: string) => s.replace(/[{}]/g, (c) => "\\" + c);

/**
 * CodeMirror's snippet grammar reads `${n:x}` per line and does not allow
 * braces inside x. A placeholder with braces or a line break therefore
 * becomes plain text, keeping the result valid and the inserted text equal
 * to the engine's default.
 */
export function toCmSnippet(snippet: string): string {
  return tokenize(snippet)
    .map((t) => {
      if (t.kind === "text") return escapeLiteral(t.text);
      if (/[{}\n]/.test(t.text)) return escapeLiteral(t.text);
      return "${" + t.n + ":" + t.text + "}";
    })
    .join("");
}

/** The text the snippet inserts with every placeholder at its default. */
export function snippetDefaultText(snippet: string): string {
  return tokenize(snippet)
    .map((t) => t.text)
    .join("");
}

/**
 * Functions that wrap a selection: when text is selected, it replaces the
 * first placeholder instead of the default.
 */
export function wrapSelection(snippet: string, selected: string): string {
  let used = false;
  let firstN: string | null = null;
  return tokenize(snippet)
    .map((t) => {
      if (t.kind === "text") return t.text;
      if (!used) {
        used = true;
        firstN = t.n;
        return selected;
      }
      if (t.n === firstN) return selected;
      return t.text;
    })
    .join("");
}
