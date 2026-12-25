#!/usr/bin/env python3
"""Confere os instaladores de uma versão e escreve o `latest.json`.

O app instalado lê o `latest.json` da página de versões do GitHub para saber
qual é a mais nova e onde baixá-la (`apps/desktop/src-tauri/src/updates.rs`).
Um erro aqui só apareceria no computador de quem já instalou, então a
publicação para se faltar um instalador de alguma plataforma, se um deles não
tiver sido assinado com a chave cuja metade pública está no app, ou se a
assinatura for de outra versão.

Analogia: a conferência antes de o caminhão sair. Cada caixa precisa estar
lá, com o lacre do laboratório e com o lote escrito na nota.

Uso:
  scripts/publicar.py versao                  imprime a versão do app
  scripts/publicar.py arrumar PASTA           tira os espaços dos nomes
  scripts/publicar.py assinaveis PASTA        lista os arquivos que levam assinatura
  scripts/publicar.py conferir PASTA          confere e escreve latest.json e SHA256SUMS
"""

import base64
import binascii
import hashlib
import json
import sys
import tomllib
from datetime import datetime, timezone
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
REPO = "https://github.com/Thedocwhocode/Quark-Notes"

# O fim do nome de cada instalador que se atualiza e as plataformas que ele
# atende, com os nomes que o componente de atualização procura: primeiro
# "sistema-processador-formato", depois "sistema-processador".
PLATAFORMAS = {
    "_x64-setup.exe": ["windows-x86_64-nsis", "windows-x86_64"],
    "_aarch64.app.tar.gz": ["darwin-aarch64-app", "darwin-aarch64"],
    "_x64.app.tar.gz": ["darwin-x86_64-app", "darwin-x86_64"],
    "_amd64.AppImage": ["linux-x86_64-appimage", "linux-x86_64"],
    "_amd64.deb": ["linux-x86_64-deb"],
}
# O que a pessoa baixa pela primeira vez no Mac; não se atualiza por ele.
SO_PARA_BAIXAR = ["_aarch64.dmg", "_x64.dmg"]


class Recusa(Exception):
    """O motivo de a versão não poder ser publicada."""


def versao() -> str:
    """A versão do app, a mesma que o programa instalado diz ter."""
    dados = tomllib.loads((RAIZ / "Cargo.toml").read_text(encoding="utf-8"))
    return dados["workspace"]["package"]["version"]


def chave_publica() -> str:
    """A metade pública da chave, como está na configuração do app."""
    conf = json.loads((RAIZ / "apps/desktop/src-tauri/tauri.conf.json").read_text(encoding="utf-8"))
    return conf["plugins"]["updater"]["pubkey"]


def linhas(texto: str, o_que: str) -> list[str]:
    """As linhas de uma chave ou assinatura, que o Tauri guarda em base64."""
    try:
        return base64.b64decode(texto.strip(), validate=True).decode("utf-8").splitlines()
    except (binascii.Error, UnicodeDecodeError) as e:
        raise Recusa(f"{o_que}: não dá para ler ({e})") from e


def numero_da_chave(linha: str) -> bytes:
    """O número da chave, nos bytes 2 a 9 da chave e de cada assinatura."""
    return base64.b64decode(linha)[2:10]


def conferir_assinatura(nome: str, assinatura: str, publica: str, numero: str) -> None:
    """Recusa a assinatura feita com outra chave ou para outra versão."""
    if not publica:
        raise Recusa("falta a chave pública em tauri.conf.json (plugins.updater.pubkey)")
    chave = linhas(publica, "chave pública")
    partes = linhas(assinatura, nome)
    if len(chave) < 2 or len(partes) < 4:
        raise Recusa(f"{nome}: assinatura ou chave incompleta")
    if numero_da_chave(partes[1]) != numero_da_chave(chave[1]):
        raise Recusa(f"{nome}: assinado com uma chave que não é a do app")
    campos = partes[2].removeprefix("trusted comment: ").split("\t")
    if f"version:{numero}" not in campos:
        raise Recusa(f"{nome}: a assinatura não é da versão {numero}")


def um_so(pasta: Path, fim: str) -> Path:
    """O único arquivo da pasta com esse fim de nome."""
    achados = sorted(p for p in pasta.iterdir() if p.name.endswith(fim))
    if len(achados) != 1:
        raise Recusa(f"esperava um arquivo terminado em {fim}, achei {len(achados)}")
    return achados[0]


def montar(pasta: Path, numero: str, publica: str, agora: str) -> dict:
    """O conteúdo do latest.json, depois de conferir cada instalador."""
    plataformas = {}
    for fim, nomes in PLATAFORMAS.items():
        arquivo = um_so(pasta, fim)
        if f"_{numero}_" not in arquivo.name:
            raise Recusa(f"{arquivo.name}: não é da versão {numero}")
        lacre = arquivo.with_name(arquivo.name + ".sig")
        if not lacre.is_file():
            raise Recusa(f"{arquivo.name}: sem assinatura")
        assinatura = lacre.read_text(encoding="utf-8").strip()
        conferir_assinatura(arquivo.name, assinatura, publica, numero)
        url = f"{REPO}/releases/download/v{numero}/{arquivo.name}"
        for nome in nomes:
            plataformas[nome] = {"signature": assinatura, "url": url}
    for fim in SO_PARA_BAIXAR:
        um_so(pasta, fim)
    return {"version": numero, "pub_date": agora, "platforms": plataformas}


def arrumar(pasta: Path) -> None:
    """Troca os espaços por hífen: o GitHub trocaria por ponto, e o endereço
    escrito no latest.json não acharia o arquivo."""
    for p in sorted(pasta.iterdir()):
        if " " in p.name:
            p.rename(p.with_name(p.name.replace(" ", "-")))


def main(args: list[str]) -> int:
    """Faz o que a linha de comando pede; 1 quando a versão é recusada."""
    if args == ["versao"]:
        print(versao())
        return 0
    if len(args) != 2 or args[0] not in ("arrumar", "assinaveis", "conferir"):
        print(__doc__, file=sys.stderr)
        return 2
    pasta = Path(args[1])
    if args[0] == "arrumar":
        arrumar(pasta)
        return 0
    if args[0] == "assinaveis":
        try:
            print(*(um_so(pasta, fim) for fim in PLATAFORMAS), sep="\n")
        except Recusa as e:
            print(f"Não dá para assinar: {e}", file=sys.stderr)
            return 1
        return 0
    agora = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    try:
        latest = montar(pasta, versao(), chave_publica(), agora)
    except Recusa as e:
        print(f"Não dá para publicar: {e}", file=sys.stderr)
        return 1
    somas = [
        f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}"
        for p in sorted(pasta.iterdir())
        if not p.name.endswith(".sig") and p.name not in ("latest.json", "SHA256SUMS")
    ]
    (pasta / "latest.json").write_text(json.dumps(latest, indent=2) + "\n", encoding="utf-8")
    (pasta / "SHA256SUMS").write_text("\n".join(somas) + "\n", encoding="utf-8")
    print(f"Versão {latest['version']} conferida: {len(somas)} arquivos.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
