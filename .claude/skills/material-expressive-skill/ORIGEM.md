# Origem desta skill

Cópia sem alterações de [asimawdah/material-expressive-skill](https://github.com/asimawdah/material-expressive-skill),
commit `ed134a1966351de013b2652353bbbb20d9d3962a` (16/11/2026), licença MIT
(veja `LICENSE` nesta pasta). Ficaram de fora os arquivos que só servem ao
repositório original: scripts de validação, testes, CI, imagens e README.

O Claude Code encontra a skill sozinho nesta pasta e a carrega quando o trabalho
envolve Material 3 ou Material 3 Expressive. Outros agentes podem ler o
`SKILL.md` diretamente.

## Como ela se aplica ao Quark Notes

A interface usa MUI 9, que segue o Material Design pelo tema e não traz os
componentes novos do Material 3 Expressive. A própria skill pede para não trocar
de biblioteca como efeito colateral de um ajuste visual. Aqui, então, ela vale
pelos princípios: papéis de cor, tipografia, forma e movimento definidos no tema
do MUI (ou em variáveis CSS documentadas), estados completos, acessibilidade e
layout que se adapta à janela.

Para atualizar, copie de novo a partir de um commit novo do repositório original
e troque o commit acima.
