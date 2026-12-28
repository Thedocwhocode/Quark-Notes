## Qual arquivo baixar

| Seu computador | Arquivo |
|---|---|
| Windows 10 ou 11 | o que termina em `_x64-setup.exe` |
| Mac com chip Apple (M1 ou mais novo) | o que termina em `_aarch64.dmg` |
| Mac com chip Intel | o que termina em `_x64.dmg` |
| Ubuntu ou Debian | o que termina em `_amd64.deb` |
| Outro Linux | o que termina em `_amd64.AppImage` |

Os outros arquivos são para o app se atualizar sozinho; você não precisa deles.

## A primeira abertura

O Quark Notes ainda não tem o certificado pago que a Microsoft e a Apple pedem, então o
sistema avisa que não conhece o fabricante:

- **Windows:** clique em *Mais informações* e depois em *Executar assim mesmo*.
- **macOS:** tente abrir uma vez, vá em *Ajustes do Sistema > Privacidade e Segurança* e
  clique em *Abrir Mesmo Assim*.
- **AppImage:** nas propriedades do arquivo, marque que ele pode ser executado.

Confira se baixou desta página. A soma de cada arquivo está em `SHA256SUMS`.

## Depois de instalar

O app avisa quando sair uma versão nova e só baixa quando você clica. Para desligar o
aviso, abra **Segurança > Versão do app**.

No Windows, perguntas às notas, resumos e tradução com o modelo local ainda não funcionam;
o resto, sim.

Usar é de graça, inclusive no estudo e no trabalho; vender ou redistribuir, não. Veja a
[Permissão de uso](https://github.com/Thedocwhocode/Quark-Notes/blob/main/docs/PERMISSAO-DE-USO.md).

O que mudou em cada versão está no
[CHANGELOG](https://github.com/Thedocwhocode/Quark-Notes/blob/main/CHANGELOG.md).
O motor de documentos instalado junto (`qd-engine`) é software livre, GPL-3.0; o
código-fonte está em `engine/`, na etiqueta desta versão.
