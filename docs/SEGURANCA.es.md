# Seguridad de Quark Notes

Volver al [README](../README.es.md)

El [documento de conformidad](CONFORMIDADE.md) (en portugués) relaciona cada control con las normas (HIPAA, ISO 27001, SOC 2, GDPR, LGPD) y con la prueba que lo demuestra.

## Modelo de seguridad

![Jerarquía de claves](diagrams/chaves.png)

La analogía es la de un edificio con un llavero maestro:

1. **La contraseña** abre el llavero, vía Argon2id. Nunca sale del dispositivo y se borra de la memoria justo después de usarse.
2. **La clave maestra** queda en el llavero y deriva, con HKDF, las claves de cada función (bóveda local, identidad, sincronización).
3. **Cada nota** tiene su propia clave. Compartir una nota es entregar una copia de esa clave, sellada para la otra persona con un sobre híbrido (X25519 y ML-KEM-1024). Una invitación nueva espera a que la persona tenga la clave ML-KEM; quien ya está en la nota y todavía no abrió una versión de la app que la tenga recibe la copia solo con X25519.
4. **Cada dispositivo** tiene una identidad Ed25519 que firma la autenticación de cada conexión; el servidor verifica la firma sin poder leer el contenido.

Lo que ve el servidor: identificadores aleatorios, tamaños y horarios. Lo que
nunca ve: títulos, textos, dibujos, nombres de contactos ni claves. La lista completa de
quién puede atacar, qué ve cada uno y qué falta cerrar está en el
[modelo de amenazas](MODELO-DE-AMEACAS.md) (en portugués).

**Las puertas de la bóveda** siguen el mismo patrón de acceso de MedGap y de Vaga Zero
(OWASP ASVS), adaptado a una app sin cuentas por correo electrónico:

- **Contraseña nueva** necesita 12 caracteres y no ser adivinable (zxcvbn, offline,
  puntuación 3 de 4). El medidor de la pantalla y la regla que rechaza la contraseña son el mismo código Rust.
- **Errores seguidos** en la contraseña o en las 24 palabras: 5 intentos libres, después una espera
  que se duplica (de 30 s a 15 min) y sobrevive a reiniciar la app.
- **Cambiar la contraseña** pide la actual antes.
- **Las 24 palabras** se comprueban al crear la bóveda: tres de ellas, elegidas al azar, se
  escriben de vuelta. Si la app se cierra antes, la bóveda pide las 24 en cada apertura hasta que
  la abran. Quien no las anotó puede cambiarlas por otras nuevas, que pasan por la misma
  comprobación.
- **En el servidor**, que no recibe ninguna contraseña, hay límites por dirección para conexiones,
  inicios de sesión con firma falsa, cuentas nuevas y búsquedas de vínculo. Detrás de un proxy,
  `QN_CLIENT_IP_HEADER` indica de qué encabezado leer la dirección real.

| | |
|:---:|:---:|
| ![Contraseña débil rechazada](screenshots/11-senha-fraca.png) | ![Contraseña buena aceptada](screenshots/12-senha-boa.png) |
| **Contraseña débil.** El medidor se pone rojo y la pantalla explica por qué; el botón no se habilita. | **Contraseña buena.** Una frase de palabras al azar pasa, y el botón se habilita. |
| ![Cambiar la contraseña](screenshots/13-trocar-senha.png) | ![Espera después de errores](screenshots/14-espera-apos-erros.png) |
| **Cambiar la contraseña.** Pide la contraseña actual; las 24 palabras siguen siendo las mismas. | **Errores seguidos.** Después de cinco, la bóveda pide una espera antes del siguiente intento. |

## Verificación de seguridad

Tres escáneres se ejecutan como hooks de git, cada uno en un contenedor con versión fijada
por digest (`scripts/seguranca/versoes.env`), nunca `latest`. Piensa en ellos como tres
porteros: uno revisa lo que entra en el historial, los otros dos revisan lo que se sube.

| Cuándo | Herramienta | Qué busca |
|---|---|---|
| `git commit` | TruffleHog | claves, tokens y contraseñas en lo que está en el stage (sin red, sin probar la credencial encontrada) |
| `git push` | Semgrep | patrones peligrosos en el código nuevo respecto a `main`: reglas del registro para Rust, TypeScript y React, más las del proyecto en `scripts/seguranca/semgrep-local.yml` |
| `git push` | Trivy | dependencias con fallas conocidas (alta o crítica, con corrección disponible) en `Cargo.lock` y `pnpm-lock.yaml`, y configuración insegura |

Los tres son estáticos: leen solo los archivos de este repositorio y nunca acceden a una
dirección publicada. No apuntes ninguno de ellos a producción.

