# Política de segurança

O Quark Notes guarda notas cifradas com conhecimento zero: o servidor nunca
deveria conseguir ler nada. Uma falha que quebre essa promessa é o bug mais
grave que existe aqui, e agradecemos muito quem a encontrar.

## Versões cobertas

| Versão | Recebe correções de segurança |
|---|---|
| A mais nova do [CHANGELOG](CHANGELOG.md), que é a de `main` | ✅ |
| Anteriores | ❌ |

## Como relatar uma vulnerabilidade

**Não abra uma issue pública.** Use o relato privado do GitHub:

1. Abra a aba **Security** do repositório.
2. Clique em **Report a vulnerability**.
3. Descreva o problema, como reproduzir e o impacto que você enxerga.

Se a opção não aparecer, chame o mantenedor
[@Thedocwhocode](https://github.com/Thedocwhocode) e combine um canal privado.

## O que esperar

| Etapa | Prazo-alvo |
|---|---|
| Confirmação de recebimento | 3 dias úteis |
| Avaliação inicial e gravidade | 7 dias úteis |
| Correção ou plano de mitigação | conforme a gravidade, combinado com você |

Você recebe crédito na entrada do CHANGELOG que descreve a correção, se quiser.

## Escopo

Interessam especialmente:

- leitura de conteúdo, títulos, nomes de pasta ou metadados pelo servidor;
- abertura do cofre sem a senha ou a frase de recuperação;
- volta de cabeçalho antigo (rollback) aceita pelo app;
- personificação de um aparelho, contato ou convite;
- desvio dos limites de tentativas de senha e de login.

Fora do escopo: ataques que exigem o aparelho já desbloqueado e comprometido,
engenharia social e negação de serviço por volume.

## Teste com responsabilidade

Teste apenas contra **cópias locais** (um servidor em `127.0.0.1` e cofres de
demonstração). O repositório já traz uma suíte de ataques locais em
[`scripts/seguranca/penetracao.sh`](scripts/seguranca/penetracao.sh). Não
teste contra servidores de outras pessoas nem contra dados reais.

O modelo de ameaça completo está em
[Modelo de segurança](docs/SEGURANCA.md#modelo-de-segurança).
