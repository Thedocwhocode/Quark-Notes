# Conformidade do Quark Notes

Voltar ao [README](../README.md) · [Segurança](SEGURANCA.md) · [Modelo de ameaças](MODELO-DE-AMEACAS.md) · [Roteiro de incidente](ROTEIRO-DE-INCIDENTE.md)

Este documento liga cada controle de segurança e de privacidade do código ao item de
cada norma e à evidência que mostra o controle funcionando: um teste automático, um
passo do CI ou um documento. Ele é a pasta que se entrega ao auditor, com as abas já
etiquetadas.

**O que ele não é:** uma declaração de que o Quark Notes é certificado ou de que
"cumpre" HIPAA, ISO 27001, SOC 2, GDPR ou LGPD. Nenhum código certifica nada. As normas
pedem também gestão, contratos, análise de risco e, em alguns casos, um auditor externo
observando o serviço em produção (veja [O que fica fora do código](#o-que-fica-fora-do-código)).
Os números abaixo dizem **onde o auditor deve olhar**, não que o item está cumprido.

Analogia: o código é a cozinha de um restaurante com termômetros, etiquetas de validade
e câmeras. A vigilância sanitária ainda precisa vir, olhar e assinar; o que este
documento faz é deixar cada termômetro apontado para o item da ficha de inspeção que ele
atende.

## Versões das normas conferidas

Os números foram conferidos em 22 de dezembro de 2026 contra estes textos. Só os
números e os títulos curtos aparecem aqui; o texto das normas pagas (ISO) não é copiado.

| Norma | Versão conferida | Fonte |
|---|---|---|
| HIPAA (Security, Privacy e Breach Notification Rules) | 45 CFR Part 164, eCFR atualizado até 22/10/2026 | <https://www.ecfr.gov/current/title-45/subtitle-A/subchapter-C/part-164> |
| GDPR | Regulamento (UE) 2016/679, texto original no JO L 119 de 4/5/2016 (CELEX 32016R0679) | <https://eur-lex.europa.eu/legal-content/EN/TXT/HTML/?uri=CELEX:32016R0679> |
| LGPD | Lei nº 13.709/2018, texto compilado com as alterações até a Lei nº 15.352/2026 | <https://www.planalto.gov.br/ccivil_03/_ato2015-2018/2018/lei/L13709compilado.htm> |
| Comunicação de incidente (Brasil) | Resolução CD/ANPD nº 15/2024, DOU de 26/4/2024 | <https://www.in.gov.br/en/web/dou/-/resolucao-cd/anpd-n-15-de-24-de-abril-de-2024-556243024> |
| ISO/IEC 27001 | Edição de 2022, Anexo A (números e títulos curtos) | norma paga da ISO; títulos conferidos em listas públicas do Anexo A |
| SOC 2 | Trust Services Criteria do AICPA de 2017, com os pontos de foco revisados em 2022 (TSP 100) | PDF público do AICPA |

A Lei nº 15.352/2026 mudou o nome da ANPD para **Agência Nacional de Proteção de Dados**
(LGPD, art. 55-A). A Resolução nº 15/2024 é anterior e ainda usa o nome antigo; os dois
nomes se referem ao mesmo órgão.

## Controles, evidências e itens das normas

Cada controle tem três partes: o que o código faz, como provar que faz (o que um auditor
pode rodar ou ler) e os itens das normas. Os itens marcados com † são o lugar principal;
os outros completam. Os testes rodam com `cargo test` (Rust) e `npx vitest run` (janela)
e estão no CI do repositório, no passo `gate` de `.github/workflows/ci.yml`. As
variantes contra um banco de dados de verdade (`nothing_reaches_the_database_in_clear`
e o teste `database` do servidor) rodam em outro passo, `sync-db`, que liga um banco (Postgres e pgrust)
e define `QN_TEST_DATABASE_URL` e `QN_REQUIRE_DB=1`; sem essas variáveis, elas não
conferem banco nenhum.

### 1. Cifra em repouso e em trânsito

**O que faz.** O cofre local é um banco SQLCipher com chave de 256 bits derivada da
senha (Argon2id e HKDF). As notas viajam pelo Sync cifradas de ponta a ponta, por cima
do TLS. O som e a transcrição de cada reunião são selados também com chaves da própria
reunião (v0.10.29). A memória do núcleo em Rust com texto e chaves do cofre é apagada
quando o cofre fecha; o texto mostrado na janela fica na memória do JavaScript até o app
fechar (veja [Limites conhecidos](#limites-conhecidos)).

**Evidência.**
- `crates/qn-core/tests/disco_cofre.rs`, `nothing_the_app_writes_is_in_clear`: procura no
  disco o texto que o app escreveu e não acha nada em claro.
- `crates/qn-disco/tests/disco.rs`, `nothing_on_disk_is_in_clear`.
- `crates/qn-sync-client/tests/nada_em_claro.rs`, `nothing_the_user_writes_leaves_in_clear`
  e `nothing_reaches_the_database_in_clear`: o servidor e o banco dele não recebem nada
  em claro.
- `crates/qn-store/tests/memoria.rs`, `leftovers_of_closed_vault_are_wiped`: depois de
  fechar o banco do cofre, a memória de um processo de teste não guarda o texto nem a
  chave. O teste não cobre a memória da janela do app.
- `crates/qn-store/src/lib.rs`, `a_meeting_is_sealed_with_keys_of_its_own`.
- Hierarquia de chaves em [SEGURANCA.md](SEGURANCA.md) e revisão das primitivas em
  [REVISAO-DAS-PRIMITIVAS.md](REVISAO-DAS-PRIMITIVAS.md).

| HIPAA | ISO 27001 | SOC 2 | GDPR | LGPD |
|---|---|---|---|---|
| 164.312(a)(2)(iv)†, 164.312(e)(1)†, 164.312(e)(2)(ii) | A.8.24† | CC6.1†, CC6.7† | art. 32(1)(a)†; art. 34(3)(a) (dispensa avisar os titulares só se a cifra torna o dado ininteligível para quem o obteve, o que não vale se a chave vazou junto) | art. 46†; art. 48 § 3º (o juízo da gravidade considera se o dado estava protegido) |

### 2. Diário de acesso às notas sensíveis

**O que faz.** Abrir a gaveta, abrir, exportar, compartilhar, desmarcar, mandar para a
lixeira e apagar uma nota marcada como sensível escreve uma linha num diário local, só
de acréscimo, encadeado por resumo SHA-256 e cifrado no cofre. A linha é escrita **antes**
do ato: sem linha, sem acesso (v0.10.25).

**Evidência.**
- `apps/desktop/src-tauri/tests/sensitive_access.rs`, `each_use_of_a_sensitive_note_writes_one_line`.
- `crates/qn-store/src/access.rs`: `the_table_refuses_a_change_or_a_removal`,
  `a_line_changed_taken_out_or_cut_from_the_end_shows` e
  `a_line_rewritten_with_its_own_hash_breaks_the_next` (integridade da corrente).
- A janela "Diário de acesso", em Segurança, mostra as linhas e diz se a corrente fecha.

| HIPAA | ISO 27001 | SOC 2 | GDPR | LGPD |
|---|---|---|---|---|
| 164.312(b)†, 164.312(c)(1) (integridade), 164.308(a)(1)(ii)(D) (só se alguém revisar o diário) | A.8.15† | CC7.2 (só se o diário for revisado como monitoramento) | art. 5(2)†, art. 32 | art. 6º, X†; art. 46 |

### 3. Nota e pasta sensíveis

**O que faz.** Uma marca por nota ou pasta: a nota marcada só abre com a senha do cofre
(a "gaveta", por 5 minutos), nunca vai para IA de nuvem (só o modelo deste computador
lê), fica fora da busca, das respostas, das exportações, do site exportado e dos
derivados enquanto a gaveta está fechada, e só sai numa exportação quando a pessoa
confirma (v0.10.19 a v0.10.24). Um servidor MCP ou uma CLI para agentes externos, quando
existirem, também terão de recusar notas marcadas (requisito registrado no
[plano](PLANO-DE-MATURIDADE.md); ainda não há MCP no app).

**Evidência.**
- `apps/desktop/src-tauri/tests/sensitive.rs`: `a_marked_note_is_refused_until_the_password_is_given`
  e `a_marked_folder_guards_the_notes_below_it`.
- `apps/desktop/src-tauri/tests/sensitive_ai.rs`, `a_guarded_note_goes_to_the_model_here_even_with_the_cloud_on`.
- `apps/desktop/src-tauri/tests/export_everything.rs`,
  `every_note_goes_out_whole_and_the_sensitive_ones_only_when_asked`.
- Os demais casos em `apps/desktop/src-tauri/tests/sensitive_derived.rs`,
  `apps/desktop/src-tauri/tests/sensitive_library.rs` e
  `apps/desktop/src-tauri/tests/sensitive_manuscript.rs`.

| HIPAA | ISO 27001 | SOC 2 | GDPR | LGPD |
|---|---|---|---|---|
| 164.312(a)(1)† (controle de acesso); 164.502(b) (mínimo necessário, para o bloqueio da IA de nuvem) | A.5.12†, A.5.13, A.8.12 | C1.1† | art. 25†, art. 32; art. 9 como contexto (dados de saúde) | art. 46 § 2º†, art. 6º, III; art. 11 como contexto (dados sensíveis) |

### 4. Bloqueio por inatividade

**O que faz.** O cofre fecha sozinho depois de um tempo sem uso: 15 minutos por padrão e
até 8 horas, escolhido pela pessoa em cada aparelho (a escolha não é sincronizada). O tempo é contado no Rust
pelo maior entre o relógio contínuo e o de parede, então um computador que dormiu ou um
relógio atrasado não deixa o cofre aberto (v0.10.18). A pessoa pode desligar o
bloqueio (valor 0); quem precisa do controle numa organização deve orientar a não
desligá-lo.

**Evidência.** `apps/desktop/src-tauri/tests/idle.rs`:
`a_vault_left_unused_closes_once_the_default_wait_passes`,
`a_computer_asleep_counts_by_the_wall_clock`,
`a_wall_clock_set_back_does_not_keep_the_vault_open` e
`the_wait_is_kept_per_vault_and_never_means_never` (o tempo escolhido fica com o cofre
neste aparelho, e 0 desliga mesmo).

| HIPAA | ISO 27001 | SOC 2 | GDPR | LGPD |
|---|---|---|---|---|
| 164.312(a)(2)(iii)† | A.8.1†, A.7.7 | CC6.1† | art. 32† | art. 46† |

### 5. Consentimento de gravação de reunião

**O que faz.** Antes da primeira reunião o app mostra uma explicação fixa sobre o
consentimento dos outros. O som do computador (as outras pessoas) só é gravado com
confirmação daquela reunião. O que foi combinado (fontes, guarda do som, transcrição,
separação de vozes, prazo da transcrição, versão do app) fica registrado junto da
reunião e continua lá mesmo depois de o som e o texto saírem (v0.10.13 e v0.10.30).

O que o app registra é a confirmação de quem grava, a cada reunião, de que pode gravar o
som do computador. Ele não registra o consentimento de cada participante nem quem o deu.
Para provar o consentimento (GDPR, art. 7(1); LGPD, art. 8º, § 2º), a organização ainda
precisa de um registro próprio, como o aviso no convite ou o aceite dito no começo da
reunião; o registro do app ajuda a mostrar o que foi combinado, mas não basta sozinho.

**Evidência.** `apps/desktop/src-tauri/tests/meeting.rs`:
`no_meeting_starts_before_the_consent_explanation_and_it_is_remembered`,
`a_kept_meeting_saves_each_source_on_its_own_channel` (recusa sem a confirmação do som
do computador), `a_discarded_meeting_keeps_only_the_record_of_what_was_agreed` e
`a_transcript_deadline_is_kept_only_with_a_transcript`.

| HIPAA | ISO 27001 | SOC 2 | GDPR | LGPD |
|---|---|---|---|---|
| não se aplica diretamente | A.5.34† | P2.1†, P1.1 (aviso) | art. 6†, art. 7(1)† (provar o consentimento; o registro do app ajuda, não basta), art. 13 | art. 7º†, art. 8º, § 2º† (ônus da prova do consentimento; idem) |

### 6. Prazo de guarda e apagamento pelas chaves

**O que faz.** O som de uma reunião pode ser guardado por até 90 dias; a transcrição,
sem prazo ou por 7, 30, 90 ou 365 dias. Vencido o prazo, a limpeza que roda a cada
minuto com o cofre aberto (ou na próxima abertura, se ele estiver trancado no dia) apaga os pedaços e destrói a chave daquela parte, e o registro de escrita do
banco é esvaziado (com nova tentativa a cada rodada se outra leitura o segura). As
páginas antigas no disco deixam de abrir mesmo com a senha do cofre (v0.10.29 e
v0.10.30). As notas comuns vão para a lixeira e saem dela para sempre quando a pessoa
apaga.

**Evidência.**
- `crates/qn-core/tests/meeting.rs`: `kept_sound_erases_itself_the_chosen_days_after_the_meeting_ends`
  e `a_transcript_erases_itself_the_chosen_days_after_the_meeting_ends`.
- `crates/qn-store/src/lib.rs`: `the_sound_goes_with_its_key_and_the_transcript_stays`,
  `the_transcript_goes_with_its_key_when_its_time_runs_out` e
  `an_old_page_held_by_a_reader_is_cut_on_the_next_round`.
- `apps/desktop/src-tauri/tests/meeting.rs`, `the_cleanup_round_erases_sound_on_its_day_without_anyone_looking`.

| HIPAA | ISO 27001 | SOC 2 | GDPR | LGPD |
|---|---|---|---|---|
| 164.310(d)(2)(i)† (descarte) | A.8.10† | C1.2†, P4.2, P4.3 | art. 5(1)(e)† | art. 16†, art. 15 |

### 7. Direitos do titular: acesso, portabilidade e eliminação

**O que faz.** "Exportar tudo" grava numa pasta nova todas as notas em JSON e Markdown,
os anexos limpos, as referências em CSL-JSON e um manifesto (v0.10.26). "Apagar a conta"
pede ao servidor do Sync que apague a conta inteira, espera a confirmação, apaga o cofre
deste computador e salva um comprovante (v0.10.27 e v0.10.28). Uma cópia restaurada do
servidor apaga de novo as contas já apagadas (`qn-sync-server apagar-contas`).

**Evidência.**
- `apps/desktop/src-tauri/tests/export_everything.rs`,
  `every_note_goes_out_whole_and_the_sensitive_ones_only_when_asked`.
- `apps/desktop/src-tauri/tests/sync.rs`, `deleting_the_account_erases_this_computer_and_tells_the_other`.
- `crates/qn-core/src/sync.rs`, `deleting_the_account_is_asked_once_and_its_answer_heard`.
- `crates/qn-sync-server/tests/server.rs`, `deleting_leaves_only_a_closed_id_in_memory`
  e, contra um banco de verdade, o teste `database` do mesmo arquivo (passo `sync-db`):
  o servidor guarda só o id fechado da conta.

| HIPAA | ISO 27001 | SOC 2 | GDPR | LGPD |
|---|---|---|---|---|
| 164.524† (acesso e cópia eletrônica); a HIPAA não tem direito de eliminação | A.5.34† | P5.1†, P4.3 | art. 15†, art. 17†, art. 20† | art. 18, II, V e VI†; art. 19, § 3º |

### 8. Gestão de mudanças e de vulnerabilidades

**O que faz.** Toda mudança entra por pull request, com revisão e CI obrigatórios. O CI
roda formatação, lint, testes, a régua de qualidade (`scripts/qualidade.py`: código
repetido, funções sem comentário, código morto), licenças, `cargo deny`, `cargo
machete`, Semgrep, Trivy, TruffleHog no histórico inteiro, testes de propriedade e
fuzzing guiado por cobertura. Dependência nova só entra com aprovação e versão com mais
de duas semanas.

**Evidência.** `.github/workflows/ci.yml` (passo `gate` e os demais),
`.github/workflows/seguranca.yml` (`segredos`, `codigo-e-dependencias`, `dependencias`,
`propriedades`, `fuzz`), `deny.toml`, `scripts/qualidade.py`, [FUZZING.md](FUZZING.md),
[LICENCAS.md](LICENCAS.md) e o histórico de pull requests do repositório.

| HIPAA | ISO 27001 | SOC 2 | GDPR | LGPD |
|---|---|---|---|---|
| 164.308(a)(1)(ii)(A)† e (B)† (análise e gestão de risco), 164.308(a)(8) (avaliação) | A.8.8†, A.8.32†, A.8.25, A.8.28, A.8.29 | CC8.1†, CC7.1† | art. 32(1)(d)†, art. 25 | art. 46, § 2º†, art. 49 |

A análise de risco escrita é o [modelo de ameaças](MODELO-DE-AMEACAS.md); a HIPAA pede
que ela cubra também a organização, não só o software.

### 9. Resposta a incidente

**O que faz.** O servidor do Sync registra eventos de segurança e levanta alertas em
rajadas; um backup cifrado fora do servidor tem restauração testada no CI. O
[roteiro de incidente](ROTEIRO-DE-INCIDENTE.md) diz o que fazer em cada caso e traz a
tabela de prazos de aviso: 3 dias úteis no Brasil (Resolução nº 15/2024, arts. 6º e 9º),
72 horas na União Europeia (GDPR, art. 33) e até 60 dias nos Estados Unidos (HIPAA,
164.404 a 164.410).

**Evidência.**
- [ROTEIRO-DE-INCIDENTE.md](ROTEIRO-DE-INCIDENTE.md), seção "Prazos de aviso".
- `crates/qn-sync-server/tests/ataques.rs`, `a_burst_of_refused_logins_raises_one_alert_on_the_internal_page`.
- `crates/qn-sync-server/src/watch.rs`, `an_alert_is_raised_when_the_window_reaches_the_ceiling`.
- Passo `backup` de `.github/workflows/ci.yml` (backup e restauração de verdade).

| HIPAA | ISO 27001 | SOC 2 | GDPR | LGPD |
|---|---|---|---|---|
| 164.308(a)(6)†, 164.404†, 164.406, 164.408, 164.410 (quando o projeto for parceiro de negócios) | A.5.24 a A.5.28†, A.6.8 | CC7.3 a CC7.5†; P6.3 e P6.6 se a privacidade entrar no escopo | art. 33†, art. 34† | art. 48†; Resolução CD/ANPD nº 15/2024, arts. 6º, 9º e 10 |

## Limites conhecidos

O que o código ainda não faz, para o auditor não ter de descobrir sozinho:

- **Leituras feitas pela IA não entram no diário.** O diário registra os atos da pessoa;
  a leitura que o modelo local faz de uma nota sensível com a gaveta aberta não gera
  linha.
- **O diário é local e pode ser reescrito por quem tem a senha.** A corrente mostra uma
  linha mudada, tirada ou cortada, mas quem tem a senha do cofre e uma ferramenta de
  banco pode reescrever a corrente inteira. Não há cópia do diário fora do aparelho.
- **Cópias e discos.** Um backup do cofre feito antes de um apagamento ainda tem as
  chaves; um SSD pode guardar blocos antigos que o app não alcança (ali as chaves seguem
  cifradas pela senha do cofre). Enquanto o corte do registro de escrita estiver devido,
  as páginas antigas dele ficam protegidas só pela senha do cofre.
- **Texto na janela.** O que a janela mostrou fica na memória do JavaScript, que não dá
  para apagar, até o app fechar; trancar o cofre apaga as chaves da memória do núcleo em
  Rust, não esse texto (achado 11 do [modelo de ameaças](MODELO-DE-AMEACAS.md)).
- **O prazo vence com o cofre aberto.** A limpeza precisa da chave do cofre: se ele
  estiver trancado no dia, o som ou a transcrição saem na próxima vez que for aberto.
  Até lá, continuam cifrados pela chave da reunião e pela senha do cofre, e nada os lê.
- **Não há MCP nem CLI para agentes ainda.** Quando houver, terão de recusar notas
  sensíveis, como já faz a IA de nuvem.
- **O bloqueio por inatividade pode ser desligado** pela pessoa (valor 0); o app não
  impõe um teto vindo de fora.
- **A HIPAA não prevê eliminação a pedido.** "Apagar a conta" atende GDPR e LGPD; numa
  entidade coberta, os prazos de guarda de prontuário dela prevalecem sobre o pedido.

Os achados abertos e os aceitos estão no [modelo de ameaças](MODELO-DE-AMEACAS.md).

## O que fica fora do código

O que só uma auditoria, um contrato ou a parte jurídica resolvem está descrito no
[plano de maturidade](PLANO-DE-MATURIDADE.md), na seção "O que fica para o auditor
externo e para a parte jurídica". Em resumo:

- **SOC 2 Type II:** uma firma de auditoria observa os controles funcionando por um
  período (em geral de 3 a 12 meses) com o serviço em produção.
- **ISO 27001:** sistema de gestão (políticas, análise de risco, declaração de
  aplicabilidade, auditoria interna, análise pela direção) e certificação por organismo
  acreditado.
- **HIPAA:** análise de risco da organização, políticas, treinamento e acordo de
  parceiro de negócios (BAA) com cada fornecedor que tocar em dado de saúde na versão em
  nuvem, inclusive a hospedagem.
- **GDPR e LGPD,** conforme o caso de cada organização:
  - registro das operações de tratamento (GDPR, art. 30); a dispensa do art. 30(5) para
    quem tem menos de 250 pessoas não vale para tratamento regular nem de dados de saúde;
  - avaliação de impacto quando o tratamento for de alto risco, como dados de saúde em
    larga escala (GDPR, art. 35(1) e 35(3)(b)), e o relatório de impacto quando a ANPD
    pedir (LGPD, art. 38);
  - encarregado quando a organização for autoridade pública ou quando a atividade
    principal tratar dados de saúde em larga escala ou monitorar pessoas de forma regular
    e sistemática em larga escala (GDPR, art. 37(1)); na LGPD o controlador indica um (art. 41), com a
    dispensa da Resolução CD/ANPD nº 2/2022 (art. 11) para agentes de pequeno porte que
    não façam tratamento de alto risco (dados de saúde em larga escala, por exemplo);
  - representante na União Europeia para quem oferece o serviço a pessoas de lá sem
    estar estabelecido lá (GDPR, art. 27), salvo tratamento ocasional, sem dados de
    saúde em larga escala e de baixo risco (art. 27(2)(a)).
- **No app local,** quem trata o dado é a pessoa que usa o app; o papel do projeto muda
  quando a versão em nuvem guardar dados de terceiros.

## Como juntar as evidências

1. Rode os testes citados: `cargo test --workspace` e, em `apps/desktop`, `npx vitest run`.
   Para um controle só, filtre pelo nome do teste, por exemplo
   `cargo test -p qn-store the_transcript_goes_with_its_key`. As variantes com banco
   precisam de um banco Postgres e das variáveis `QN_TEST_DATABASE_URL` e `QN_REQUIRE_DB=1`
   (com `QN_REQUIRE_DB=1` e sem banco, o teste falha em vez de passar sem conferir):
   `cargo test -p qn-sync-server --test server database` e
   `cargo test -p qn-sync-client --test nada_em_claro database`. Ou leia o log do passo
   `sync-db` no CI do commit auditado.
2. Guarde o log do CI do commit auditado: a aba Actions do repositório mostra cada passo
   de `.github/workflows/ci.yml` e `.github/workflows/seguranca.yml` com data e resultado.
3. Para as reuniões, a janela "Reunião" mostra o prazo do som e o da transcrição de
   cada uma; o registro do consentimento fica no cofre com a reunião (coluna
   `meetings.consent`). Para o diário, a janela "Diário de acesso", em Segurança, mostra
   as linhas e diz se a corrente confere.
4. Quando um número de norma mudar (uma lei alterada, uma nova edição da ISO), atualize
   a tabela da versão conferida no topo e a linha do controle, no mesmo pull request.
