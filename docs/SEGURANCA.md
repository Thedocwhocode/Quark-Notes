# Segurança do Quark Notes

Voltar ao [README](../README.md)

O [documento de conformidade](CONFORMIDADE.md) liga cada controle às normas (HIPAA, ISO 27001, SOC 2, GDPR, LGPD) e ao teste que o prova.

## Modelo de segurança

![Hierarquia de chaves](diagrams/chaves.png)

A analogia é a de um prédio com chaveiro mestre:

1. **A senha** abre o chaveiro, via Argon2id. Ela nunca sai do aparelho e é apagada da memória logo depois do uso.
2. **A chave mestra** fica no chaveiro e deriva, com HKDF, as chaves de cada função (cofre local, identidade, sincronização).
3. **Cada nota** tem a sua própria chave. Compartilhar uma nota é entregar uma cópia dessa chave, selada para a outra pessoa com um envelope híbrido (X25519 e ML-KEM-1024). Um convite novo espera a pessoa ter a chave ML-KEM; quem já está na nota e ainda não abriu uma versão do app que a tenha recebe a cópia só com X25519.
4. **Cada aparelho** tem uma identidade Ed25519 que assina a autenticação de cada conexão; o servidor confere a assinatura sem conseguir ler o conteúdo.

O que o servidor vê: identificadores aleatórios, tamanhos e horários. O que ele
nunca vê: títulos, textos, desenhos, nomes de contatos ou chaves. A lista completa de
quem pode atacar, do que cada um consegue ver e do que ainda falta fechar está no
[modelo de ameaças](MODELO-DE-AMEACAS.md).

**As portas do cofre** seguem o mesmo padrão de entrada do MedGap e do Vaga Zero
(OWASP ASVS), adaptado a um app sem contas por e-mail:

- **Senha nova** precisa de 12 caracteres e de não ser adivinhável (zxcvbn, offline,
  nota 3 de 4). O medidor da tela e a regra que recusa a senha são o mesmo código Rust.
- **Erros seguidos** na senha ou nas 24 palavras: 5 tentativas livres, depois uma espera
  que dobra (30 s até 15 min) e sobrevive a reiniciar o app.
- **Trocar a senha** pede a atual antes.
- **As 24 palavras** são conferidas na criação do cofre: três delas, escolhidas ao acaso, são
  digitadas de volta. Se o app fechar antes, o cofre pede as 24 a cada abertura, até que elas o
  abram. Quem não as anotou pode trocá-las por novas, que passam pela mesma conferência.
- **No servidor**, que não recebe senha nenhuma, há tetos por endereço para conexões,
  logins com assinatura falsa, contas novas e buscas de vínculo. Atrás de um proxy,
  `QN_CLIENT_IP_HEADER` diz de qual cabeçalho ler o endereço real.

| | |
|:---:|:---:|
| ![Senha fraca recusada](screenshots/11-senha-fraca.png) | ![Senha boa aceita](screenshots/12-senha-boa.png) |
| **Senha fraca.** O medidor fica vermelho e a tela explica por quê; o botão não libera. | **Senha boa.** Uma frase de palavras ao acaso passa, e o botão libera. |
| ![Trocar a senha](screenshots/13-trocar-senha.png) | ![Espera depois de erros](screenshots/14-espera-apos-erros.png) |
| **Trocar a senha.** Pede a senha atual; as 24 palavras continuam as mesmas. | **Erros seguidos.** Depois de cinco, o cofre pede uma espera antes da próxima tentativa. |

## Verificação de segurança

Três scanners rodam como ganchos do git, cada um num contêiner com versão fixada
por digest (`scripts/seguranca/versoes.env`), nunca `latest`. Pense neles como três
porteiros: um revista o que entra no histórico, os outros dois revistam o que sobe.

| Quando | Ferramenta | O que procura |
|---|---|---|
| `git commit` | TruffleHog | chaves, tokens e senhas no que está no stage (sem rede, sem testar a credencial achada) |
| `git push` | Semgrep | padrões perigosos no código novo em relação à `main`: regras do registro para Rust, TypeScript e React, mais as do projeto em `scripts/seguranca/semgrep-local.yml` |
| `git push` | Trivy | dependências com falha conhecida (alta ou crítica, com correção disponível) em `Cargo.lock` e `pnpm-lock.yaml`, e configuração insegura |

Os três são estáticos: leem só os arquivos deste repositório e nunca acessam um
endereço publicado. Não aponte nenhum deles para produção.