Necesita Docker (o `QN_CONTAINER=podman`). Para activarlo en este clon:

```bash
./scripts/seguranca/ativar.sh
```

Sin Docker en ejecución, el hook falla en lugar de pasar en silencio. Para un push de
emergencia, `QN_SEGURANCA=pular git push` (el aviso aparece en pantalla). Escaneos
completos, a mano:

```bash
./scripts/seguranca/rapido.sh --tudo          # Semgrep y Trivy en todo el repositorio
./scripts/seguranca/segredos.sh --historico   # TruffleHog en todo el historial
```

Los informes (SARIF de Semgrep, JSON de Trivy) quedan en `relatorios/seguranca/`,
fuera de git. Las excepciones de Trivy van en `.trivyignore.yaml`, siempre con motivo y fecha
de vencimiento; un falso positivo de Semgrep se silencia con `// nosemgrep: <id>` y el motivo.

### Los mismos porteros en GitHub

El workflow `seguranca` ejecuta los tres escáneres, en las mismas versiones, en cada pull
request, en cada push a `main` y cada lunes por la mañana (una dependencia antigua también
puede recibir una falla nueva). Quien no activó los hooks, o se saltó uno, pasa por aquí de
todos modos. En el pull request Semgrep mira solo lo que trajo la rama; en `main` y en la ronda
semanal, el repositorio completo. Los informes quedan como artefacto de la ejecución.

### Prueba de penetración

Los escáneres buscan patrones conocidos. La prueba de penetración hace otra cosa: pone
a un atacante de verdad frente a la criptografía y el servidor y verifica que cada
intento falle cerrado, con error y sin pánico. La imagen es la del cerrajero que, en
lugar de leer la especificación de la cerradura, intenta abrirla con una horquilla, una llave falsa y
una palanca.

El atacante imaginado tiene el servidor, la base de datos o la red. Intenta:

| Ataque | Dónde | Resultado |
|---|---|---|
| Cambiar un solo bit de cualquier texto cifrado (nonce, cuerpo, etiqueta), cortar o empalmar bytes | `qn-crypto` | rechazado: la etiqueta Poly1305 no cuadra |
| Mover el contenido de una nota a otra, de un tipo a otro, o de una versión de clave a otra | `qn-crypto` | rechazado: el dato asociado amarra nota, tipo y versión |
| Repetir una actualización en otra nota, o cambiar su encabezado | `qn-crypto` | rechazado; repetir en la misma nota no cambia nada |
| Alterar cualquier campo del encabezado de la bóveda, quitar el MAC o el vínculo del dispositivo | `qn-crypto` | rechazado por la contraseña y por las 24 palabras |
| Servir un encabezado antiguo, que una contraseña filtrada todavía abre, o empalmar partes de él en el nuevo | `qn-crypto` | rechazado: el dispositivo recuerda la generación más alta |
| Degradar Argon2 en el encabezado, o inflarlo para agotar memoria y tiempo | `qn-crypto` | rechazado, sin gastar la memoria |
| Falsificar, redirigir o reetiquetar un sobre de uso compartido; usar una clave X25519 de orden bajo | `qn-crypto` | rechazado: firma Ed25519 y comprobación del secreto |
| Falsificar, empalmar o reetiquetar una época de clave; repetir una época antigua | `qn-crypto` | rechazado; la antigua queda bloqueada por la versión |
| Encontrar secretos en el texto de depuración (`{:?}`) | `qn-crypto` | solo aparece `<redacted>` |
| Volcar miles de bytes aleatorios y JSON hostil en todos los lectores | `qn-crypto` | ningún pánico |
| Repetir un inicio de sesión capturado, firmar para otro servidor, empalmar el dispositivo de uno en el perfil de otro | servidor | rechazado: el desafío es nuevo en cada conexión |
| Enviar comandos antes del inicio de sesión, iniciar sesión dos veces en la misma conexión | servidor | rechazado; cinco errores cierran la conexión |
| Tramas malformadas, CBOR con tamaño absurdo, 200 mil niveles de anidamiento, trama por encima del límite, una ráfaga de basura en 50 conexiones | servidor | la conexión cae, el servidor sigue atendiendo |

Las pruebas están en `crates/qn-crypto/tests/ataques.rs` y
`crates/qn-sync-server/tests/ataques.rs`, se ejecutan en la barrera y, por separado, con:

```bash
./scripts/seguranca/penetracao.sh
```

Todo se ejecuta en memoria y en `127.0.0.1`. Nunca apuntes estas pruebas, ni nada
parecido, al servidor publicado. La barrera también verifica que el parámetro de
prueba que desactiva el piso de Argon2 (`insecure-test-params`) no entre en el build de la
app ni en el del servidor.
