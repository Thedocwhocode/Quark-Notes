# Publicação na web: avaliação

Primeira entrega da [fase 19 do plano](PLANO-DE-MATURIDADE.md#fase-19--publicação-na-web-avaliação):
como mostrar uma nota a quem não usa o Quark Notes sem enfraquecer a promessa de que o
servidor de sincronização não lê nada. Este documento compara as três opções do plano,
diz o que cada uma muda no [modelo de ameaças](MODELO-DE-AMEACAS.md#publicação-na-web-fase-19),
mostra como o custo vai ser medido e termina com a recomendação. Escrito a partir do
código da v0.10.4 (dezembro de 2026). A opção 1 chegou na v0.10.5 (entrega 2, parte 2a:
só texto; imagens na parte 2b, quando o cofre aceitar imagens).

> **Analogia.** O cofre é a sua casa; a página publicada é uma carta que você manda
> pelo correio. Quem recebe a carta lê tudo o que está nela, e isso é o objetivo. O
> cuidado está em três coisas: não pôr no envelope nada além da carta (nem o rascunho,
> nem os comentários na margem, nem o endereço das outras cartas), escolher bem o
> carteiro (você mesmo, na opção 1; um serviço nosso, na opção 2) e saber que uma carta
> entregue não volta para a gaveta.

## Sumário

- [A regra que vale para as três opções](#a-regra-que-vale-para-as-três-opções)
- [Opção 1 · Exportar o site, no aparelho](#opção-1--exportar-o-site-no-aparelho)
- [Opção 2 · Publicar por link, na nuvem paga](#opção-2--publicar-por-link-na-nuvem-paga)
- [Opção 3 · Site do cofre](#opção-3--site-do-cofre)
- [Comparação](#comparação)
- [Custo: como vai ser medido](#custo-como-vai-ser-medido)
- [Abuso e lei](#abuso-e-lei)
- [Recomendação](#recomendação)
- [O que fica em aberto](#o-que-fica-em-aberto)

## A regra que vale para as três opções

O que sai do cofre é uma **cópia montada no aparelho, só do que você escolheu**. Isso
se desdobra em cinco regras, que o código de qualquer uma das opções vai seguir e que
os testes da entrega correspondente vão conferir:

1. **Só o texto da nota.** Ficam de fora os comentários ancorados e as sugestões da
   fase 17, os retratos do manuscrito, o histórico de edições do Loro, as conversas do
   agente, os vetores da busca por sentido e os metadados do manifesto (nomes de pastas,
   DOIs, modelos de capa). A página nasce do HTML que o motor Quarkdown já devolve
   (`Rendered.html` e `Rendered.css`, em `crates/qn-engine-client/src/lib.rs`), não do
   documento Loro.
2. **Links para fora da seleção viram um texto fixo.** Um link da fase 18 guarda só o id
   da nota (`[[qn:uuid]]`, em `crates/qn-core/src/links.rs`), sem rótulo escrito por
   você. Por isso, um link para uma nota que não foi exportada vira o texto fixo "uma nota
   não publicada", sem o id, sem endereço e sem o título da nota de destino, como o app
   já faz num aparelho que não tem a nota. Sem essa regra, publicar uma nota revelaria o
   título de cada nota privada citada nela, porque a prévia mostra esses títulos. Links
   entre notas exportadas juntas viram links entre páginas.
3. **HTML limpo e sem script.** O texto da página passa pelo mesmo DOMPurify que já
   limpa a prévia (`sanitize` em `apps/desktop/src/preview/Preview.tsx`). A matemática sai
   pronta do KaTeX, já em HTML e CSS. Aquele `sanitize` usa só o perfil de HTML e
   apagaria um SVG posto dentro da página; por isso cada diagrama Mermaid vira um arquivo
   `.svg` à parte, limpo com o perfil de SVG do DOMPurify e mostrado por `<img>`. Um SVG
   aberto por `<img>` é desenhado como imagem: o navegador não roda script nem carrega
   nada de fora a partir dele. Assim a página não precisa rodar nenhum script para ser
   lida. A página exportada (opção 1) e a página publicada sem senha (opção 2) levam uma
   política de conteúdo própria, em `<meta http-equiv="Content-Security-Policy">`, que
   proíbe scripts, formulários e conexões, e permite só imagens, estilos e fontes da
   própria pasta. A página com senha da opção 2 é a única exceção: a política dela libera
   um só script, o de abrir a página, pelo resumo (`'sha256-…'`) da versão publicada no
   repositório, e nada mais.
4. **Anexos limpos.** Imagens e PDFs entram só se a nota os mostra. Hoje o cofre só
   aceita PDF como anexo, conferido pelo tamanho e pela assinatura do arquivo
   (`check_pdf` em `crates/qn-core/src/attachment.rs`), e um PDF entra pela cópia limpa
   que o processo isolado da fase 14 já faz (`qn_leitor::clean_pdf`). Isso não é uma
   defesa geral contra executáveis e outros tipos. A entrega 2 acrescenta, dentro do
   mesmo processo isolado (a fase 14 manda ler formato de arquivo só ali), a lista fechada
   dos tipos que podem sair numa página (PDF, JPEG, PNG e o SVG dos diagramas), conferidos
   pela assinatura do arquivo e não pelo nome, com limite de tamanho, e a retirada dos
   blocos de metadados de JPEG e PNG, onde ficam a câmera, a data e o GPS da foto. O nome do arquivo
   na pasta é sorteado, para não levar o nome original do anexo, que no cofre fica
   cifrado no manifesto.
5. **Publicar é um ato seu, nota por nota**, com um aviso claro na primeira vez: a cópia
   sai sem a cifra do cofre e, uma vez entregue, não dá para garantir que ninguém a
   guardou.

## Opção 1 · Exportar o site, no aparelho

**O que é.** O app grava numa pasta escolhida por você um pequeno site: uma página HTML
por nota, o CSS do motor, as fontes do KaTeX e as imagens limpas. Você hospeda onde
quiser: GitHub Pages, Cloudflare Pages, a VPS da fase 0 ou um pendrive. O app não sobe
nada para lugar nenhum.

**Ameaças.**

- *Quem lê a página* vê o que está nela, e nada mais, pelas regras acima. O risco que
  sobra é o de uma regra falhar: um comentário ou um título de nota privada escapar para
  o HTML. É por isso que a entrega 2 traz um teste igual ao `nada_em_claro.rs` da fase
  10: ele monta um cofre com frases plantadas em comentários, sugestões, retratos,
  notas privadas linkadas e nomes de anexos, exporta, e reprova a CI se alguma frase
  aparecer em qualquer arquivo da pasta.
- *Quem hospeda a pasta* (GitHub, Cloudflare, você mesmo) vê o mesmo que quem lê a
  página. Não recebe chave, cofre nem nada do Sync.
- *Uma página maliciosa* não entra pelo caminho de volta: exportar só escreve, nunca lê
  a pasta de destino.
- *A pasta fica fora do cofre*, em claro, como já acontece com o PDF salvo em Downloads
  (achado 10 do modelo de ameaças). Apagar a nota para sempre não apaga a pasta.
  Apagar a pasta no computador também não tira do ar a cópia que você já subiu para o
  GitHub Pages ou outra hospedagem: para despublicar, é preciso apagar lá também. O aviso
  da exportação diz isso.

**Custo para nós:** zero de servidor. É trabalho de código no aparelho.

**Dependências do plano:** só a fase 18, que já está feita. Não espera a fase 0, a
cobrança nem a nuvem.

## Opção 2 · Publicar por link, na nuvem paga

**O que é.** Um clique envia a página já montada (as mesmas regras da opção 1) para um
serviço nosso, que devolve um endereço do tipo `pub.<domínio>/<código>`. Tem
despublicar, validade, página com senha e, depois, domínio próprio. O plano descreve o
serviço na seção "O que precisaríamos para a versão paga" da fase 19.

**Ameaças.** Esta opção acrescenta três atacantes novos ao modelo de ameaças, descritos
na seção [Publicação na web](MODELO-DE-AMEACAS.md#publicação-na-web-fase-19):

- **Operador ou invasor do serviço de publicação.** Lê toda página publicada sem senha,
  porque ela está ali para ser lida. Não vê o cofre, a chave nem o Sync, que moram em
  outro serviço, outro banco e outro domínio. A separação de domínio existe para que uma
  falha na vitrine (um XSS numa página publicada, um cookie roubado) não alcance a conta
  do Sync. O domínio das páginas não guarda sessão nenhuma.
- **Quem lê uma página com senha no navegador.** O aparelho cifra cada arquivo da página
  (HTML, CSS, imagens) antes de enviar, com uma chave sorteada para ela, e o serviço só
  recebe e guarda a versão cifrada. A chave viaja
  depois do `#` do endereço, que o navegador não envia. Quem rouba o armazenamento do
  serviço não lê a página. Mas o script que abre a página no navegador é entregue pelo
  próprio serviço; um serviço comprometido pode trocá-lo por um que leia a chave e a
  mande embora. Isso é um limite declarado, não uma garantia: no navegador, a proteção é
  contra vazamento do que está guardado, não contra o serviço. A garantia completa só
  existe abrindo o link pelo Quark Notes, que usa o código já instalado e nunca roda
  script vindo do serviço. O resumo (hash) do script fica no repositório, e um monitor
  fora do serviço compara o script servido com esse resumo. Isso detecta a troca depois;
  não a impede.
- **Quem abusa da vitrine.** Spam, phishing, malware em anexo, conteúdo ilegal. Um
  domínio de vitrine que hospeda phishing acaba em listas de bloqueio dos navegadores, e
  é mais um motivo para ele ser separado do domínio do app e do Sync. O serviço confere
  de novo a lista fechada de tipos da regra 4 em tudo o que recebe sem senha (o aparelho
  pode ter sido adulterado), e o de uma página com senha, que ele não consegue ler, fica
  limitado por tamanho e quantidade; cada conta tem limite de páginas e de espaço; e
  existe canal de denúncia com retirada.

**O que continua verdadeiro:** o teste de texto em claro do Sync continua sem achar nada
de uma nota publicada, porque a página nunca passa pelo Sync.

**Custo para nós:** um serviço a mais para operar (processo, banco, armazenamento, CDN,
monitor), mais o trabalho de abuso e o jurídico, que é o que mais pesa. O número vem da
medição descrita adiante.

**Dependências do plano:** fase 0 (a VPS), a conferência de tipos da regra 4 (feita no
aparelho pela entrega 2; falta repeti-la no serviço) e a cobrança.

## Opção 3 · Site do cofre

**O que é.** Uma pasta inteira publicada como site, com menu, busca e grafo, como um
pequeno Obsidian Publish.

**Ameaças.** As da opção 2, com uma a mais: uma pasta muda com o tempo, e uma nota nova
posta nela pode ser publicada sem que você se lembre de que a pasta é pública. A busca do
site precisa de um índice publicado junto, que é mais uma cópia do texto. Por isso, se
vier, esta opção publica só quando você manda, nunca sozinha a cada edição.

**Custo para nós:** o da opção 2, com mais tráfego e mais armazenamento por conta.

**Dependências do plano:** a opção 2 funcionando e medida.

## Comparação

| | Opção 1 · Exportar | Opção 2 · Publicar por link | Opção 3 · Site do cofre |
|---|---|---|---|
| Onde a página fica | Onde você hospedar | No nosso serviço | No nosso serviço |
| Precisa de servidor nosso | Não | Sim | Sim |
| Atacantes novos | Nenhum além de quem lê | Operador do serviço, abuso | Os da opção 2, mais publicar sem querer |
| Página com senha | Não (você escolhe a hospedagem) | Sim, com o limite do navegador | Sim, com o mesmo limite |
| Despublicar | Você apaga a pasta e a cópia na hospedagem | Apaga do armazenamento e da CDN | Idem |
| Obrigações legais nossas | Nenhuma | Denúncia, retirada, registro | Idem, maiores |
| Pode sair antes do deploy | Sim | Não | Não |

## Custo: como vai ser medido

O plano pede o número medido, não estimado. Nenhuma das peças a medir existe hoje, e
elas chegam em momentos diferentes, então a medição é feita em três etapas, cada uma
quando o que ela mede existir, e este documento ganha os números a cada etapa:

- **Depois da entrega 2** (exportar o site), no aparelho: o passo 1.
- **Quando a entrega 2 estiver pronta e a VPS da fase 0 estiver de pé**, o que vier por
  último: os passos 2 e 3, servindo as pastas exportadas como arquivos estáticos na
  própria VPS, com o armazenamento e a CDN escolhidos lá. Se a fase 0 terminar antes da
  entrega 2, estes passos esperam a entrega 2; se a entrega 2 vier antes, esperam a VPS.
- **Antes da entrega 3**, com um protótipo do serviço de publicação na VPS: os passos 4 e
  5. A entrega 3 só começa com esses números na mão.

O método fica fixado aqui para que a medição não dependa de quem a faz:

1. **Tamanho das páginas.** Exportar (opção 1) um conjunto de notas de verdade: 20 notas
   de texto curtas, 20 longas com matemática e tabelas, e 10 com imagens. Anotar o
   tamanho de cada pasta, a mediana e o percentil 95, separando texto e CSS de imagens e
   fontes.
2. **Armazenamento.** Com o tamanho medido, quanto custa guardar 1 000 páginas por mês
   no armazenamento de objetos escolhido para a VPS.
3. **Tráfego.** Quantos bytes uma visita baixa (página mais imagens, com e sem a CDN
   aquecida) e quanto custam 10 000 visitas por mês no plano da CDN escolhida.
4. **Processo.** Memória e CPU do protótipo do serviço de publicação parado e sob 50
   pedidos por segundo, na própria VPS, para saber se ele cabe na máquina do Sync ou pede
   outra.
5. **Operação.** Horas por mês estimadas para denúncias e retiradas, a partir do que os
   serviços parecidos publicam nos seus relatórios de transparência, conferido na época.

Já dá para afirmar, sem número, onde o custo pesa: páginas de texto são pequenas, e o que
cresce é imagem e anexo. Por isso o plano pago limita espaço e quantidade de páginas.

## Abuso e lei

Hospedar páginas de terceiros traz obrigações que um cofre cifrado não tem. Esta é a
lista do que precisa estar decidido antes de abrir a opção 2, **a conferir com
orientação jurídica** (os artigos abaixo foram citados de memória e serão conferidos no
texto oficial antes de qualquer decisão):

- **Marco Civil da Internet (Lei 12.965/2014).** Um provedor de aplicação organizado como
  empresa guarda registros de acesso à aplicação por seis meses (art. 15); a
  responsabilidade por conteúdo de terceiros, em regra, nasce de ordem judicial
  descumprida (art. 19), com exceção para imagens íntimas divulgadas sem consentimento,
  que pedem retirada após notificação da vítima (art. 21). O registro exigido é de
  acesso (quem, quando, de onde), não do conteúdo das notas privadas, que continua fora
  do nosso alcance.
- **LGPD.** O registro de acesso é dado pessoal: base legal, prazo e descarte definidos,
  e o mesmo vale para o canal de denúncia. A publicação entra no documento de
  conformidade da fase 20 (`docs/CONFORMIDADE.md`) como mais uma operação de tratamento.
- **Usuários na União Europeia.** O GDPR vale do mesmo jeito, e a Lei dos Serviços
  Digitais (DSA) pede, para quem hospeda conteúdo, um mecanismo de notificação e ação.
- **Termos de uso da publicação**, separados dos do app: o que é proibido publicar, como
  denunciar, como a retirada funciona e como contestar.
- **Limites técnicos contra abuso:** páginas e espaço por conta, taxa de publicação,
  bloqueio de tipos de anexo, `noindex` por padrão e retirada que apaga também da CDN.

## Recomendação

1. **Fazer a opção 1 agora**, como entrega 2 da fase 19, antes do deploy. Ela resolve o
   pedido mais comum (mostrar uma nota, um artigo ou um resumo a quem não usa o app),
   não cria atacante novo, não custa servidor e não cria obrigação legal para nós. É
   também o motor das outras duas: a opção 2 envia a pasta que a opção 1 grava (cifrada
   no aparelho antes do envio, quando a página tem senha), então as cinco regras e o
   teste das frases plantadas ficam prontos desde já.
2. **Deixar a opção 2 para a versão em nuvem paga**, depois da fase 0, da cobrança e da
   revisão jurídica, como o plano já diz. Quando vier, a página com senha abre de verdade
   só pelo app; no navegador, o aviso diz o limite com todas as letras.
3. **Não fazer a opção 3 por enquanto.** Ela só vale a pena se a opção 2 for usada, e
   traz o risco de publicar sem querer.

## O que fica em aberto

- **Os números do custo**, medidos nas três etapas da seção de custo: depois da
  entrega 2; com a entrega 2 pronta e a VPS da fase 0 de pé; e antes da entrega 3.
- **A revisão jurídica** da seção anterior, antes de abrir a opção 2.
- **A escolha do armazenamento de objetos e da CDN**, na fase 0.