Precisa do Docker (ou `QN_CONTAINER=podman`). Para ligar neste clone:

```bash
./scripts/seguranca/ativar.sh
```

Sem o Docker rodando, o gancho falha em vez de passar calado. Para um push de
emergência, `QN_SEGURANCA=pular git push` (o aviso aparece na tela). Varreduras
completas, à mão:

```bash
./scripts/seguranca/rapido.sh --tudo          # Semgrep e Trivy no repositório inteiro
./scripts/seguranca/segredos.sh --historico   # TruffleHog em todo o histórico
```

Os relatórios (SARIF do Semgrep, JSON do Trivy) ficam em `relatorios/seguranca/`,
fora do git. Exceções do Trivy vão em `.trivyignore.yaml`, sempre com motivo e data
de validade; um falso positivo do Semgrep se cala com `// nosemgrep: <id>` e o motivo.

### Os mesmos porteiros no GitHub

O workflow `seguranca` roda os três scanners, nas mesmas versões, em todo pull
request, em todo push na `main` e toda segunda de manhã (dependência antiga também
ganha falha nova). Quem não ligou os ganchos, ou pulou um, passa por aqui do mesmo
jeito. No pull request o Semgrep olha só o que o ramo trouxe; na `main` e na rodada
semanal, o repositório inteiro. Os relatórios ficam como artefato da execução.

### Teste de penetração

Os scanners procuram padrões conhecidos. O teste de penetração faz outra coisa: põe
um atacante de verdade diante da criptografia e do servidor e confere que cada
tentativa falha fechada, com erro e sem pânico. A imagem é a do serralheiro que, em
vez de ler a especificação da fechadura, tenta abri-la com grampo, chave falsa e
pé de cabra.

O atacante imaginado tem o servidor, o banco ou a rede. Ele tenta:

| Ataque | Onde | Resultado |
|---|---|---|
| Trocar um único bit de qualquer texto cifrado (nonce, corpo, etiqueta), cortar ou emendar bytes | `qn-crypto` | recusado: a etiqueta Poly1305 não fecha |
| Mover o conteúdo de uma nota para outra, de um tipo para outro, ou de uma versão de chave para outra | `qn-crypto` | recusado: o dado associado amarra nota, tipo e versão |
| Repetir uma atualização em outra nota, ou mudar o cabeçalho dela | `qn-crypto` | recusado; repetir na mesma nota não muda nada |
| Alterar qualquer campo do cabeçalho do cofre, remover o MAC ou a ligação de aparelho | `qn-crypto` | recusado pela senha e pelas 24 palavras |
| Servir um cabeçalho antigo, que uma senha vazada ainda abre, ou emendar partes dele no novo | `qn-crypto` | recusado: o aparelho lembra a geração mais alta |
| Rebaixar o Argon2 no cabeçalho, ou inflá-lo para esgotar memória e tempo | `qn-crypto` | recusado, sem gastar a memória |
| Forjar, redirecionar ou reetiquetar um envelope de compartilhamento; usar uma chave X25519 de ordem baixa | `qn-crypto` | recusado: assinatura Ed25519 e checagem do segredo |
| Forjar, emendar ou reetiquetar uma época de chave; repetir uma época antiga | `qn-crypto` | recusado; a antiga é barrada pela versão |
| Achar segredos no texto de depuração (`{:?}`) | `qn-crypto` | só aparece `<redacted>` |
| Despejar milhares de bytes aleatórios e JSON hostil em todos os leitores | `qn-crypto` | nenhum pânico |
| Repetir um login capturado, assinar para outro servidor, emendar o aparelho de um no perfil de outro | servidor | recusado: o desafio é novo a cada conexão |
| Mandar comandos antes do login, logar duas vezes na mesma conexão | servidor | recusado; cinco erros fecham a conexão |
| Quadros malformados, CBOR com tamanho absurdo, 200 mil níveis de aninhamento, quadro acima do teto, uma rajada de lixo em 50 conexões | servidor | a conexão cai, o servidor continua atendendo |

Os testes estão em `crates/qn-crypto/tests/ataques.rs` e
`crates/qn-sync-server/tests/ataques.rs`, rodam no portão e, sozinhos, com:

```bash
./scripts/seguranca/penetracao.sh
```

Tudo roda em memória e em `127.0.0.1`. Nunca aponte estes testes, nem nada
parecido, para o servidor publicado. O portão também confere que o parâmetro de
teste que desliga o piso do Argon2 (`insecure-test-params`) não entra no build do
app nem no do servidor.
