#!/usr/bin/env python3
"""Testes da conferência das versões de scripts/publicar.py.

    python3 -m unittest scripts/publicar_test.py
"""

import base64
import contextlib
import io
import re
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import publicar as P  # noqa: E402

NOSSA, OUTRA = b"\x01" * 8, b"\x02" * 8


def em_base64(*linhas):
    """Uma chave ou assinatura como o Tauri a guarda."""
    return base64.b64encode("\n".join(linhas).encode()).decode()


def publica(numero=NOSSA):
    """Uma chave pública com esse número."""
    return em_base64("untrusted comment: chave", base64.b64encode(b"Ed" + numero + b"k" * 32).decode())


def lacre(versao="1.2.3", numero=NOSSA):
    """Uma assinatura feita com essa chave, para essa versão."""
    return em_base64(
        "untrusted comment: assinatura",
        base64.b64encode(b"ED" + numero + b"s" * 64).decode(),
        f"trusted comment: timestamp:1\tfile:a.bin\tversion:{versao}",
        "Z2xvYmFs",
    )


class Publicar(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.pasta = Path(tmp.name)
        for fim in P.PLATAFORMAS:
            (self.pasta / f"Quark Notes_1.2.3{fim}").write_text("x")
            (self.pasta / f"Quark Notes_1.2.3{fim}.sig").write_text(lacre())
        for fim in P.SO_PARA_BAIXAR:
            (self.pasta / f"Quark Notes_1.2.3{fim}").write_text("x")
        P.arrumar(self.pasta)

    def montar(self, chave=None):
        return P.montar(self.pasta, "1.2.3", publica() if chave is None else chave, "agora")

    def recusa(self, trecho, **k):
        with self.assertRaises(P.Recusa) as e:
            self.montar(**k)
        self.assertIn(trecho, str(e.exception))

    def test_the_app_carries_a_whole_public_key(self):
        # Uma chave cortada na cópia, ou a privada no lugar dela, só seria
        # notada quando os apps instalados recusassem a primeira versão.
        comentario, chave = P.linhas(P.chave_publica(), "chave pública")
        dados = base64.b64decode(chave, validate=True)
        self.assertEqual((len(dados), dados[:2]), (42, b"Ed"))
        numero = P.numero_da_chave(chave)[::-1].hex().upper()
        self.assertEqual(comentario, f"untrusted comment: minisign public key: {numero}")

    def test_every_readme_offers_the_same_installers(self):
        # Um endereço com o nome errado levaria quem não é da área a uma
        # página de erro, no primeiro contato com o app. Vale todo link para um
        # instalador, mesmo de outro repositório: um botão com o nome do
        # projeto trocado não pode se esconder atrás do link certo da tabela.
        link = r"\]\(([^)\s]*(?:/releases/download/[^)\s]*|\.(?:exe|dmg|deb|AppImage)))\)"
        ofertas = set()
        for lingua in ("", ".en", ".es", ".zh-CN"):
            texto = (P.RAIZ / f"README{lingua}.md").read_text(encoding="utf-8")
            ofertas.add(frozenset(re.findall(link, texto)))
        self.assertEqual(len(ofertas), 1, "os README oferecem arquivos diferentes")
        enderecos = ofertas.pop()
        numero = re.search(r"/v([\d.]+)/", min(enderecos))[1]
        fins = ["_x64-setup.exe", "_amd64.AppImage", "_amd64.deb", *P.SO_PARA_BAIXAR]
        base = f"{P.REPO}/releases/download/v{numero}/Quark-Notes_{numero}"
        self.assertEqual(enderecos, {base + fim for fim in fins})

    def test_what_is_signed_is_what_the_app_downloads(self):
        saida = io.StringIO()
        with contextlib.redirect_stdout(saida):
            self.assertEqual(P.main(["assinaveis", str(self.pasta)]), 0)
        nomes = {Path(linha).name for linha in saida.getvalue().splitlines()}
        self.assertEqual(nomes, {f"Quark-Notes_1.2.3{fim}" for fim in P.PLATAFORMAS})
        (self.pasta / "Quark-Notes_1.2.3_amd64.deb").unlink()
        with contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(P.main(["assinaveis", str(self.pasta)]), 1)

    def test_every_platform_gets_its_file_and_seal(self):
        latest = self.montar()
        self.assertEqual(latest["version"], "1.2.3")
        self.assertEqual(
            set(latest["platforms"]),
            {
                "windows-x86_64", "windows-x86_64-nsis", "darwin-aarch64", "darwin-aarch64-app",
                "darwin-x86_64", "darwin-x86_64-app", "linux-x86_64", "linux-x86_64-appimage",
                "linux-x86_64-deb",
            },
        )
        mac = latest["platforms"]["darwin-aarch64"]
        self.assertEqual(
            mac["url"],
            f"{P.REPO}/releases/download/v1.2.3/Quark-Notes_1.2.3_aarch64.app.tar.gz",
        )
        self.assertEqual(mac["signature"], lacre())
        for p in latest["platforms"].values():
            self.assertNotIn(" ", p["url"])

    def test_a_missing_installer_stops_everything(self):
        (self.pasta / "Quark-Notes_1.2.3_amd64.deb").unlink()
        self.recusa("_amd64.deb")

    def test_an_unsigned_installer_is_refused(self):
        (self.pasta / "Quark-Notes_1.2.3_x64-setup.exe.sig").unlink()
        self.recusa("sem assinatura")

    def test_a_seal_from_another_key_is_refused(self):
        (self.pasta / "Quark-Notes_1.2.3_x64-setup.exe.sig").write_text(lacre(numero=OUTRA))
        self.recusa("uma chave que não é a do app")

    def test_a_seal_from_another_version_is_refused(self):
        (self.pasta / "Quark-Notes_1.2.3_x64-setup.exe.sig").write_text(lacre(versao="1.2.2"))
        self.recusa("não é da versão 1.2.3")

    def test_without_the_public_key_nothing_is_published(self):
        self.recusa("falta a chave pública", chave="")


if __name__ == "__main__":
    unittest.main()
