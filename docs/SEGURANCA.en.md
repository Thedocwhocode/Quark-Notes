# Quark Notes security

Back to the [README](../README.en.md)

The [compliance document](CONFORMIDADE.md) (in Portuguese) maps each control to the standards (HIPAA, ISO 27001, SOC 2, GDPR, LGPD) and to the test that proves it.

## Security model

![Key hierarchy](diagrams/chaves.png)

The analogy is a building with a master key cabinet:

1. **The password** opens the key cabinet, via Argon2id. It never leaves the device and is wiped from memory right after use.
2. **The master key** stays in the cabinet and derives, with HKDF, the keys for each purpose (local vault, identity, sync).
3. **Each note** has its own key. Sharing a note means handing over a copy of that key, sealed to the other person with a hybrid envelope (X25519 and ML-KEM-1024). A new invite waits until the person has an ML-KEM key; someone already on the note who has not opened a version of the app that has one gets the copy with X25519 alone.
4. **Each device** has an Ed25519 identity that signs the authentication of every connection; the server checks the signature without being able to read the content.

What the server sees: random identifiers, sizes and timestamps. What it
never sees: titles, text, drawings, contact names or keys. The full list of who can
attack, what each one can see and what is still to be closed is in the
[threat model](MODELO-DE-AMEACAS.md) (in Portuguese).

**The vault's doors** follow the same sign-in standard as MedGap and Vaga Zero
(OWASP ASVS), adapted to an app with no email accounts:

- **A new password** needs 12 characters and must not be guessable (zxcvbn, offline,
  score 3 out of 4). The meter on screen and the rule that rejects the password are the same Rust code.
- **Repeated mistakes** on the password or the 24 words: 5 free attempts, then a wait
  that doubles (30 s up to 15 min) and survives restarting the app.
- **Changing the password** asks for the current one first.
- **The 24 words** are checked when the vault is made: three of them, picked at random, are typed
  back. If the app closes before that, the vault asks for all 24 at every unlock until they open it.
  Anyone who did not write them down can replace them with new ones, which are checked too.
- **On the server**, which never receives any password, there are per-address caps on connections,
  logins with a forged signature, new accounts and link lookups. Behind a proxy,
  `QN_CLIENT_IP_HEADER` says which header to read the real address from.

| | |
|:---:|:---:|
| ![Weak password rejected](screenshots/11-senha-fraca.png) | ![Good password accepted](screenshots/12-senha-boa.png) |
| **Weak password.** The meter turns red and the screen explains why; the button stays locked. | **Good password.** A phrase of random words passes, and the button unlocks. |
| ![Change password](screenshots/13-trocar-senha.png) | ![Wait after mistakes](screenshots/14-espera-apos-erros.png) |
| **Change password.** Asks for the current password; the 24 words stay the same. | **Repeated mistakes.** After five, the vault asks for a wait before the next attempt. |

## Security checks

Three scanners run as git hooks, each in a container pinned
by digest (`scripts/seguranca/versoes.env`), never `latest`. Think of them as three
gatekeepers: one searches what goes into the history, the other two search what goes up.

| When | Tool | What it looks for |
|---|---|---|
| `git commit` | TruffleHog | keys, tokens and passwords in what is staged (no network, without testing a credential it finds) |
| `git push` | Semgrep | dangerous patterns in new code compared with `main`: registry rules for Rust, TypeScript and React, plus the project's own in `scripts/seguranca/semgrep-local.yml` |
| `git push` | Trivy | dependencies with known flaws (high or critical, with a fix available) in `Cargo.lock` and `pnpm-lock.yaml`, and insecure configuration |

All three are static: they read only the files in this repository and never access a
published address. Do not point any of them at production.

Requires Docker (or `QN_CONTAINER=podman`). To turn them on in this clone:

```bash
./scripts/seguranca/ativar.sh
```

Without Docker running, the hook fails instead of passing silently. For an emergency
push, `QN_SEGURANCA=pular git push` (the warning shows on screen). Full scans,
by hand:

```bash
./scripts/seguranca/rapido.sh --tudo          # Semgrep and Trivy on the whole repository
./scripts/seguranca/segredos.sh --historico   # TruffleHog on the whole history
```

The reports (Semgrep SARIF, Trivy JSON) go in `relatorios/seguranca/`,
outside git. Trivy exceptions go in `.trivyignore.yaml`, always with a reason and an expiry
date; a Semgrep false positive is silenced with `// nosemgrep: <id>` and the reason.

### The same gatekeepers on GitHub

The `seguranca` workflow runs the three scanners, at the same versions, on every pull
request, on every push to `main` and every Monday morning (an old dependency can also
get a new flaw). Anyone who did not turn on the hooks, or skipped one, goes through here
all the same. On a pull request Semgrep looks only at what the branch brought in; on `main` and in the weekly
run, at the whole repository. The reports are kept as run artifacts.

### Penetration testing

The scanners look for known patterns. Penetration testing does something else: it puts
a real attacker in front of the cryptography and the server and checks that every
attempt fails closed, with an error and no panic. The picture is a locksmith who,
instead of reading the lock's specification, tries to open it with a hairpin, a fake key and
a crowbar.

The imagined attacker has the server, the database or the network. They try to:

| Attack | Where | Result |
|---|---|---|
| Flip a single bit of any ciphertext (nonce, body, tag), cut or splice bytes | `qn-crypto` | rejected: the Poly1305 tag does not match |
| Move a note's content to another note, from one type to another, or from one key version to another | `qn-crypto` | rejected: the associated data binds note, type and version |
| Replay an update on another note, or change its header | `qn-crypto` | rejected; replaying on the same note changes nothing |
| Change any field of the vault header, remove the MAC or the device binding | `qn-crypto` | rejected by the password and by the 24 words |
| Serve an old header, which a leaked password still opens, or splice parts of it into the new one | `qn-crypto` | rejected: the device remembers the highest generation |
| Downgrade Argon2 in the header, or inflate it to exhaust memory and time | `qn-crypto` | rejected, without spending the memory |
| Forge, redirect or relabel a sharing envelope; use a low-order X25519 key | `qn-crypto` | rejected: Ed25519 signature and secret check |
| Forge, splice or relabel a key epoch; replay an old epoch | `qn-crypto` | rejected; the old one is blocked by the version |
| Find secrets in debug text (`{:?}`) | `qn-crypto` | only `<redacted>` appears |
| Dump thousands of random bytes and hostile JSON into every reader | `qn-crypto` | no panic |
| Replay a captured login, sign for another server, splice one person's device into another's profile | server | rejected: the challenge is new on every connection |
| Send commands before login, log in twice on the same connection | server | rejected; five errors close the connection |
| Malformed frames, CBOR with an absurd length, 200 thousand levels of nesting, a frame over the cap, a burst of garbage over 50 connections | server | the connection drops, the server keeps serving |

The tests are in `crates/qn-crypto/tests/ataques.rs` and
`crates/qn-sync-server/tests/ataques.rs`, run in the gate and, on their own, with:

```bash
./scripts/seguranca/penetracao.sh
```

Everything runs in memory and on `127.0.0.1`. Never point these tests, or anything
like them, at the published server. The gate also checks that the test
parameter that disables the Argon2 floor (`insecure-test-params`) does not get into the
app build or the server build.
